use std::collections::{BTreeMap, HashMap, HashSet};

use mapache_core::{Command, DataSet, Edit, LatLon, Member, NodeIdx, OsmId, OsmType, Prim, LONGEST_TAG};
use serde_json::{json, Map, Value};

use crate::edit::Removal;
use crate::Output;

const MOST: usize = 50_000;
const MOST_IN_ALL: usize = 10 * MOST;
const MOST_NODES: usize = 2000;
const MOST_MEMBERS: usize = 32_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposed {
    pub id: String,
    pub at: Option<(f64, f64)>,
    pub tags: Vec<(String, Option<String>)>,
    pub nodes: Option<Vec<String>>,
    pub members: Option<Vec<(String, String)>>,
    pub delete: bool,
}

impl Proposed {
    pub fn is_new(&self) -> bool {
        is_new(&self.id)
    }

    fn kind(&self) -> Result<Option<OsmType>, String> {
        let said = [(self.at.is_some(), OsmType::Node), (self.nodes.is_some(), OsmType::Way), (self.members.is_some(), OsmType::Relation)];
        let mut kinds = said.into_iter().filter(|(is, _)| *is).map(|(_, kind)| kind);
        match (kinds.next(), kinds.next()) {
            (kind, None) => Ok(kind),
            _ => Err(format!("{} can have only one of a place, nodes and members", self.id)),
        }
    }
}

fn is_new(id: &str) -> bool {
    id.starts_with("new:")
}

pub fn to_json(edits: &[Proposed]) -> Value {
    let one = |e: &Proposed| {
        let mut o = json!({ "id": e.id });
        if !e.tags.is_empty() {
            o["tags"] = e.tags.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<Map<_, _>>().into();
        }
        if let Some((lat, lon)) = e.at {
            o["lat"] = json!(lat);
            o["lon"] = json!(lon);
        }
        if let Some(nodes) = &e.nodes {
            o["nodes"] = json!(nodes);
        }
        if let Some(members) = &e.members {
            o["members"] = members.iter().map(|(id, role)| json!({ "id": id, "role": role })).collect();
        }
        if e.delete {
            o["delete"] = json!(true);
        }
        o
    };
    edits.iter().map(one).collect()
}

pub fn from_json(edits: &Value) -> Result<Vec<Proposed>, String> {
    const FIELDS: [&str; 7] = ["id", "tags", "lat", "lon", "nodes", "members", "delete"];
    let text = |v: &Value, what: &str| v.as_str().map(str::to_string).ok_or(format!("expected {what}"));
    let one = |v: &Value| {
        let o = v.as_object().ok_or("missing the edit's object {id, tags[, lat, lon]}")?;
        if let Some(k) = o.keys().find(|k| !FIELDS.contains(&k.as_str())) {
            return Err(format!("unknown \"{k}\" in an edit ({})", FIELDS.join(", ")));
        }
        let id = o.get("id").and_then(Value::as_str).ok_or("missing \"id\" in an edit")?.to_string();
        let at = match (o.get("lat"), o.get("lon")) {
            (None, None) => None,
            (Some(lat), Some(lon)) => Some(lat.as_f64().zip(lon.as_f64()).ok_or("expected numbers in \"lat\" and \"lon\"")?),
            _ => return Err("missing one of \"lat\" and \"lon\" in an edit".to_string()),
        };
        let tags = match o.get("tags") {
            None => Vec::new(),
            Some(t) => t
                .as_object()
                .ok_or("expected {key: value|null} in \"tags\"")?
                .iter()
                .map(|(k, v)| match v {
                    Value::Null => Ok((k.clone(), None)),
                    Value::String(s) => Ok((k.clone(), Some(s.clone()))),
                    _ => Err(format!("expected a text or null as the value of \"{k}\"")),
                })
                .collect::<Result<_, String>>()?,
        };
        let list = |key: &str, what: &str| o.get(key).map(|v| v.as_array().ok_or(format!("expected {what} in \"{key}\""))).transpose();
        let nodes = list("nodes", "a list of ids")?.map(|all| all.iter().map(|v| text(v, "ids in \"nodes\"")).collect::<Result<_, String>>()).transpose()?;
        let member = |v: &Value| {
            let role = v.get("role").map_or(Ok(String::new()), |r| text(r, "a text in a member's \"role\""))?;
            Ok::<_, String>((text(&v["id"], "{id, role} in \"members\"")?, role))
        };
        let members = list("members", "a list of {id, role}")?.map(|all| all.iter().map(member).collect::<Result<_, String>>()).transpose()?;
        let delete = o.get("delete").map_or(Some(false), Value::as_bool).ok_or("expected true or false in \"delete\"")?;
        Ok(Proposed { id, at, tags, nodes, members, delete })
    };
    edits.as_array().ok_or("missing \"edits\" (a list of {id, tags[, lat, lon][, nodes][, members][, delete]})")?.iter().map(one).collect()
}

pub fn check(edits: &[Proposed]) -> Result<(), String> {
    if edits.len() > MOST {
        return Err(format!("{} edits at once, over {MOST}", edits.len()));
    }
    let tags: usize = edits.iter().map(|e| e.tags.len()).sum();
    if tags > MOST_IN_ALL {
        return Err(format!("{tags} tags at once, over {MOST_IN_ALL}"));
    }
    let listed: usize = edits.iter().map(|e| e.nodes.as_ref().map_or(0, Vec::len) + e.members.as_ref().map_or(0, Vec::len)).sum();
    if listed > MOST_IN_ALL {
        return Err(format!("{listed} nodes and members at once, over {MOST_IN_ALL}"));
    }
    let mut before: HashMap<String, Said> = HashMap::new();
    let mut new: HashMap<&str, OsmType> = HashMap::new();
    for e in edits {
        let id = &e.id;
        let kind = e.kind()?;
        if e.is_new() {
            if e.delete {
                return Err(format!("{id} is made and deleted"));
            }
            match (kind, new.contains_key(id.as_str())) {
                (Some(_), true) => return Err(format!("two new objects are {id}")),
                (Some(kind), false) => {
                    new.insert(id, kind);
                }
                (None, true) => {}
                (None, false) => return Err(format!("there is no object {id}")),
            }
        } else if let (Some(kind), Ok(is)) = (kind, id.parse::<OsmId>())
            && is.kind != kind
        {
            return Err(match kind {
                OsmType::Node => format!("a place for {id}, which isn't a node"),
                OsmType::Way => format!("nodes for {id}, which isn't a way"),
                OsmType::Relation => format!("members for {id}, which isn't a relation"),
            });
        }
        if let Some(at) = e.at {
            place(id, at)?;
        }
        if let Some(nodes) = &e.nodes {
            check_nodes(id, nodes, &new)?;
        }
        if let Some(members) = &e.members {
            if members.len() > MOST_MEMBERS {
                return Err(format!("{} members in {id}, over OSM's {MOST_MEMBERS}", members.len()));
            }
            for (member, role) in members {
                known(member, &new)?;
                check_text(role).map_err(|e| format!("a role in {id}: {e}"))?;
            }
        }
        before.entry(id.parse::<OsmId>().map_or_else(|_| id.clone(), |i| i.to_string())).or_default().and(e)?;
    }
    Ok(())
}

#[derive(Default)]
struct Said<'a> {
    changed: bool,
    deleted: bool,
    at: Option<(f64, f64)>,
    nodes: Option<&'a [String]>,
    members: Option<&'a [(String, String)]>,
    tags: HashMap<&'a str, &'a Option<String>>,
}

impl<'a> Said<'a> {
    fn and(&mut self, e: &'a Proposed) -> Result<(), String> {
        let id = &e.id;
        for (key, value) in &e.tags {
            if key.trim().is_empty() || value.as_ref().is_some_and(|v| v.trim().is_empty()) {
                return Err(format!("an empty key or value on {id}"));
            }
            if let Some(value) = value {
                check_text(key).and_then(|()| check_text(value)).map_err(|e| format!("{} on {id}: {e}", key.chars().take(40).collect::<String>()))?;
            }
            if self.tags.insert(key, value).is_some_and(|before| before != value) {
                return Err(format!("two values for {key} on {id}"));
            }
        }
        if e.at.is_some_and(|at| self.at.replace(at).is_some_and(|before| before != at)) {
            return Err(format!("two places for {id}"));
        }
        if e.nodes.as_deref().is_some_and(|n| self.nodes.replace(n).is_some_and(|before| before != n)) {
            return Err(format!("two lists of nodes for {id}"));
        }
        if e.members.as_deref().is_some_and(|m| self.members.replace(m).is_some_and(|before| before != m)) {
            return Err(format!("two lists of members for {id}"));
        }
        self.changed |= !e.tags.is_empty() || e.at.is_some() || e.nodes.is_some() || e.members.is_some();
        self.deleted |= e.delete;
        if self.changed && self.deleted { Err(format!("{id} is changed and deleted")) } else { Ok(()) }
    }
}

fn known(id: &str, new: &HashMap<&str, OsmType>) -> Result<OsmType, String> {
    match new.get(id) {
        Some(&kind) => Ok(kind),
        None => id.parse::<OsmId>().map(|i| i.kind).map_err(|_| format!("there is no object {id}")),
    }
}

fn check_nodes(id: &str, nodes: &[String], new: &HashMap<&str, OsmType>) -> Result<(), String> {
    if nodes.len() > MOST_NODES {
        return Err(format!("{} nodes in {id}, over OSM's {MOST_NODES}", nodes.len()));
    }
    for n in nodes {
        if known(n, new)? != OsmType::Node {
            return Err(format!("{n} in the nodes of {id}, which isn't a node"));
        }
    }
    if let Some(twice) = nodes.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("{} twice in a row in {id}", twice[0]));
    }
    if nodes.len() < 2 || (nodes.len() < 4 && nodes.first() == nodes.last()) {
        return Err(format!("too few nodes in {id}"));
    }
    Ok(())
}

fn place(id: &str, (lat, lon): (f64, f64)) -> Result<LatLon, String> {
    LatLon::checked(lat, lon).ok_or_else(|| format!("{id} is nowhere ({lat}, {lon})"))
}

pub fn command(ds: &mut DataSet, name: String, edits: Vec<Proposed>, select: &[String]) -> Result<Output, String> {
    check(&edits)?;
    if select.len() > MOST {
        return Err(format!("{} objects to select, over {MOST}", select.len()));
    }
    let mut command = Command::new(name);
    let mut new: HashMap<String, Prim> = HashMap::new();
    let mut moved: Vec<Edit> = Vec::new();
    let mut going = Removal::default();
    let mut named: HashSet<Prim> = HashSet::new();
    let mut order: Vec<Prim> = Vec::new();
    let mut tags: HashMap<Prim, BTreeMap<String, Option<String>>> = HashMap::new();
    for e in edits {
        let at = e.at.map(|at| place(&e.id, at)).transpose()?;
        let nodes = e.nodes.as_ref().map(|all| all.iter().map(|id| find(ds, &new, id)?.node().ok_or_else(|| format!("{id} isn't a node"))).collect::<Result<Vec<NodeIdx>, String>>()).transpose()?;
        let members = match &e.members {
            None => None,
            Some(all) => Some(all.iter().map(|(id, role)| Ok(Member { prim: find_member(ds, &new, id)?, role: ds.intern(role) })).collect::<Result<Vec<Member>, String>>()?),
        };
        named.extend(nodes.iter().flatten().map(|&n| Prim::Node(n)));
        named.extend(members.iter().flatten().map(|m| m.prim));
        let prim = if e.is_new() && !new.contains_key(&e.id) {
            let prim = match (at, nodes, members) {
                (Some(at), ..) => Prim::Node(command.add_node(ds, at)),
                (_, Some(nodes), _) => Prim::Way(command.add_way(ds, nodes)),
                (.., Some(members)) => Prim::Relation(command.add_relation(ds, members)),
                _ => {
                    let id = e.id;
                    return Err(format!("there is no object {id}"));
                }
            };
            new.insert(e.id, prim);
            prim
        } else {
            let prim = find(ds, &new, &e.id)?;
            if let (Prim::Node(node), Some(coord)) = (prim, at) {
                moved.push(Edit::Coord { node, coord });
            }
            if let (Prim::Way(way), Some(nodes)) = (prim, nodes) {
                if ds.way(way).nodes.iter().any(|&n| ds.meta(Prim::Node(n)).is_incomplete()) {
                    let id = e.id;
                    return Err(format!("some of the nodes of {id} weren't downloaded"));
                }
                going.nodes.insert(way, nodes);
            }
            if let (Prim::Relation(rel), Some(members)) = (prim, members) {
                going.members.insert(rel, members);
            }
            prim
        };
        if e.delete {
            going.deleted.insert(prim);
            continue;
        }
        named.insert(prim);
        for (key, value) in e.tags {
            let mine = tags.entry(prim).or_insert_with(|| {
                order.push(prim);
                BTreeMap::new()
            });
            mine.insert(key, value);
        }
    }
    let both = |going: &Removal| going.deleted.iter().filter(|p| named.contains(p)).min().map(|&p| ds.osm_id(p));
    if let Some(id) = both(&going) {
        return Err(format!("{id} is deleted, and other edits use it"));
    }
    going.kept = named.iter().filter_map(|p| p.node()).collect();
    going.settle(ds);
    if let Some(id) = both(&going) {
        return Err(format!("{id} would be left with too few nodes, and other edits use it"));
    }
    command.edits.extend(moved);
    for prim in order {
        let tags = ds.tags_with(prim, tags.remove(&prim).unwrap_or_default());
        command.push(Edit::Tags { prim, tags });
    }
    going.push_to(ds, &mut command);
    let select = select.iter().map(|id| find(ds, &new, id)).collect::<Result<Vec<Prim>, String>>()?;
    Ok(Output { command, select: (!select.is_empty()).then_some(select), message: None })
}

fn check_text(s: &str) -> Result<(), String> {
    let n = s.chars().count();
    if n > LONGEST_TAG {
        return Err(format!("{n} characters, over OSM's {LONGEST_TAG}"));
    }
    if s.chars().any(char::is_control) { Err("a line break or another character that isn't shown".into()) } else { Ok(()) }
}

fn find(ds: &DataSet, new: &HashMap<String, Prim>, id: &str) -> Result<Prim, String> {
    if let Some(&p) = new.get(id) {
        return Ok(p);
    }
    id.parse::<OsmId>().ok().and_then(|i| ds.find_live(i)).filter(|&p| !ds.meta(p).is_incomplete()).ok_or_else(|| format!("there is no object {id}"))
}

fn find_member(ds: &DataSet, new: &HashMap<String, Prim>, id: &str) -> Result<Prim, String> {
    if let Some(&p) = new.get(id) {
        return Ok(p);
    }
    id.parse::<OsmId>().ok().and_then(|i| ds.find(i)).filter(|&p| !ds.meta(p).is_deleted()).ok_or_else(|| format!("there is no object {id}"))
}

#[cfg(test)]
mod tests {
    use mapache_core::testkit::Builder;

    use super::*;

    fn edits(v: Value) -> Vec<Proposed> {
        from_json(&v).unwrap()
    }

    fn made(mut ds: DataSet, v: Value) -> Result<DataSet, String> {
        let before = ds.live_counts();
        let out = command(&mut ds, "x".into(), edits(v), &[])?;
        assert_eq!(ds.live_counts(), before, "nothing shows until it is applied");
        ds.apply_all(out.command.edits);
        Ok(ds)
    }

    fn town() -> DataSet {
        let mut b = Builder::new();
        let n: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0), (0.002, 0.0), (0.003, 0.0)].iter().map(|&(lat, lon)| b.point(lat, lon)).collect();
        b.way(&[n[0], n[1], n[2], n[3], n[0]], &[("building", "yes")]);
        let line = b.way(&[n[3], n[4], n[5]], &[("highway", "path")]);
        b.rel(&[(Prim::Way(line), "forward")], &[("type", "route")]);
        b.done()
    }

    #[test]
    fn json_and_back() {
        let one = |id: &str| Proposed { id: id.into(), ..Proposed::default() };
        let edits = vec![
            Proposed { tags: vec![("a".into(), Some("b".into())), ("c".into(), None)], ..one("n1") },
            Proposed { at: Some((1.0, 2.0)), ..one("new:1") },
            Proposed { nodes: Some(vec!["n1".into(), "new:1".into()]), ..one("w1") },
            Proposed { members: Some(vec![("w1".into(), "outer".into())]), ..one("r1") },
            Proposed { delete: true, ..one("n2") },
        ];
        assert_eq!(from_json(&to_json(&edits)).unwrap(), edits);
        for bad in [json!({}), json!([1]), json!([{ "tags": {} }]), json!([{ "id": "n1", "lat": 1 }]), json!([{ "id": "n1", "tag": {} }]), json!([{ "id": "n1", "tags": { "a": 1 } }]), json!([{ "id": "w1", "nodes": [1] }]), json!([{ "id": "r1", "members": ["w1"] }]), json!([{ "id": "n1", "delete": "yes" }])] {
            assert!(from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn how_much_at_once_has_a_limit() {
        let tag = |i: usize| (format!("k{i}"), Some("v".to_string()));
        let one = |tags: usize| Proposed { id: "n1".into(), tags: (0..tags).map(tag).collect(), ..Proposed::default() };
        assert!(check(&[one(3)]).is_ok());
        assert!(check(&vec![one(0); MOST + 1]).unwrap_err().contains("edits at once"));
        assert!(check(&[one(MOST_IN_ALL + 1)]).unwrap_err().contains("tags at once"));
        let mut ds = DataSet::new();
        assert!(command(&mut ds, "x".into(), Vec::new(), &vec!["n1".to_string(); MOST + 1]).err().unwrap().contains("to select"));
        let set = |id: &str, v: &str| Proposed { id: id.into(), tags: vec![("a".into(), Some(v.into()))], ..Proposed::default() };
        assert!(check(&[set("n1", "b"), set("n01", "c")]).unwrap_err().contains("two values"));
    }

    fn ids(ds: &DataSet, nodes: &[NodeIdx]) -> Vec<String> {
        nodes.iter().map(|&n| ds.osm_id(Prim::Node(n)).to_string()).collect()
    }

    #[test]
    fn objects_of_every_kind_are_made_and_changed() {
        let ds = made(
            town(),
            json!([
                { "id": "new:a", "lat": 0.004, "lon": 0.0 }, { "id": "new:b", "lat": 0.004, "lon": 0.001, "tags": { "barrier": "gate" } },
                { "id": "new:w", "nodes": ["n6", "new:a", "new:b"], "tags": { "highway": "track" } },
                { "id": "r9", "members": [{ "id": "w8", "role": "forward" }, { "id": "new:w" }] },
                { "id": "new:r", "members": [{ "id": "new:w", "role": "x" }] }, { "id": "new:r", "tags": { "type": "route" } },
                { "id": "n5", "lat": 0.0025, "lon": 0.0005 },
            ]),
        )
        .unwrap();
        assert_eq!(ds.live_counts(), (8, 3, 2));
        let r = ds.relation(ds.find_relation(9).unwrap());
        assert_eq!(r.members.iter().map(|m| ds.str(m.role)).collect::<Vec<_>>(), ["forward", ""]);
        let Prim::Way(w) = r.members[1].prim else { panic!() };
        assert_eq!((ds.way(w).nodes.len(), ds.tag(Prim::Way(w), "highway")), (3, Some("track")));
        assert_eq!(ds.relations_of(Prim::Way(w)).len(), 2);
        let at = ds.coord(ds.find_node(5).unwrap());
        assert!((at.lat() - 0.0025).abs() < 1e-7 && (at.lon() - 0.0005).abs() < 1e-7);
    }

    #[test]
    fn what_is_deleted_leaves_no_loose_ends() {
        let ds = made(town(), json!([{ "id": "w8", "delete": true }])).unwrap();
        assert_eq!(ds.live_counts(), (4, 1, 1));
        assert!(ds.relation(ds.find_relation(9).unwrap()).members.is_empty());
        let ds = made(town(), json!([{ "id": "n2", "delete": true }])).unwrap();
        assert_eq!(ids(&ds, &ds.way(ds.find_way(7).unwrap()).nodes), ["n1", "n3", "n4", "n1"]);
        let ds = made(town(), json!([{ "id": "n2", "delete": true }, { "id": "n3", "delete": true }])).unwrap();
        assert_eq!(ds.live_counts(), (3, 1, 1), "the square goes, with n1");
    }

    #[test]
    fn a_node_left_out_goes_if_nothing_has_it() {
        let ds = made(town(), json!([{ "id": "w8", "nodes": ["n4", "n6"] }])).unwrap();
        assert!(ds.find_live("n5".parse().unwrap()).is_none());
        let ds = made(town(), json!([{ "id": "w8", "nodes": ["n5", "n6"] }])).unwrap();
        assert!(ds.find_live("n4".parse().unwrap()).is_some(), "the square has it");
        let ds = made(town(), json!([{ "id": "w8", "nodes": ["n4", "n6"] }, { "id": "n5", "tags": { "natural": "tree" } }])).unwrap();
        assert!(ds.find_live("n5".parse().unwrap()).is_some());
        let ds = made(town(), json!([{ "id": "w8", "nodes": ["n4", "n5"] }, { "id": "new:1", "nodes": ["n5", "n6"], "tags": { "highway": "path" } }])).unwrap();
        assert_eq!(ds.live_counts(), (6, 3, 1));
    }

    #[test]
    fn edits_that_dont_fit_together_are_refused() {
        let many: Vec<String> = (0..=MOST_NODES).map(|i| format!("n{}", i % 6 + 1)).collect();
        for (v, why) in [
            (json!([{ "id": "n5", "lat": 0, "lon": 0 }, { "id": "n5", "lat": 0, "lon": 1 }]), "two places for n5"),
            (json!([{ "id": "w8", "nodes": ["n4", "n5"] }, { "id": "w8", "nodes": ["n4", "n6"] }]), "two lists of nodes for w8"),
            (json!([{ "id": "r9", "members": [] }, { "id": "r9", "members": [{ "id": "w7" }] }]), "two lists of members for r9"),
            (json!([{ "id": "n5", "delete": true }, { "id": "n5", "tags": { "a": "b" } }]), "n5 is changed and deleted"),
            (json!([{ "id": "new:1", "lat": 0, "lon": 0, "delete": true }]), "made and deleted"),
            (json!([{ "id": "n5", "delete": true }, { "id": "w8", "nodes": ["n4", "n5"] }]), "n5 is deleted, and other edits use it"),
            (json!([{ "id": "n5", "delete": true }, { "id": "n6", "delete": true }, { "id": "w8", "tags": { "a": "b" } }]), "w8 would be left with too few nodes"),
            (json!([{ "id": "w7", "lat": 0, "lon": 0 }]), "a place for w7, which isn't a node"),
            (json!([{ "id": "n1", "nodes": ["n1", "n2"] }]), "nodes for n1, which isn't a way"),
            (json!([{ "id": "w7", "members": [] }]), "members for w7, which isn't a relation"),
            (json!([{ "id": "new:1", "lat": 0, "lon": 0, "nodes": ["n1", "n2"] }]), "only one of"),
            (json!([{ "id": "w8", "nodes": ["n4", "w7"] }]), "w7 in the nodes of w8, which isn't a node"),
            (json!([{ "id": "w8", "nodes": ["n4"] }]), "too few nodes"),
            (json!([{ "id": "w8", "nodes": ["n4", "n5", "n4"] }]), "too few nodes"),
            (json!([{ "id": "w8", "nodes": ["n4", "n4", "n5"] }]), "n4 twice in a row"),
            (json!([{ "id": "w8", "nodes": many }]), "over OSM's 2000"),
            (json!([{ "id": "w8", "nodes": ["n4", "new:1"] }, { "id": "new:1", "lat": 0, "lon": 0 }]), "there is no object new:1"),
            (json!([{ "id": "r9", "members": [{ "id": "w99" }] }]), "there is no object w99"),
            (json!([{ "id": "r9", "members": [{ "id": "w7", "role": "a\nb" }] }]), "a role in r9"),
        ] {
            let e = made(town(), v.clone()).err().unwrap_or_else(|| panic!("{v} taken"));
            assert!(e.contains(why), "{v}: {e}");
        }
    }
}

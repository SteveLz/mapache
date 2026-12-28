use mapache_core::{flags, Command, DataSet, Edit, LatLon, Member, NodeIdx, Prim, Sym, Tags};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub object: Prim,
    pub id: String,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Made { tags: Vec<(String, String)>, area: bool },
    Deleted,
    Moved,
    Points,
    Tag { key: String, was: Option<String>, now: Option<String> },
    Member { id: String, was: Option<String>, now: Option<String> },
    Order,
}

#[derive(Default)]
struct Edited<'a> {
    made: bool,
    deleted: bool,
    at: Option<LatLon>,
    nodes: Option<&'a [NodeIdx]>,
    members: Option<&'a [Member]>,
    tags: Option<&'a Tags>,
}

pub fn of(ds: &DataSet, command: &Command) -> Vec<Change> {
    let mut order: Vec<Prim> = Vec::new();
    let mut all: FxHashMap<Prim, Edited> = FxHashMap::default();
    for e in &command.edits {
        let object = match e {
            Edit::Coord { node, .. } => Prim::Node(*node),
            Edit::WayNodes { way, .. } => Prim::Way(*way),
            Edit::Members { rel, .. } => Prim::Relation(*rel),
            Edit::Tags { prim, .. } | Edit::Flags { prim, .. } => *prim,
            Edit::Version { .. } => continue,
        };
        let edited = all.entry(object).or_insert_with(|| {
            order.push(object);
            Edited::default()
        });
        match e {
            Edit::Coord { coord, .. } => edited.at = Some(*coord),
            Edit::WayNodes { nodes, .. } => edited.nodes = Some(nodes),
            Edit::Members { members, .. } => edited.members = Some(members),
            Edit::Tags { tags, .. } => edited.tags = Some(tags),
            Edit::Flags { flags: f, .. } if f & flags::DELETED != 0 => edited.deleted = true,
            Edit::Flags { .. } => (edited.made, edited.deleted) = (!ds.is_live(object), false),
            Edit::Version { .. } => {}
        }
    }
    order.sort_by_key(|p| matches!(p, Prim::Relation(_)));
    let lines = all.iter().any(|(p, e)| matches!(p, Prim::Way(_)) && (e.made || e.deleted || e.nodes.is_some()));
    let mut out = Vec::new();
    for object in order {
        let edited = &all[&object];
        let bare = lines && matches!(object, Prim::Node(_)) && ds.tags(object).is_empty() && edited.tags.is_none_or(|t| t.is_empty());
        if (edited.made && edited.deleted) || (bare && (edited.made || edited.deleted)) {
            continue;
        }
        let id = ds.osm_id(object).to_string();
        out.extend(whats(ds, object, edited).into_iter().map(|what| Change { object, id: id.clone(), what }));
    }
    out
}

fn whats(ds: &DataSet, object: Prim, edited: &Edited) -> Vec<What> {
    let text = |s: Sym| ds.str(s).to_string();
    if edited.made {
        let tags = edited.tags.into_iter().flat_map(|t| t.iter()).map(|&(k, v)| (text(k), text(v))).collect();
        let area = edited.nodes.is_some_and(|n| n.len() > 3 && n.first() == n.last());
        return vec![What::Made { tags, area }];
    }
    if edited.deleted {
        return vec![What::Deleted];
    }
    let mut out = Vec::new();
    if let (Prim::Node(n), Some(at)) = (object, edited.at)
        && at != ds.coord(n)
    {
        out.push(What::Moved);
    }
    if let (Prim::Way(w), Some(nodes)) = (object, edited.nodes)
        && *nodes != *ds.way(w).nodes
    {
        out.push(What::Points);
    }
    if let Some(tags) = edited.tags {
        let was = ds.tags(object);
        let value = |tags: &[(Sym, Sym)], key: Sym| tags.iter().find(|(k, _)| *k == key).map(|(_, v)| text(*v));
        let new = tags.iter().map(|(k, _)| *k).filter(|k| was.iter().all(|(w, _)| w != k));
        for key in was.iter().map(|(k, _)| *k).chain(new) {
            let (was, now) = (value(was, key), value(tags, key));
            if was != now {
                out.push(What::Tag { key: text(key), was, now });
            }
        }
    }
    if let (Prim::Relation(r), Some(now)) = (object, edited.members) {
        out.extend(members(ds, &ds.relation(r).members, now));
    }
    out
}

fn members(ds: &DataSet, was: &[Member], now: &[Member]) -> Vec<What> {
    let mut order: Vec<Prim> = Vec::new();
    let mut roles: FxHashMap<Prim, [Vec<Sym>; 2]> = FxHashMap::default();
    for (side, list) in [was, now].into_iter().enumerate() {
        for m in list {
            let of = roles.entry(m.prim).or_insert_with(|| {
                order.push(m.prim);
                Default::default()
            });
            of[side].push(m.role);
        }
    }
    let mut out = Vec::new();
    for prim in order {
        let [mut before, mut after] = roles.remove(&prim).unwrap_or_default();
        before.retain(|role| match after.iter().position(|r| r == role) {
            Some(i) => {
                after.remove(i);
                false
            }
            None => true,
        });
        for i in 0..before.len().max(after.len()) {
            let role = |list: &[Sym]| list.get(i).map(|&r| ds.str(r).to_string());
            out.push(What::Member { id: ds.osm_id(prim).to_string(), was: role(&before), now: role(&after) });
        }
    }
    if out.is_empty() && was.iter().map(|m| m.prim).ne(now.iter().map(|m| m.prim)) {
        out.push(What::Order);
    }
    out
}

pub fn objects(changes: &[Change]) -> usize {
    changes.iter().map(|c| c.object).collect::<FxHashSet<_>>().len()
}

#[cfg(test)]
mod tests {
    use mapache_core::testkit::Builder;
    use serde_json::{json, Value};

    use crate::{ActionCall, Editor};

    fn editor() -> Editor {
        let mut b = Builder::new();
        let n = [b.point(0.0, 0.0), b.point(0.0, 0.001)];
        let bench = b.node(0.0, 0.002, &[("amenity", "bench"), ("ref", "7")]);
        let line = b.way(&n, &[("highway", "path"), ("name", "Old")]);
        b.rel(&[(mapache_core::Prim::Way(line), "forward"), (mapache_core::Prim::Node(bench), "")], &[("type", "route")]);
        let mut e = Editor::new();
        e.add_layer(crate::Layer::new("test", b.done(), None));
        e
    }

    fn shown(e: &mut Editor, params: Value) -> Result<(mapache_core::Command, Vec<super::Change>), String> {
        e.preview_fix(&ActionCall::new("edit.apply", params), &[]).unwrap()
    }

    fn told(e: &mut Editor, edits: Value) -> Vec<String> {
        let (_, changes) = shown(e, json!({ "edits": edits })).unwrap();
        changes.iter().map(|c| format!("{} {:?}", c.id, c.what)).collect()
    }

    #[test]
    fn what_edits_change_is_told_and_nothing_is_changed() {
        let mut e = editor();
        let state = |e: &Editor| {
            let l = e.layer().unwrap();
            (l.ds.generation(), l.ds.live_counts(), l.ds.alloc_mark(), l.history.len_done(), l.is_dirty(), l.selection().to_vec(), e.journal().len())
        };
        let before = state(&e);
        assert_eq!(told(&mut e, json!([{ "id": "w4", "tags": { "name": "New", "surface": "dirt", "highway": "path" } }])), [r#"w4 Tag { key: "name", was: Some("Old"), now: Some("New") }"#, r#"w4 Tag { key: "surface", was: None, now: Some("dirt") }"#]);
        assert_eq!(told(&mut e, json!([{ "id": "n3", "lat": 1.0, "lon": 1.0, "tags": { "ref": null } }])), ["n3 Moved", r#"n3 Tag { key: "ref", was: Some("7"), now: None }"#]);
        assert!(told(&mut e, json!([{ "id": "n3", "tags": { "ref": "7" } }])).is_empty());
        assert_eq!(told(&mut e, json!([{ "id": "w4", "delete": true }])), ["w4 Deleted", r#"r5 Member { id: "w4", was: Some("forward"), now: None }"#]);
        let made = json!([{ "id": "new:a", "lat": 0.0, "lon": 0.003 }, { "id": "new:t", "lat": 0.0, "lon": 0.004, "tags": { "natural": "tree" } }, { "id": "new:w", "nodes": ["n2", "new:a"], "tags": { "highway": "path" } }]);
        let new: Vec<String> = told(&mut e, made).iter().map(|s| s.split_once(' ').unwrap().1.to_string()).collect();
        assert_eq!(new, [r#"Made { tags: [("natural", "tree")], area: false }"#, r#"Made { tags: [("highway", "path")], area: false }"#]);
        assert_eq!(told(&mut e, json!([{ "id": "r5", "members": [{ "id": "w4", "role": "" }, { "id": "n3" }, { "id": "n3", "role": "stop" }] }])), [r#"r5 Member { id: "w4", was: Some("forward"), now: Some("") }"#, r#"r5 Member { id: "n3", was: None, now: Some("stop") }"#]);
        assert_eq!(told(&mut e, json!([{ "id": "r5", "members": [{ "id": "n3" }, { "id": "w4", "role": "forward" }] }])), ["r5 Order"]);
        assert!(shown(&mut e, json!({ "edits": [{ "id": "n99", "tags": { "a": "b" } }] })).unwrap_err().contains("n99"));
        assert!(told(&mut e, json!([{ "id": "n3", "tags": { "ref": "7" } }])).is_empty());
        assert_eq!(state(&e), before);
    }

    #[test]
    fn edits_shown_are_made_as_any_others() {
        let mut e = editor();
        let add = json!({ "edits": [{ "id": "new:1", "lat": 0.0, "lon": 0.003, "tags": { "amenity": "bench" } }], "select": ["new:1"] });
        for times in 1..=3 {
            shown(&mut e, add.clone()).unwrap();
            assert_eq!(e.trials(), times, "the one before isn't good any more");
        }
        let steps = e.layer().unwrap().history.len_done();
        e.run(&ActionCall::new("edit.apply", add)).unwrap();
        let l = e.layer().unwrap();
        assert_eq!((l.history.len_done(), l.selection().len(), l.ds.osm_id(l.selection()[0]).to_string()), (steps + 1, 1, "n-1".to_string()));
    }
}

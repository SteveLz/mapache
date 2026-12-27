use std::collections::{BTreeMap, HashMap, HashSet};

use mapache_core::{Command, DataSet, Edit, LatLon, OsmId, Prim, LONGEST_TAG};
use serde_json::{json, Map, Value};

use crate::Output;

const MOST: usize = 50_000;
const MOST_TAGS: usize = 10 * MOST;

#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    pub id: String,
    pub new_at: Option<(f64, f64)>,
    pub tags: Vec<(String, Option<String>)>,
}

pub fn to_json(edits: &[Proposed]) -> Value {
    let one = |e: &Proposed| {
        let mut tags = Map::new();
        for (k, v) in &e.tags {
            tags.insert(k.clone(), json!(v));
        }
        let mut o = json!({ "id": e.id, "tags": tags });
        if let Some((lat, lon)) = e.new_at {
            o["lat"] = json!(lat);
            o["lon"] = json!(lon);
        }
        o
    };
    edits.iter().map(one).collect()
}

pub fn from_json(edits: &Value) -> Result<Vec<Proposed>, String> {
    let one = |v: &Value| {
        let o = v.as_object().ok_or("missing the edit's object {id, tags[, lat, lon]}")?;
        if let Some(k) = o.keys().find(|k| !["id", "tags", "lat", "lon"].contains(&k.as_str())) {
            return Err(format!("unknown \"{k}\" in an edit (id, tags, lat, lon)"));
        }
        let id = o.get("id").and_then(Value::as_str).ok_or("missing \"id\" in an edit")?.to_string();
        let new_at = match (o.get("lat"), o.get("lon")) {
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
        Ok(Proposed { id, new_at, tags })
    };
    edits.as_array().ok_or("missing \"edits\" (a list of {id, tags[, lat, lon]})")?.iter().map(one).collect()
}

pub fn check(edits: &[Proposed]) -> Result<(), String> {
    if edits.len() > MOST {
        return Err(format!("{} edits at once, over {MOST}", edits.len()));
    }
    let tags: usize = edits.iter().map(|e| e.tags.len()).sum();
    if tags > MOST_TAGS {
        return Err(format!("{tags} tags at once, over {MOST_TAGS}"));
    }
    let mut new: HashSet<&str> = HashSet::new();
    let mut values: HashMap<(String, &str), &Option<String>> = HashMap::new();
    for Proposed { id, new_at, tags } in edits {
        if let Some(at) = new_at {
            if !id.starts_with("new:") {
                return Err(format!("a new object's id must start with \"new:\", not \"{id}\""));
            }
            place(id, *at)?;
            if !new.insert(id) {
                return Err(format!("two new objects are {id}"));
            }
        } else if id.starts_with("new:") && !new.contains(id.as_str()) {
            return Err(format!("there is no object {id}"));
        }
        let object = id.parse::<OsmId>().map_or_else(|_| id.clone(), |i| i.to_string());
        for (key, value) in tags {
            if key.trim().is_empty() || value.as_ref().is_some_and(|v| v.trim().is_empty()) {
                return Err(format!("an empty key or value on {id}"));
            }
            if let Some(value) = value {
                check_text(key).and_then(|()| check_text(value)).map_err(|e| format!("{} on {id}: {e}", key.chars().take(40).collect::<String>()))?;
            }
            if values.insert((object.clone(), key), value).is_some_and(|before| before != value) {
                return Err(format!("two values for {key} on {id}"));
            }
        }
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
    let mut order: Vec<Prim> = Vec::new();
    let mut tags: HashMap<Prim, BTreeMap<String, Option<String>>> = HashMap::new();
    for Proposed { id, new_at, tags: changes } in edits {
        let prim = match new_at {
            Some(at) => {
                let prim = Prim::Node(command.add_node(ds, place(&id, at)?));
                new.insert(id, prim);
                prim
            }
            None => find(ds, &new, &id)?,
        };
        for (key, value) in changes {
            let mine = tags.entry(prim).or_insert_with(|| {
                order.push(prim);
                BTreeMap::new()
            });
            mine.insert(key, value);
        }
    }
    for prim in order {
        let tags = ds.tags_with(prim, tags.remove(&prim).unwrap_or_default());
        command.push(Edit::Tags { prim, tags });
    }
    let select = select.iter().map(|id| find(ds, &new, id)).collect::<Result<Vec<Prim>, String>>()?;
    Ok(Output { command, select: (!select.is_empty()).then_some(select) })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_back() {
        let edits = vec![Proposed { id: "n1".into(), new_at: None, tags: vec![("a".into(), Some("b".into())), ("c".into(), None)] }, Proposed { id: "new:1".into(), new_at: Some((1.0, 2.0)), tags: vec![] }];
        assert_eq!(from_json(&to_json(&edits)).unwrap(), edits);
        for bad in [json!({}), json!([1]), json!([{ "tags": {} }]), json!([{ "id": "n1", "lat": 1 }]), json!([{ "id": "n1", "tag": {} }]), json!([{ "id": "n1", "tags": { "a": 1 } }])] {
            assert!(from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn how_much_at_once_has_a_limit() {
        let tag = |i: usize| (format!("k{i}"), Some("v".to_string()));
        let one = |tags: usize| Proposed { id: "n1".into(), new_at: None, tags: (0..tags).map(tag).collect() };
        assert!(check(&[one(3)]).is_ok());
        assert!(check(&vec![one(0); MOST + 1]).unwrap_err().contains("edits at once"));
        assert!(check(&[one(MOST_TAGS + 1)]).unwrap_err().contains("tags at once"));
        let mut ds = DataSet::new();
        assert!(command(&mut ds, "x".into(), Vec::new(), &vec!["n1".to_string(); MOST + 1]).err().unwrap().contains("to select"));
        let set = |id: &str, v: &str| Proposed { id: id.into(), new_at: None, tags: vec![("a".into(), Some(v.into()))] };
        assert!(check(&[set("n1", "b"), set("n01", "c")]).unwrap_err().contains("two values"));
    }
}

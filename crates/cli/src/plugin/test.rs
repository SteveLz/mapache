use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mapache_core::Prim;
use mapache_editor::Editor;
use mapache_plugins::{Level, Plugin};
use serde_json::{json, Map, Value};

const KEYS: [&str; 10] = ["data", "language", "tool", "select", "params", "check", "action", "area", "answers", "expect"];

pub fn run(folder: &Path, accept: bool) -> Result<(), String> {
    let dir = folder.join("tests");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    let given: BTreeSet<PathBuf> = files.iter().filter_map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(f).ok()?).ok()).flat_map(|t| t["answers"].as_object().into_iter().flat_map(|a| a.values()).filter_map(|v| v.as_str().map(|v| dir.join(v))).collect::<Vec<_>>()).collect();
    files.retain(|f| !given.contains(f));
    files.sort();
    if files.is_empty() {
        return Err(format!("no tests in {}: a .json for each", dir.display()));
    }
    let mut failed = 0;
    for file in &files {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        match one(folder, file, accept) {
            Ok(said) => println!("{said:8} {name}"),
            Err(why) => {
                failed += 1;
                println!("FAILED   {name}\n{why}");
            }
        }
    }
    if failed == 0 { Ok(()) } else { Err(format!("{failed} of {} failed", files.len())) }
}

fn one(folder: &Path, file: &Path, accept: bool) -> Result<&'static str, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut test: Map<String, Value> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(odd) = test.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("\"{odd}\" isn't one of {}", KEYS.join(", ")));
    }
    let (got, mistake) = outcome(folder, file.parent().unwrap_or(folder), &test)?;
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    match test.get("expect") {
        Some(expected) if same(expected, &got) => Ok("ok"),
        _ if accept && mistake => Err(format!("a mistake in the plugin isn't what to expect of it:\n{}", pretty(&got))),
        _ if accept => {
            test.insert("expect".into(), got);
            std::fs::write(file, pretty(&Value::Object(test)) + "\n").map_err(|e| e.to_string())?;
            Ok("accepted")
        }
        Some(expected) => Err(format!("expected {}\ngot {}", pretty(expected), pretty(&got))),
        None => Err(format!("it is new: it has no \"expect\". If this is right, run it with --accept:\n{}", pretty(&got))),
    }
}

fn outcome(folder: &Path, dir: &Path, test: &Map<String, Value>) -> Result<(Value, bool), String> {
    let text = |key: &str| match test.get(key) {
        None => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or(format!("\"{key}\" must be a text")),
    };
    let data = || Ok::<_, String>(json!({ "path": dir.join(text("data")?.ok_or("it has no \"data\": a file of map data beside it")?) }));
    let language = text("language")?.unwrap_or("en");
    let plugin = Plugin::load(folder, language)?;
    let manifest = plugin.manifest().clone();
    let mut editor = Editor::new();
    editor.check_wait = Duration::from_secs(60);
    plugin.answer_with(answers(dir, test)?);
    super::add(&mut editor, plugin.clone());
    editor.set_language(language);
    let got = match (text("tool")?, text("check")?, text("action")?) {
        (Some(tool), None, None) => {
            if manifest.tools.iter().all(|t| t.id != tool) {
                return Err(format!("the plugin has no tool \"{tool}\""));
            }
            editor.run_id("file.open", data()?)?;
            editor.run_id("selection.set", json!({ "ids": test.get("select").ok_or("it has no \"select\": the ids the tool is run on")? }))?;
            let before = seen(&editor);
            let params = test.get("params").cloned().unwrap_or_else(|| json!({}));
            super::check_names(&manifest, tool, &params)?;
            match editor.run_id(&format!("tool.{}.{tool}", manifest.id), params) {
                Ok(done) => {
                    let mut got = json!({ "changes": changes(before, seen(&editor)), "selected": editor.selection().iter().filter_map(|&p| editor.osm_id(p)).map(|i| i.to_string()).collect::<Vec<_>>() });
                    if !done["message"].is_null() {
                        got["message"] = done["message"].clone();
                    }
                    got
                }
                Err(why) => json!({ "error": why }),
            }
        }
        (None, None, Some(action)) => {
            let entry = manifest.actions.iter().find(|a| a.id == action).ok_or(format!("the plugin has no action \"{action}\""))?;
            if entry.review.is_some() {
                editor.run_id("file.open", data()?)?;
            } else if test.contains_key("data") {
                return Err(format!("the action \"{action}\" has no \"review\" in plugin.json, so it never sees \"data\""));
            }
            let area = test.get("area").ok_or("it has no \"area\": [min_lat, min_lon, max_lat, max_lon]")?;
            match editor.run_id(&mapache_plugins::action_id(&manifest.id, action), json!({ "bbox": area })) {
                Ok(found) => {
                    let mut got = json!({ "findings": found["findings"].as_array().into_iter().flatten().map(finding).collect::<Vec<_>>() });
                    if !found["left_out"].is_null() {
                        got["left_out"] = found["left_out"].clone();
                    }
                    got
                }
                Err(why) => json!({ "error": why }),
            }
        }
        (None, Some(check), None) => {
            if manifest.checks.iter().all(|c| c.id != check) {
                return Err(format!("the plugin has no check \"{check}\""));
            }
            editor.run_id("file.open", data()?)?;
            let issues = super::issues_in(&mut editor, &manifest.id)?;
            let code = json!(format!("{}/{check}", manifest.id));
            json!({ "issues": issues.iter().filter(|i| i["code"] == code).map(issue).collect::<Vec<_>>() })
        }
        _ => return Err("it needs one of \"tool\", \"check\" and \"action\"".into()),
    };
    let mistake = got.get("error").is_some() && plugin.log().iter().any(|l| l.level == Level::Error);
    Ok((got, mistake))
}

fn answers(dir: &Path, test: &Map<String, Value>) -> Result<HashMap<String, String>, String> {
    let Some(given) = test.get("answers") else { return Ok(HashMap::new()) };
    let given = given.as_object().ok_or("\"answers\" must have a file for each address")?;
    given
        .iter()
        .map(|(url, file)| {
            let file = file.as_str().ok_or("\"answers\" must have a file for each address")?;
            std::fs::read_to_string(dir.join(file)).map(|text| (url.clone(), text)).map_err(|e| format!("{file}: {e}"))
        })
        .collect()
}

#[derive(PartialEq)]
struct Seen {
    tags: BTreeMap<String, String>,
    shape: Map<String, Value>,
}

fn seen(editor: &Editor) -> Vec<(String, Seen)> {
    let Some(l) = editor.layer() else { return Vec::new() };
    let ds = &l.ds;
    let one = |p: Prim| {
        let mut shape = Map::new();
        match p {
            Prim::Node(n) => {
                if !ds.meta(p).is_incomplete() {
                    let c = ds.coord(n);
                    shape.extend([("lat".into(), json!(c.lat())), ("lon".into(), json!(c.lon()))]);
                }
            }
            Prim::Way(w) => {
                shape.insert("nodes".into(), json!(ds.id_strings(ds.way(w).nodes.iter().map(|&n| Prim::Node(n)))));
            }
            Prim::Relation(r) => {
                let members = ds.relation(r).members.iter().map(|m| json!({ "id": ds.osm_id(m.prim).to_string(), "role": ds.str(m.role) }));
                shape.insert("members".into(), members.collect());
            }
        }
        (ds.osm_id(p).to_string(), Seen { tags: ds.tag_vec(p).into_iter().collect(), shape })
    };
    ds.prims().filter(|&p| ds.is_live(p)).map(one).collect()
}

fn changes(before: Vec<(String, Seen)>, now: Vec<(String, Seen)>) -> Vec<Value> {
    let there: BTreeSet<String> = now.iter().map(|(id, _)| id.clone()).collect();
    let deleted: Vec<Value> = before.iter().filter(|(id, _)| !there.contains(id)).map(|(id, _)| json!({ "id": id, "deleted": true })).collect();
    let before: BTreeMap<String, Seen> = before.into_iter().collect();
    let (mut made, mut changed) = (Vec::new(), Vec::new());
    for (id, is) in now {
        let mut o = Map::from_iter([("id".to_string(), json!(id))]);
        let Some(was) = before.get(&id) else {
            o.insert("tags".into(), json!(is.tags));
            o.extend(is.shape);
            made.push(Value::Object(o));
            continue;
        };
        if *was == is {
            continue;
        }
        if was.tags != is.tags {
            let mut tags: Map<String, Value> = was.tags.keys().filter(|k| !is.tags.contains_key(*k)).map(|k| (k.clone(), Value::Null)).collect();
            tags.extend(is.tags.iter().filter(|(k, v)| was.tags.get(*k) != Some(v)).map(|(k, v)| (k.clone(), json!(v))));
            o.insert("tags".into(), Value::Object(tags));
        }
        if was.shape != is.shape {
            o.extend(is.shape);
        }
        changed.push(Value::Object(o));
    }
    made.into_iter().chain(changed).chain(deleted).collect()
}

fn issue(i: &Value) -> Value {
    let mut out = json!({ "severity": i["severity"], "detail": i["detail"], "ids": i["ids"] });
    for optional in ["key", "at"] {
        if !i[optional].is_null() {
            out[optional] = i[optional].clone();
        }
    }
    if !i["fix"].is_null() {
        out["fix"] = fix(&i["fix"]);
    }
    out
}

fn fix(f: &Value) -> Value {
    json!({ "label": f["label"], "edits": f["params"]["edits"] })
}

fn finding(f: &Value) -> Value {
    let mut out = f.clone();
    if !f["fix"].is_null() {
        out["fix"] = fix(&f["fix"]);
    }
    out
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => matches!((a.as_f64(), b.as_f64()), (Some(a), Some(b)) if (a - b).abs() <= 1e-6),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| same(a, b))),
        _ => a == b,
    }
}

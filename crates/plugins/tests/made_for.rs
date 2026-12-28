use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use mapache_editor::Editor;
use mapache_plugins::Plugin;
use serde_json::{json, Value};

const VERSIONS: [&str; 1] = ["0.2"];

fn folder(version: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/made-for").join(version)
}

fn editor(version: &str, language: &str) -> (Plugin, String, Editor) {
    let plugin = Plugin::load(&folder(version).join(language), "en").unwrap_or_else(|e| panic!("{version}, {language}: {e}"));
    plugin.answer_with(HashMap::from([("https://example.org/ask?40,0.5,41,1.5".to_string(), "Hello".to_string())]));
    let mut e = Editor::new();
    e.check_wait = Duration::from_secs(30);
    e.add_module(Box::new(plugin.clone()), true);
    e.run_id("file.open", json!({ "path": folder(version).join("street.osm") })).unwrap();
    (plugin, format!("made-in-{language}"), e)
}

#[test]
fn there_is_one_of_each_version() {
    assert_eq!(VERSIONS.last(), Some(&mapache_plugins::API));
}

#[test]
fn made_for_0_2() {
    for language in ["rust", "javascript"] {
        let (plugin, id, mut e) = editor("0.2", language);

        let found = |e: &mut Editor| -> Vec<Value> { e.run_id("data.validate", json!({ "scope": "all" })).unwrap().as_array().unwrap().iter().filter(|i| i["plugin"] == json!(id)).cloned().collect() };
        let issues = found(&mut e);
        let red = issues.iter().find(|i| i["ids"] == json!(["n4"])).unwrap_or_else(|| panic!("{language}: {issues:?}, {:?}", plugin.log()));
        assert_eq!((issues.len(), &red["message"], &red["detail"], &red["key"], &red["at"], &red["severity"]), (2, &json!("A bench"), &json!("bench red w1"), &json!("colour"), &json!([0.0001, 0.0005]), &json!("warning")), "{language}");
        e.run_id("issue.fix", json!({ "id": red["id"] })).unwrap();
        assert!(found(&mut e).iter().any(|i| i["detail"] == "bench blue w1"), "{language}");
        e.run_id("edit.undo", json!({})).unwrap();

        e.run_id("selection.set", json!({ "ids": ["w1"] })).unwrap();
        let done = e.run_id(&format!("tool.{id}.all"), json!({ "many": 3, "side": "right" })).unwrap_or_else(|e| panic!("{language}: {e}, {:?}", plugin.log()));
        assert_eq!(done["message"], "all 10 3 yes A right | en n4,n5 green,red r1w1 yesnono | 223 271 yesno 90 10 10 11 56 0 2 12 10", "{language}");
        let ds = &e.layer().unwrap().ds;
        let get = |id: &str| ds.find_live(id.parse().unwrap());
        assert_eq!(ds.live_counts(), (4, 2, 2), "{language}");
        assert!(get("n5").is_none() && get("n3").is_none(), "{language}: deleted, and left out of its line");
        let (road, site) = (get("w1").unwrap(), e.selection()[0]);
        assert_eq!((ds.tag(road, "name"), ds.tag(road, "note"), ds.way(road.way().unwrap()).nodes.len()), (Some("A"), None, 2), "{language}");
        assert_eq!(ds.coord(get("n4").unwrap().node().unwrap()).lat(), 0.0002, "{language}");
        assert_eq!(ds.str(ds.relation(get("r1").unwrap().relation().unwrap()).members[0].role), "b", "{language}");
        let house = &ds.relation(site.relation().unwrap()).members[0];
        assert_eq!((ds.str(house.role), ds.tag(house.prim, "building"), ds.way(house.prim.way().unwrap()).nodes.len()), ("house", Some("yes"), 4), "{language}");

        let found = e.run_id(&mapache_plugins::action_id(&id, "ask"), json!({ "bbox": [40, 0.5, 41, 1.5] })).unwrap();
        assert_eq!(found["findings"], json!([{ "title": "ask: Hello", "detail": "blue 40 {}", "severity": "warning", "ids": ["n4"], "at": [0.0, 0.0], "link": "https://example.org/page",
            "fix": { "label": "Blue", "action": "edit.apply", "params": { "name": "Blue (Made for 0.2)", "edits": [{ "id": "n4", "tags": { "colour": "blue" } }] } } }]), "{language}");
        assert_eq!(found["left_out"], 0, "{language}");
        let log: Vec<String> = plugin.log().into_iter().map(|l| l.text).collect();
        assert_eq!((log.as_slice(), plugin.stopped()), (["ran".to_string()].as_slice(), vec![]), "{language}");
    }
}

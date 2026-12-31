use std::path::PathBuf;

use mapache_core::{geodesy, query::Query, LatLon, Prim};
use mapache_editor::Editor;
use mapache_plugins::Plugin;
use serde_json::json;

fn example(name: &str) -> Plugin {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples").join(name);
    Plugin::load(&folder, "en").unwrap_or_else(|e| panic!("{name}: {e} (built with `make plugins`?)"))
}

fn trees(e: &Editor) -> Vec<LatLon> {
    let ds = &e.layer().unwrap().ds;
    Query::parse("natural=tree").unwrap().run(ds).into_iter().filter_map(|p: Prim| p.node()).map(|n| ds.coord(n)).collect()
}

#[test]
#[ignore = "needs the example built: make plugins"]
fn tree_row() {
    let mut e = Editor::new();
    e.add_module(Box::new(example("tree-row")), true);
    e.run_id("file.new", json!({})).unwrap();
    let end = 100.0 / geodesy::distance_deg((0.0, 0.0), (0.0, 1.0));
    e.run_id("draw.way", json!({ "nodes": [[0.0, 0.0], [0.0, end / 2.0], [0.0, end]], "tags": { "natural": "tree_row" } })).unwrap();
    let row = |e: &mut Editor| e.run_id("selection.query", json!({ "query": "natural=tree_row" })).unwrap();

    row(&mut e);
    e.run_id("tool.tree-row.trees", json!({ "count": 10 })).unwrap();
    let ten = trees(&e);
    assert_eq!(ten.len(), 10);
    assert!((geodesy::distance(LatLon::from_degrees(0.0, 0.0), ten[0]) - 5.0).abs() < 0.05, "half a gap from the end");
    for s in ten.windows(2) {
        assert!((geodesy::distance(s[0], s[1]) - 10.0).abs() < 0.05, "evenly");
    }
    e.run_id("edit.undo", json!({})).unwrap();
    assert!(trees(&e).is_empty(), "one step");

    row(&mut e);
    e.run_id("tool.tree-row.trees", json!({ "count": 5 })).unwrap();
    let middle = LatLon::from_degrees(0.0, end / 2.0);
    let nearest = trees(&e).into_iter().map(|t| geodesy::distance(t, middle)).fold(f64::MAX, f64::min);
    assert!((0.1..0.5).contains(&nearest), "beside the node, not on it: {nearest}");
    let issues = e.run_id("data.validate", json!({})).unwrap();
    assert!(issues.as_array().unwrap().iter().all(|i| i["code"] != "duplicate_nodes"), "{issues}");
    e.run_id("edit.undo", json!({})).unwrap();

    row(&mut e);
    e.run_id("tool.tree-row.trees", json!({ "spacing": 20 })).unwrap();
    assert_eq!(trees(&e).len(), 5);
    e.run_id("edit.undo", json!({})).unwrap();
    row(&mut e);
    assert!(e.run_id("tool.tree-row.trees", json!({ "count": 500 })).unwrap_err().contains("too short"));
}

#[test]
fn street_names() {
    let mut e = Editor::new();
    e.check_wait = std::time::Duration::from_secs(30);
    e.add_module(Box::new(example("street-names")), true);
    let file = std::env::temp_dir().join(format!("mapache-street-names-{}.osm", std::process::id()));
    let houses = [("Calle Mayor", 0.0), ("calle mayór", 0.0002), ("Calle Mayro", 0.0004), ("Calle 6", 0.0006), ("Calle Real", 0.0008), ("Kale Nagusia", 0.001), ("Calle Mayro", 0.0295)];
    let house = |(i, (street, lon)): (usize, &(&str, f64))| format!(r#"<node id="{}" version="1" lat="40.0005" lon="{lon}"><tag k="addr:street" v="{street}"/></node>"#, 100 + i);
    std::fs::write(
        &file,
        format!(
            r#"<osm version="0.6"><bounds minlat="39.99" minlon="-0.01" maxlat="40.01" maxlon="0.03"/>
            <node id="1" version="1" lat="40" lon="0"/><node id="2" version="1" lat="40" lon="0.03"/><node id="3" version="1" lat="40.001" lon="0"/><node id="4" version="1" lat="40.001" lon="0.002"/>{}
            <way id="1" version="1"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/><tag k="name" v="Calle Mayor"/><tag k="name:eu" v="Kale Nagusia"/></way>
            <way id="2" version="1"><nd ref="3"/><nd ref="4"/><tag k="highway" v="residential"/><tag k="name" v="Calle 5"/></way></osm>"#,
            houses.iter().enumerate().map(house).collect::<String>()
        ),
    )
    .unwrap();
    e.run_id("file.open", json!({ "path": file })).unwrap();
    let _ = std::fs::remove_file(&file);
    let found = |e: &mut Editor| {
        let all = e.run_id("data.validate", json!({ "scope": "all" })).unwrap();
        all.as_array().unwrap().iter().filter(|i| i["code"] == "street-names/unknown-street").cloned().collect::<Vec<_>>()
    };
    let issues = found(&mut e);
    let mut said: Vec<(String, Option<&str>)> = issues.iter().map(|i| (i["ids"][0].as_str().unwrap().to_string(), i["fix"]["label"].as_str())).collect();
    said.sort();
    let mayor = Some("Change to “Calle Mayor”");
    assert_eq!(said, [("n101".into(), mayor), ("n102".into(), mayor), ("n103".into(), None), ("n104".into(), None)]);
    let i = issues.iter().find(|i| i["ids"][0] == "n102").unwrap();
    assert_eq!((i["severity"].as_str(), i["key"].as_str(), i["detail"].as_str()), (Some("warning"), Some("addr:street"), Some("Calle Mayro")));
    e.run_id("issue.fix", json!({ "id": i["id"] })).unwrap();
    assert_eq!(found(&mut e).len(), 3);
    e.set_language("es");
    assert!(found(&mut e).iter().any(|i| i["fix"]["label"] == "Cambiar a «Calle Mayor»" && i["message"] == "Ninguna calle cercana se llama así"));
}

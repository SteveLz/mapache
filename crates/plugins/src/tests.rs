use std::path::{Path, PathBuf};
use std::time::Instant;

use mapache_core::testkit::Builder;
use mapache_core::{DataSet, LatLon, Prim};
use mapache_editor::{ActionCall, Editor};
use serde_json::{json, Value};

use crate::runtime::{Brings, Code, Edit, Kind, Outcome, Place};
use crate::{adapter, Level, Manifest, Plugin};

const TOOLS: Brings = Brings { tools: true, checks: false, actions: false, reviews: false };

pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new(name: &str) -> Folder {
        let p = std::env::temp_dir().join(format!("mapache-plugin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn manifest() -> Value {
    json!({
        "format": "mapache-plugin/1", "api": "0.2", "id": "hand-made",
        "name": { "en": "Hand made", "es": "Hecho a mano" }, "description": "For tests",
        "version": "1", "author": "Mapache", "licence": "CC0-1.0", "file": "code.wasm",
        "tools": [{
            "id": "trees", "name": { "en": "Trees", "es": "Árboles" }, "description": "Adds trees",
            "applies": { "types": ["way"], "max": 1, "query": "highway", "hint": { "en": "Select one road", "es": "Selecciona una vía" } },
            "params": [
                { "name": "many", "label": "Many", "kind": "count", "min": 1, "max": 9 },
                { "name": "gap", "label": "Gap", "kind": "number", "default": 5, "min": 1, "max": 10, "unit": "m" },
                { "name": "side", "label": "Side", "kind": "choice", "default": "left", "options": [{ "value": "left", "label": "Left" }, { "value": "right", "label": "Right" }] }
            ]
        }]
    })
}

pub(crate) fn module(body: &str, data: &[u8], imports: &str) -> Vec<u8> {
    let data: String = data.iter().map(|b| format!("\\{b:02x}")).collect();
    let mut wasm = wat::parse_str(format!(
        r#"(module {imports}
            (memory (export "memory") 4)
            (global $free (mut i32) (i32.const 131072))
            (data (i32.const 1024) "{data}")
            (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                (global.get $free)
                (global.set $free (i32.add (global.get $free) (i32.and (i32.add (local.get 3) (i32.const 15)) (i32.const -8)))))
            (func (export "run") (param i32 i32 i32 i32 i32 i32) (result i32) {body}))"#
    ))
    .unwrap();
    let mut resolve = wit_parser::Resolve::default();
    let (package, _) = resolve.push_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/api")).unwrap();
    let world = resolve.select_world(&[package], Some("tool-plugin")).unwrap();
    wit_component::embed_component_metadata(&mut wasm, &resolve, world, wit_component::StringEncoding::UTF8, false).unwrap();
    wasm
}

pub(crate) fn trees() -> Vec<u8> {
    const AT: u32 = 1024;
    let mut m: Vec<u8> = vec![0; 32];
    let word = |m: &mut Vec<u8>, at: usize, v: u32| m[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let text = |m: &mut Vec<u8>, s: &str| {
        let at = AT + m.len() as u32;
        m.extend(s.bytes());
        m.resize(m.len().next_multiple_of(8), 0);
        (at, s.len() as u32)
    };
    let (key, value) = (text(&mut m, "natural"), text(&mut m, "tree"));
    let ids = [text(&mut m, "new:1"), text(&mut m, "new:2")];
    let words = |m: &mut Vec<u8>, v: &[u32]| {
        let at = AT + m.len() as u32;
        m.extend(v.iter().flat_map(|w| w.to_le_bytes()));
        m.resize(m.len().next_multiple_of(8), 0);
        at
    };
    let tags = words(&mut m, &[key.0, key.1, value.0, value.1]);
    let select = words(&mut m, &[ids[0].0, ids[0].1, ids[1].0, ids[1].1]);
    let edits = AT + m.len() as u32;
    for (i, id) in ids.iter().enumerate() {
        m.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        m.extend([id.0, id.1].iter().flat_map(|w| w.to_le_bytes()));
        m.extend([0.0005, 0.001 * (i as f64 + 1.0)].iter().flat_map(|f: &f64| f.to_le_bytes()));
        m.extend([tags, 1].iter().flat_map(|w| w.to_le_bytes()));
    }
    for (at, v) in [(4, edits), (8, 2), (12, select), (16, 2)] {
        word(&mut m, at, v);
    }
    module("(i32.const 1024)", &m, "")
}

fn plugin(name: &str, code: &[u8]) -> Plugin {
    let f = Folder::new(name);
    std::fs::write(f.0.join("plugin.json"), manifest().to_string()).unwrap();
    std::fs::write(f.0.join("code.wasm"), code).unwrap();
    Plugin::load(&f.0, "en").unwrap()
}

fn road() -> (DataSet, Prim) {
    let mut b = Builder::new();
    let nodes = [b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.0, 0.003)];
    let w = b.way(&nodes, &[("highway", "residential"), ("name", "A")]);
    (b.done(), Prim::Way(w))
}

fn editor(plugin: Plugin) -> Editor {
    let mut e = Editor::new();
    e.add_module(Box::new(plugin), true);
    e.run_id("file.new", json!({})).unwrap();
    e.run_id("draw.way", json!({ "nodes": [[0.0, 0.0], [0.0, 0.001], [0.0, 0.003]], "tags": { "highway": "residential" } })).unwrap();
    let way = e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
    assert_eq!(way["count"], 1);
    e
}

fn trees_in(e: &Editor) -> usize {
    mapache_core::query::Query::parse("natural=tree").unwrap().run(&e.layer().unwrap().ds).len()
}

#[test]
fn its_edits_are_previewed_and_are_one_step() {
    let mut e = editor(plugin("step", &trees()));
    let (counts, steps) = (e.layer().unwrap().ds.live_counts(), e.layer().unwrap().history.len_done());
    let (command, _) = e.preview_tool("hand-made.trees", &json!({})).unwrap();
    assert_eq!(command.name, "Trees (Hand made)");
    assert_eq!(e.layer().unwrap().ds.live_counts(), counts, "a preview changes nothing");
    let r = e.run_id("tool.hand-made.trees", json!({})).unwrap();
    assert_eq!(r["changed"], true);
    assert_eq!(trees_in(&e), 2);
    assert_eq!(e.selection().len(), 2, "what it said to select");
    assert_eq!(e.layer().unwrap().history.len_done(), steps + 1, "one step");
    e.run_id("edit.undo", json!({})).unwrap();
    assert_eq!(e.layer().unwrap().ds.live_counts(), counts, "undone");
    e.run_id("edit.redo", json!({})).unwrap();
    assert_eq!(trees_in(&e), 2);
}

#[test]
fn the_journal_replays_it() {
    let mut e = editor(plugin("journal", &trees()));
    e.run_id("tool.hand-made.trees", json!({ "gap": 7 })).unwrap();
    let journal: Vec<ActionCall> = e.journal().to_vec();
    assert!(journal.iter().any(|c| c.action == "tool.hand-made.trees"), "{journal:?}");
    let mut again = Editor::new();
    again.add_module(Box::new(plugin("replay", &trees())), true);
    for c in &journal {
        again.run(c).unwrap();
    }
    assert_eq!(again.layer().unwrap().ds.live_counts(), e.layer().unwrap().ds.live_counts());
    assert_eq!(trees_in(&again), 2);
}

#[test]
fn it_runs_only_on_what_its_manifest_says() {
    let mut e = editor(plugin("applies", &trees()));
    e.run_id("selection.query", json!({ "query": "highway=none" })).unwrap();
    assert_eq!(e.run_id("tool.hand-made.trees", json!({})).unwrap_err(), "Select one road");
    e.set_language("es");
    assert_eq!(e.run_id("tool.hand-made.trees", json!({})).unwrap_err(), "Selecciona una vía");
    e.set_module_enabled("plugin.hand-made", false).unwrap();
    assert!(e.run_id("tool.hand-made.trees", json!({})).is_err(), "off with its module");
}

#[test]
fn parameters_that_dont_fit_are_refused() {
    let mut e = editor(plugin("params", &trees()));
    for bad in [json!({ "gap": 11 }), json!({ "gap": "a" }), json!({ "many": 10 }), json!({ "side": "up" }), json!({ "side": 1 })] {
        assert!(e.run_id("tool.hand-made.trees", bad.clone()).is_err(), "{bad}");
    }
    e.run_id("tool.hand-made.trees", json!({ "gap": 2.5, "many": 3, "side": "right" })).unwrap();
}

fn tool(name: &str, source: &str) -> (Plugin, Editor) {
    let p = javascript(name, &format!("function run(tool, selection, params) {{ const [way] = host.get(selection);\n{source} }}\nfunction check() {{ return []; }}")).unwrap();
    (p.clone(), editor(p))
}

fn told(name: &str, source: &str) -> Value {
    let (p, mut e) = tool(name, &format!("console.log(JSON.stringify((() => {{ {source} }})())); return {{ edits: [], select: [] }};"));
    e.run_id("tool.hand-made.trees", json!({})).unwrap();
    serde_json::from_str(&p.log().last().unwrap().text).unwrap()
}

#[test]
fn a_tool_changes_all_there_is_in_one_step() {
    let source = r#"
const [a, b, c] = way.nodes;
const bench = host.find("amenity=bench", way.places[0], 1000, 1)[0];
return {
  edits: [
    { tag: "add-node", val: ["new:p", { lat: 0.001, lon: 0 }, []] },
    { tag: "add-node", val: ["new:q", { lat: 0.001, lon: 0.001 }, []] },
    { tag: "add-way", val: ["new:block", [a, b, "new:q", "new:p", a], [{ key: "building", value: "yes" }]] },
    { tag: "add-relation", val: ["new:site", [{ id: "new:block", role: "house" }, { id: way.id, role: "" }], [{ key: "type", value: "site" }]] },
    { tag: "move-node", val: [a, { lat: 0, lon: -0.0001 }] },
    { tag: "set-nodes", val: [way.id, [a, b]] },
    { tag: "delete", val: bench },
  ],
  select: ["new:site"],
  message: "Made a block",
};"#;
    let (p, mut e) = tool("js-all", source);
    e.run_id("draw.node", json!({ "lat": 0.0002, "lon": 0.0005, "tags": { "amenity": "bench" } })).unwrap();
    e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
    let state = |e: &Editor| {
        let ds = &e.layer().unwrap().ds;
        ds.prims().filter(|&p| ds.is_live(p)).map(|p| (ds.osm_id(p).to_string(), ds.tag_vec(p), p.node().map(|n| ds.coord(n)), p.way().map(|w| ds.way(w).nodes.clone()))).collect::<Vec<_>>()
    };
    let before = state(&e);
    e.preview_tool("hand-made.trees", &json!({})).unwrap();
    assert_eq!(state(&e), before);
    let steps = e.layer().unwrap().history.len_done();
    e.take_events();
    let done = e.run_id("tool.hand-made.trees", json!({})).unwrap();
    assert_eq!((done["message"].as_str(), done["outside_selection"].as_u64()), (Some("Made a block"), Some(1)));
    assert!(e.take_events().iter().any(|v| matches!(v, mapache_editor::Event::Message(m) if m.starts_with("⚠ ") && m.ends_with(" · Made a block"))));
    let ds = &e.layer().unwrap().ds;
    assert_eq!(ds.live_counts(), (4, 2, 1), "{:?}", p.log());
    let site = e.selection()[0];
    let members: Vec<Prim> = ds.relation(site.relation().unwrap()).members.iter().map(|m| m.prim).collect();
    assert_eq!(ds.way(members[0].way().unwrap()).nodes.len(), 5);
    assert_eq!(ds.way(members[1].way().unwrap()).nodes.len(), 2);
    assert_eq!(e.layer().unwrap().history.len_done(), steps + 1);
    e.run_id("edit.undo", json!({})).unwrap();
    assert_eq!(state(&e), before);
}

#[test]
fn edits_have_short_forms() {
    let got = told(
        "js-short",
        r#"
const at = { lat: 1, lon: 2 }, tags = [{ key: "a", value: "b" }, { key: "c", value: "d" }], members = [{ id: "w1", role: "" }];
const refused = (f) => { try { f(); return null; } catch (e) { return e.message; } };
return {
  names: Object.keys(edit),
  short: [edit.setTag("w1", "a", "b"), edit.setTag("w1", "a", null), edit.addNode("new:1", at, { a: "b", c: "d" }), edit.addNode("new:1", at), edit.addWay("new:2", ["n1", "n2"], tags),
    edit.addRelation("new:3", members, { a: "b", c: "d" }), edit.moveNode("n1", at), edit.setNodes("w1", ["n1", "n2"]), edit.setMembers("r1", members), edit.delete("w1")],
  long: [{ tag: "set-tag", val: ["w1", "a", "b"] }, { tag: "set-tag", val: ["w1", "a", null] }, { tag: "add-node", val: ["new:1", at, tags] }, { tag: "add-node", val: ["new:1", at, []] }, { tag: "add-way", val: ["new:2", ["n1", "n2"], tags] },
    { tag: "add-relation", val: ["new:3", members, tags] }, { tag: "move-node", val: ["n1", at] }, { tag: "set-nodes", val: ["w1", ["n1", "n2"]] }, { tag: "set-members", val: ["r1", members] }, { tag: "delete", val: "w1" }],
  refused: [() => edit.setTag("w1", "a"), () => edit.addNode("new:1", at, "a=b"), () => edit.addWay("new:1", ["n1"], { lanes: 2 }), () => edit.moveNode("n1")].map(refused),
};"#,
    );
    let names: Vec<String> = crate::dts::EDITS.iter().map(|(name, _)| crate::dts::camel(name)).collect();
    assert_eq!(got["names"], json!(names));
    assert_eq!(got["short"], got["long"]);
    for (i, why) in ["edit.setTag(argument 3) is missing", "must be tags, as { highway: \"service\" }", "edit.addWay(argument 3)[0].value must be a text, not 2", "edit.moveNode(argument 2) is missing"].into_iter().enumerate() {
        assert!(got["refused"][i].as_str().is_some_and(|s| s.contains(why)), "{i}: {}", got["refused"]);
    }
}

#[test]
fn a_tool_says_what_it_did() {
    let (_, mut e) = tool("js-says", r#"return { edits: [], select: [], message: "All had one\nalready" };"#);
    let steps = e.layer().unwrap().history.len_done();
    let done = e.run_id("tool.hand-made.trees", json!({})).unwrap();
    assert_eq!((&done["changed"], &done["message"]), (&json!(false), &json!("All had one already")));
    assert_eq!(e.layer().unwrap().history.len_done(), steps);
}

#[test]
fn geometry_is_mapaches_own() {
    use mapache_core::geodesy;
    const CM: f64 = 0.02;
    let got = told(
        "js-geometry",
        r#"
const g = geometry, line = way.places, [a, b, c] = line;
const p = { lat: 0.0005, lon: 0.002 };
const ring = [{ lat: -0.001, lon: 0.0005 }, { lat: 0.001, lon: 0.0005 }, { lat: 0.001, lon: 0.0025 }, { lat: -0.001, lon: 0.0025 }];
const closed = [...ring, ring[0]];
const foot = g.nearest(line, p);
return {
  length: g.length(line), sum: g.distance(a, b) + g.distance(b, c),
  area: [g.area(ring), g.area(closed)], inside: [g.inside(ring, p), g.inside(closed, a)],
  bearing: [g.bearing(a, c), g.bearing(c, a), g.bearing(a, { lat: 1, lon: 0 })],
  towards: g.distance(a, g.towards(a, 45, 70)), back: g.bearing(a, g.towards(a, 45, 70)),
  foot, expected: [g.distance(p, { lat: 0, lon: 0.002 }), g.distance(a, { lat: 0, lon: 0.002 })],
  crossings: g.crossings(line, closed), corner: g.crossings(closed, [{ lat: 0, lon: 0 }, ring[0]]), at: g.crossings(line, [{ lat: 0.001, lon: 0.001 }, { lat: -0.001, lon: 0.001 }]),
  right: g.offset(line, 10).map((q) => [q.lat < 0, g.nearest(line, q).metres]), left: g.offset(line, -10)[0].lat > 0,
  ring: [g.offset(closed, 5).length, g.area(g.offset(closed, 5)) < g.area(closed)],
  along: [g.along(line, -5), g.along(line, 1e9), g.along(line, 50)], fifty: g.distance(a, g.along(line, 50)),
  odd: [String(g.length([a, { lat: 99, lon: 0 }])), g.towards(a, NaN, 5), g.nearest([a], b), g.offset([], 5), g.crossings([], line), g.length([a]), g.area([a, b])].map((v) => v ?? null),
};"#,
    );
    let near = |v: &Value, expected: f64, within: f64| {
        let v = v.as_f64().unwrap_or_else(|| panic!("{v}"));
        assert!((v - expected).abs() <= within, "{v}, not {expected}");
    };
    let at = |lat, lon| LatLon::from_degrees(lat, lon);
    let whole = geodesy::distance(at(0.0, 0.0), at(0.0, 0.003));
    near(&got["length"], whole, CM);
    near(&got["sum"], whole, CM);
    let area = geodesy::ring_area(&[at(-0.001, 0.0005), at(0.001, 0.0005), at(0.001, 0.0025), at(-0.001, 0.0025)]);
    near(&got["area"][0], area, 0.01);
    near(&got["area"][1], area, 0.01);
    assert_eq!(got["inside"], json!([true, false]));
    for (i, direction) in [90.0, 270.0, 0.0].into_iter().enumerate() {
        near(&got["bearing"][i], direction, 1e-6);
    }
    near(&got["towards"], 70.0, CM);
    near(&got["back"], 45.0, 0.01);
    let foot = &got["foot"];
    near(&foot["metres"], got["expected"][0].as_f64().unwrap(), CM);
    near(&foot["along"], got["expected"][1].as_f64().unwrap(), CM);
    near(&foot["at"]["lon"], 0.002, 1e-8);
    assert_eq!(foot["piece"], 1);
    let crossings = got["crossings"].as_array().unwrap();
    assert_eq!(crossings.iter().map(|c| (c["pieceA"].as_u64(), c["pieceB"].as_u64())).collect::<Vec<_>>(), [(Some(0), Some(0)), (Some(1), Some(2))]);
    near(&crossings[0]["at"]["lon"], 0.0005, 1e-8);
    near(&crossings[1]["at"]["lon"], 0.0025, 1e-8);
    assert_eq!((got["corner"].as_array().unwrap().len(), got["at"].as_array().unwrap().len()), (1, 1), "{got}");
    for p in got["right"].as_array().unwrap() {
        assert_eq!(p[0], true);
        near(&p[1], 10.0, CM);
    }
    assert_eq!((&got["left"], &got["ring"]), (&json!(true), &json!([5, true])), "a clockwise ring's right is inside");
    near(&got["along"][0]["lon"], 0.0, 0.0);
    near(&got["along"][1]["lon"], 0.003, 1e-9);
    near(&got["fifty"], 50.0, CM);
    assert_eq!(got["odd"], json!(["NaN", null, null, [], [], 0, 0]));
}

#[test]
fn what_is_near_is_found_nearest_first() {
    let source = r#"
if (params.many === 9) {
  const said = (f) => { try { return f(); } catch (e) { return e.payload ?? e.message; } };
  const here = way.places[0];
  console.log(JSON.stringify([said(() => host.find("natural=tree", here, 1001, 1)), said(() => host.find("natural=tree |", here, 10, 1)), said(() => host.find("natural=tree", here, 10, 10001)), said(() => host.find("natural=tree", here, 10, -1))]));
  return { edits: [], select: [] };
}
if (params.many === 8) {
  const [a, b] = way.places;
  const find = (search, at, metres, most) => host.find(search, at, metres, most);
  const trees = find("natural=tree", a, 1000, 10);
  console.log(JSON.stringify({
    order: trees.map((id) => host.get([id])[0].tags[0].value), one: find("natural=tree", a, 1000, 1).length === 1 && find("natural=tree", a, 1000, 1)[0] === trees[0],
    none: find("natural=tree", a, 1000, 0), near: find("natural=tree", a, 40, 10).length, road: find("highway", { lat: 0.0001, lon: 0.002 }, 20, 10)[0] === way.id,
    route: find("type=route", b, 10, 10).length, parents: [host.parents(way.nodes[0])[0] === way.id, host.parents(way.id).length, host.parents("n999").length, host.parents("?").length],
  }));
  return { edits: [], select: [] };
}
const tree = (id, lon, name) => ({ tag: "add-node", val: [id, { lat: 0.0001, lon }, [{ key: "name", value: name }, { key: "natural", value: "tree" }]] });
return { edits: [tree("new:1", 0.002, "far"), tree("new:2", 0.0001, "near"), tree("new:3", 0.001, "middle"), { tag: "add-relation", val: ["new:4", [{ id: way.id, role: "" }], [{ key: "type", value: "route" }]] }], select: [] };"#;
    let (p, mut e) = tool("js-find", source);
    for many in [1, 8, 9] {
        e.run_id("tool.hand-made.trees", json!({ "many": many })).unwrap();
    }
    let said: Vec<Value> = p.log().iter().filter_map(|l| serde_json::from_str(&l.text).ok()).collect();
    assert_eq!(said[0], json!({ "order": ["near", "middle", "far"], "one": true, "none": [], "near": 1, "road": true, "route": 1, "parents": [true, 1, 0, 0] }));
    for (i, why) in ["from 0 to 1000", "", "over 10000", "must be a whole number"].into_iter().enumerate() {
        assert!(said[1][i].as_str().is_some_and(|s| s.contains(why)), "{i}: {}", said[1]);
    }
}

#[test]
fn an_issue_says_where_and_a_field_nobody_reads_is_said() {
    let source = r#"function check(name, objects) {
  return objects.flatMap((o) => [0.0003, 0.0004, 99].map((lat) => ({ severity: "info", detail: "", ids: [o.id], at: { lat, lon: 0 }, colour: "red", fix: { label: "Delete", edits: [{ tag: "delete", val: o.id, why: "" }] } })));
}"#;
    let p = javascript("js-at", &format!("{NOTHING}{source}")).unwrap();
    let mut e = bench(p.clone());
    let found = its_issues(&mut e);
    assert_eq!(found.iter().map(|i| i["at"].clone()).collect::<Vec<_>>(), [json!([0.0003, 0.0]), json!([0.0004, 0.0])]);
    assert_ne!(found[0]["id"], found[1]["id"], "two places, two issues");
    let log: Vec<String> = p.log().iter().map(|l| l.text.clone()).collect();
    let count = |what: &str| log.iter().filter(|l| l.contains(what)).count();
    assert_eq!((count("check()[].colour isn't read"), count("check()[].fix.edits[].why isn't read"), count("isn't on Earth")), (1, 1, 1), "{log:?}");
    e.run_id("issue.fix", json!({ "id": found[1]["id"] })).unwrap();
    assert!(its_issues(&mut e).is_empty(), "its fix deletes it");
}

#[test]
fn edits_that_cant_be_made_are_refused() {
    let (mut ds, road) = road();
    let way = ds.osm_id(road).to_string();
    let node = |id: &str, lat: f64| Edit::AddNode((id.into(), Place { lat, lon: 0.0 }, vec![]));
    let tag = |id: &str, k: &str, v: Option<&str>| Edit::SetTag((id.into(), k.into(), v.map(Into::into)));
    let before = (ds.live_counts(), ds.tag_vec(road));
    let bad: [(Vec<Edit>, Vec<&str>, &str); 17] = [
        (vec![tag("w999", "a", Some("b"))], vec![], "no object w999"),
        (vec![tag("new:1", "a", Some("b"))], vec![], "no object new:1"),
        (vec![tag("rubbish", "a", Some("b"))], vec![], "no object rubbish"),
        (vec![node("new:1", 0.0), node("new:1", 1.0)], vec![], "two new objects"),
        (vec![node("n5", 0.0)], vec![], "must start with"),
        (vec![Edit::AddWay((way.clone(), vec![], vec![]))], vec![], "must start with"),
        (vec![Edit::MoveNode(("new:1".into(), Place { lat: 0.0, lon: 0.0 }))], vec![], "new:1 is new"),
        (vec![Edit::SetNodes(("new:1".into(), vec![]))], vec![], "new:1 is new"),
        (vec![Edit::Delete(way.clone()), tag(&way, "a", Some("b"))], vec![], "changed and deleted"),
        (vec![Edit::SetNodes((way.clone(), vec!["n1".into()]))], vec![], "too few nodes"),
        (vec![node("new:1", f64::NAN)], vec![], "nowhere"),
        (vec![node("new:1", 91.0)], vec![], "nowhere"),
        (vec![tag(&way, "a", Some("b")), tag(&way, "a", None)], vec![], "two values for a"),
        (vec![node("new:1", 0.0)], vec!["new:2"], "no object new:2"),
        (vec![tag(&way, "note", Some(&"ñ".repeat(256)))], vec![], "256 characters, over OSM's 255"),
        (vec![tag(&way, &"k".repeat(256), Some("b"))], vec![], "over OSM's 255"),
        (vec![tag(&way, "note", Some("a\nb"))], vec![], "isn't shown"),
    ];
    for (edits, select, why) in bad {
        let e = adapter::output(&mut ds, "x".into(), Outcome { edits, select: select.into_iter().map(Into::into).collect(), message: None }).err().expect(why);
        assert!(e.contains(why), "{e}");
        assert_eq!((ds.live_counts(), ds.tag_vec(road)), before);
    }
    assert!(adapter::output(&mut ds, "x".into(), Outcome { edits: vec![tag(&way, " ", Some("b"))], select: vec![], message: None }).is_err());
    let good = vec![tag(&way, "surface", Some("asphalt")), tag(&way, "name", None), tag(&way, "surface", Some("asphalt"))];
    let out = adapter::output(&mut ds, "x".into(), Outcome { edits: good, select: vec![], message: None }).unwrap();
    ds.apply_all(out.command.edits);
    let mut tags = ds.tag_vec(road);
    tags.sort();
    assert_eq!(tags, [("highway".to_string(), "residential".to_string()), ("surface".into(), "asphalt".into())]);
}

#[test]
fn a_loop_is_stopped_and_then_the_plugin_is_off() {
    let mut e = editor(plugin("loop", &module("(loop (br 0)) (unreachable)", &[], "")));
    let before = e.layer().unwrap().ds.live_counts();
    for _ in 0..3 {
        let t = Instant::now();
        let err = e.run_id("tool.hand-made.trees", json!({})).unwrap_err();
        assert!(err.contains("took longer than 1 s"), "{err}");
        assert!(t.elapsed().as_secs_f64() < 5.0, "{:?}", t.elapsed());
        assert_eq!(e.layer().unwrap().ds.live_counts(), before);
    }
    let t = Instant::now();
    assert!(e.run_id("tool.hand-made.trees", json!({})).unwrap_err().contains("several times in a row"));
    assert!(t.elapsed().as_millis() < 500, "not run again");
    e.run_id("draw.node", json!({ "lat": 0.0, "lon": 0.0 })).unwrap();
}

#[test]
fn a_crash_leaves_the_data_and_is_in_the_log() {
    let body = "(loop (br_if 0 (i32.ne (memory.grow (i32.const 16)) (i32.const -1)))) (unreachable)";
    let code = Code::load("hog", "code.wasm", &module(body, &[], ""), TOOLS).unwrap();
    let (mut ds, road) = road();
    let before = (ds.live_counts(), ds.generation());
    let way = ds.osm_id(road).to_string();
    let e = code.run(&mut ds, "en", "trees", &[way], "{}").unwrap_err();
    assert!(e.contains("hog failed"), "{e}");
    assert_eq!((ds.live_counts(), ds.generation()), before);
    let log = code.log();
    assert!(matches!(log.as_slice(), [l] if l.level == Level::Error && l.text.contains("failed")), "{log:?}");
    assert!(!code.is_off(Kind::Tool, "trees"));
}

#[test]
fn what_plugins_dont_have_is_refused_when_loaded() {
    let wasi = r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#;
    for (what, code) in [("wasi", module("(unreachable)", &[], wasi)), ("not wasm", b"MZ not WebAssembly".to_vec()), ("empty", Vec::new()), ("no interface", wat::parse_str("(module)").unwrap()), ("another component", wat::parse_str("(component)").unwrap())] {
        assert!(Code::load("x", "code.wasm", &code, TOOLS).is_err(), "{what}");
    }
}

#[test]
fn manifests_that_dont_work_say_why() {
    Manifest::parse(&manifest().to_string()).unwrap();
    let with = |path: &str, v: Value| {
        let mut m = manifest();
        *m.pointer_mut(path).unwrap() = v;
        Manifest::parse(&m.to_string()).err().unwrap_or_else(|| panic!("{path} taken"))
    };
    for (path, v, why) in [
        ("/format", json!("mapache-plugin/2"), "format"),
        ("/api", json!("9.0"), "version 9.0 of the plugin interface"),
        ("/id", json!("../x"), "must start with"),
        ("/id", json!("Tree"), "must start with"),
        ("/name", json!({ "es": "Solo" }), "no English"),
        ("/tools", json!([]), "no tools"),
        ("/tools/0/id", json!("a.b"), "must start with"),
        ("/tools/0/applies/types", json!([]), "never apply"),
        ("/tools/0/applies/max", json!(0), "\"max\""),
        ("/tools/0/applies/query", json!("highway |"), "query"),
        ("/tools/0/params/1/default", json!(50), "default"),
        ("/tools/0/params/2/default", json!("up"), "default"),
        ("/tools/0/params/1/name", json!("many"), "twice"),
    ] {
        let e = with(path, v);
        assert!(e.contains(why), "{path}: {e}");
    }
    let mut m = manifest();
    m["permissions"] = json!(["files"]);
    assert!(Manifest::parse(&m.to_string()).unwrap_err().contains("permissions"), "an unknown field isn't passed over");
    for (field, value) in [("unti", json!("m")), ("options", json!([]))] {
        let mut m = manifest();
        m["tools"][0]["params"][1][field] = value;
        let e = Manifest::parse(&m.to_string()).unwrap_err();
        assert!(e.contains("the parameter \"gap\"") && e.contains(field), "{e}");
    }
}

#[test]
fn its_code_stays_in_its_folder() {
    let f = Folder::new("inside");
    std::fs::create_dir(f.0.join("plugin")).unwrap();
    std::fs::write(f.0.join("out.wasm"), trees()).unwrap();
    let mut m = manifest();
    for bad in ["../out.wasm", "/etc/hosts", ""] {
        m["file"] = json!(bad);
        assert!(Manifest::parse(&m.to_string()).unwrap_err().contains("isn't a file of its folder"), "{bad}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.0.join("out.wasm"), f.0.join("plugin/code.wasm")).unwrap();
        m["file"] = json!("code.wasm");
        assert!(Manifest::parse(&m.to_string()).unwrap().code(&f.0.join("plugin")).unwrap_err().contains("link out"));
    }
}

fn javascript(name: &str, source: &str) -> Result<Plugin, String> {
    let f = Folder::new(name);
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    m["checks"] = json!([{ "id": "bench", "title": { "en": "Odd bench", "es": "Banco raro" }, "objects": "amenity=bench", "around": { "query": "highway", "metres": 100 } }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(f.0.join("plugin.js"), source).unwrap();
    Plugin::load(&f.0, "en")
}

const NOTHING: &str = "function run() { return { edits: [], select: [] }; }\n";

fn bench(plugin: Plugin) -> Editor {
    let mut e = editor(plugin);
    e.check_wait = std::time::Duration::from_secs(20);
    e.run_id("draw.node", json!({ "lat": 0.0002, "lon": 0.0005, "tags": { "amenity": "bench", "colour": "red" } })).unwrap();
    e
}

fn its_issues(e: &mut Editor) -> Vec<Value> {
    e.run_id("data.validate", json!({})).unwrap().as_array().unwrap().iter().filter(|i| i["plugin"] == "hand-made").cloned().collect()
}

#[test]
fn a_tool_in_javascript() {
    let source = r#"
function run(tool, selection, params) {
  if (params.many === 9) throw new Error("Not so many");
  if (params.many === 8) throw "No";
  const [way] = host.get(selection);
  const at = geometry.along(way.places, params.gap);
  const tags = [{ key: "natural", value: "tree" }, { key: "note", value: `${tool} ${params.side} ${host.language()}` }];
  return { edits: [{ tag: "add-node", val: ["new:1", at, tags] }, { tag: "set-tag", val: [way.id, "name", null] }], select: ["new:1"] };
}
function check() { return []; }"#;
    let p = javascript("js-tool", source).unwrap();
    let mut e = editor(p.clone());
    e.run_id("tool.hand-made.trees", json!({})).unwrap();
    assert_eq!(trees_in(&e), 1);
    let ds = &e.layer().unwrap().ds;
    let tree = e.selection()[0];
    assert_eq!(ds.tag(tree, "note"), Some("trees left en"));
    let way = |e: &mut Editor| e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
    way(&mut e);
    for (many, said) in [(9, "Not so many"), (8, "No")] {
        assert_eq!(e.run_id("tool.hand-made.trees", json!({ "many": many })).unwrap_err(), said);
    }
    assert!(!p.failed() && p.log().is_empty(), "{:?}", p.log());
}

#[test]
fn a_mistake_in_javascript_says_its_line() {
    let why = javascript("js-syntax", "function run() {\n  let = ;\n}").err().unwrap();
    assert!(why.starts_with("plugin.js: SyntaxError") && why.contains("line 2"), "{why}");
    let why = javascript("js-throws", "\n\nnope();").err().unwrap();
    assert!(why.contains("ReferenceError") && why.contains("line 3"), "{why}");
    let why = javascript("js-none", NOTHING).err().unwrap();
    assert!(why.contains("no function check"), "{why}");
    let p = javascript("js-type", "function run(tool, selection) {\n  return deep(selection);\n}\nfunction deep(s) {\n  return s.missing.name;\n}\nfunction check() { return []; }").unwrap();
    let mut e = editor(p.clone());
    assert!(e.run_id("tool.hand-made.trees", json!({})).unwrap_err().contains("TypeError"));
    let log = p.log().iter().map(|l| l.text.clone()).collect::<String>();
    assert!(log.contains("line 5, in deep") && log.contains("line 2, in run") && !log.contains("line 6"), "{log}");
}

#[test]
fn javascript_prints_and_throws_anything() {
    let source = "const me = {};\nme.me = me;\nfunction run(t, s, params) {\n  if (params.many === 9) throw me;\n  console.log(me, 1n, [1n], null);\n  return { edits: [], select: [] };\n}\nfunction check() { return []; }";
    let p = javascript("js-prints", source).unwrap();
    let mut e = editor(p.clone());
    let _ = e.run_id("tool.hand-made.trees", json!({}));
    assert_eq!(p.log().iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["an object 1 a list null"]);
    assert_eq!(e.run_id("tool.hand-made.trees", json!({ "many": 9 })).unwrap_err(), "an object");
}

#[test]
fn javascript_reaches_nothing_else() {
    let source = format!("{NOTHING}function check() {{ return []; }}\nfor (const name of ['fetch', 'require', 'process', 'XMLHttpRequest', 'WebSocket', 'std', 'os', 'Deno']) if (name in globalThis) throw name;");
    javascript("js-globals", &source).unwrap();
    assert!(javascript("js-import", "import fs from 'fs';").is_err());
}

#[test]
fn a_check_gets_what_it_asks_for() {
    let source = format!(
        r#"{NOTHING}
function check(name, objects) {{
  const o = objects[0];
  const said = [name, objects.length, host.values("highway", ["high*"], o.places[0], 100).join(), host.values("amenity", ["amenity"], o.places[0], 100).join(), host.loaded(o.places[0], 50)];
  try {{ host.values("highway", ["name"], o.places[0], 500); }} catch (e) {{ said.push(String(e && e.payload || e)); }}
  try {{ host.values("highway |", ["name"], o.places[0], 50); }} catch (e) {{ said.push("bad search"); }}
  return [{{ severity: "info", detail: said.join(" / "), ids: [o.id], key: "colour", fix: {{ label: "Paint", edits: [{{ tag: "set-tag", val: [o.id, "colour", "blue"] }}] }} }}];
}}"#
    );
    let mut e = bench(javascript("js-check", &source).unwrap());
    let found = its_issues(&mut e);
    let [i] = &found[..] else { panic!("{found:?}") };
    assert_eq!((i["code"].as_str(), i["message"].as_str(), i["severity"].as_str()), (Some("hand-made/bench"), Some("Odd bench"), Some("info")));
    let detail = i["detail"].as_str().unwrap();
    assert!(detail.starts_with("bench / 1 / residential / bench / false / ") && detail.contains("100 m around") && detail.ends_with("bad search"), "{detail}");
    e.run_id("issue.fix", json!({ "id": i["id"] })).unwrap();
    assert_eq!(e.run_id("selection.query", json!({ "query": "colour=blue" })).unwrap()["count"], 1);
    e.set_language("es");
    assert_eq!(its_issues(&mut e)[0]["message"], "Banco raro");
    assert!(e.run_id("validator.set_severity", json!({ "id": "hand-made/bench", "severity": "error" })).unwrap_err().contains("warning at most"));
    e.run_id("tool.delete", json!({})).unwrap();
    assert!(its_issues(&mut e).is_empty());
}

#[test]
fn checks_that_ask_for_the_same_share_it() {
    let source = r#"function check(name, objects) {
  if (name === "stuck") while (true);
  const near = host.values("highway", ["highway"], objects[0].places[0], 40);
  return objects.map((o) => ({ severity: "info", detail: `${name} ${objects.length} ${near.length}`, ids: [o.id] }));
}"#;
    let f = Folder::new("js-share");
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    let check = |id: &str, objects: &str, around: Value| json!({ "id": id, "title": id, "objects": objects, "around": around });
    let roads = json!({ "query": "highway", "metres": 100 });
    m["checks"] = json!([check("stuck", "amenity", roads.clone()), check("a", "amenity=bench", roads.clone()), check("b", "amenity", json!({ "query": "highway", "metres": 50 })), check("c", "amenity=bin", roads), check("d", "amenity", Value::Null)]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(f.0.join("plugin.js"), format!("{NOTHING}{source}")).unwrap();
    let mut e = bench(Plugin::load(&f.0, "en").unwrap());
    e.run_id("draw.node", json!({ "lat": 0.0002, "lon": 0.0006, "tags": { "amenity": "bin" } })).unwrap();
    let found: Vec<String> = its_issues(&mut e).iter().filter(|i| i["unchecked"].is_null()).map(|i| i["detail"].as_str().unwrap().to_string()).collect();
    assert_eq!(found, ["a 1 1", "b 2 1", "b 2 1", "c 1 1"], "{found:?}");
}

#[test]
fn a_moved_node_has_its_ways_checked() {
    let source = format!(r#"{NOTHING}function check(name, objects) {{ return objects.map((o) => ({{ severity: "info", detail: String(o.edited), ids: [o.id] }})); }}"#);
    let f = Folder::new("js-moved");
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    m["checks"] = json!([{ "id": "roads", "title": "Roads", "objects": "highway" }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(f.0.join("plugin.js"), source).unwrap();
    let node = |id: u32, lon: f64| format!(r#"<node id="{id}" version="1" lat="0" lon="{lon}"/>"#);
    let way = |id: u32, a: u32, b: u32| format!(r#"<way id="{id}" version="1"><nd ref="{a}"/><nd ref="{b}"/><tag k="highway" v="path"/></way>"#);
    let osm = format!(r#"<osm version="0.6">{}{}{}{}{}{}{}</osm>"#, node(1, 0.0), node(2, 0.001), node(3, 0.002), node(4, 0.003), way(1, 1, 2), way(2, 2, 3), way(3, 3, 4));
    let file = f.0.join("roads.osm");
    std::fs::write(&file, osm).unwrap();
    let mut e = Editor::new();
    e.add_module(Box::new(Plugin::load(&f.0, "en").unwrap()), true);
    e.check_wait = std::time::Duration::from_secs(20);
    e.run_id("file.open", json!({ "path": file })).unwrap();
    assert!(its_issues(&mut e).is_empty());
    e.run_id("edit.set_coords", json!({ "coords": { "n2": [0.0005, 0.001] } })).unwrap();
    let mut found: Vec<String> = its_issues(&mut e).iter().map(|i| format!("{} {}", i["ids"][0].as_str().unwrap(), i["detail"].as_str().unwrap())).collect();
    found.sort();
    assert_eq!(found, ["w1 false", "w2 false"], "each once, and not the one further on");
    e.run_id("edit.set_tags", json!({ "ids": ["w1"], "tags": { "surface": "dirt" } })).unwrap();
    assert_eq!(its_issues(&mut e).len(), 2);
}

#[test]
fn a_fix_changes_only_what_its_issue_shows() {
    let source = format!(
        r#"{NOTHING}
function check(name, [o]) {{
  const fix = (id) => ({{ label: "Fix", edits: [{{ tag: "set-tag", val: [id, "a", "b"] }}] }});
  const issue = {{ severity: "warning", detail: "", ids: [o.id] }};
  return [{{ ...issue, fix: fix("w-1") }}, {{ ...issue, ids: [] }}, {{ ...issue, ids: ["bench"] }}, {{ ...issue, detail: "good", fix: fix(o.id) }}];
}}"#
    );
    let p = javascript("js-fix", &source).unwrap();
    let mut e = bench(p.clone());
    let found = its_issues(&mut e);
    assert!(found.len() == 1 && found[0]["detail"] == "good", "{found:?}");
    assert_eq!(p.log().len(), 3, "the others are in its log: {:?}", p.log());
}

#[test]
fn a_fix_that_cant_be_made_isnt_offered() {
    let source = format!(
        r#"{NOTHING}
function check(name, [o]) {{
  const issue = (...edits) => ({{ severity: "warning", detail: "", ids: [o.id], fix: {{ label: "Fix", edits }} }});
  const tag = (value) => ({{ tag: "set-tag", val: [o.id, "a", value] }});
  const added = {{ tag: "add-node", val: ["new:1", {{ lat: 1, lon: 0 }}, []] }}, onNew = {{ tag: "set-tag", val: ["new:1", "a", "b"] }};
  return [issue({{ tag: "add-node", val: ["new:1", {{ lat: 91, lon: 0 }}, []] }}), issue(tag("b"), tag("c")), issue(tag("x".repeat(256))), issue(onNew), issue(onNew, added), issue(tag("b")), issue(added, onNew)];
}}"#
    );
    let p = javascript("js-bad-fix", &source).unwrap();
    assert_eq!(its_issues(&mut bench(p.clone())).len(), 2);
    let log = p.log().iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert!(log.len() == 5 && log[3..].iter().all(|l| l.contains("there is no object new:1")), "{log:?}");
    assert!( log[0].contains("its fix can't be made: new:1 is nowhere") && log[1].contains("two values for a") && log[2].contains("over OSM's 255"), "{log:?}");
}

#[test]
fn a_check_that_fails_is_turned_off() {
    let p = javascript("js-loop", &format!("{NOTHING}let n = 0;\nfunction check() {{ if (n++ === 0) while (true); return missing; }}")).unwrap();
    let mut e = bench(p.clone());
    let said = |e: &mut Editor| e.take_events().into_iter().filter(|v| matches!(v, mapache_editor::Event::Message(m) if m.contains("The plugin Hand made"))).count();
    let not_checked = |e: &mut Editor| its_issues(e).iter().filter(|i| i["unchecked"] == true && i["message"] == "Odd bench").count();
    for news in [1, 0, 0] {
        assert!(p.stopped().is_empty());
        assert_eq!(not_checked(&mut e), 1);
        assert_eq!(said(&mut e), news);
    }
    assert_eq!((p.stopped(), p.failed()), (vec!["Odd bench".to_string()], false), "{:?}", p.log());
    let began = Instant::now();
    for news in [1, 0] {
        assert_eq!((not_checked(&mut e), said(&mut e)), (1, news), "off isn't a pass");
    }
    assert!(began.elapsed().as_secs() < 1);
    e.run_id("file.new", json!({})).unwrap();
    assert_eq!(not_checked(&mut e), 0);
}

#[test]
fn only_what_fails_is_turned_off() {
    let f = Folder::new("js-alone");
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    m["checks"] = json!([{ "id": "bad", "title": "Bad", "objects": "amenity=bench" }, { "id": "good", "title": "Good", "objects": "amenity=bench" }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    let source = r#"function check(name, [o]) { return name === "bad" ? missing : [{ severity: "warning", detail: "seen", ids: [o.id] }]; }"#;
    std::fs::write(f.0.join("plugin.js"), format!("{NOTHING}{source}")).unwrap();
    let p = Plugin::load(&f.0, "en").unwrap();
    let mut e = bench(p.clone());
    for i in 0..5 {
        let found = its_issues(&mut e);
        assert!(found.len() == 2 && found[0]["message"] == "Good" && found[1]["message"] == "Bad" && found[1]["unchecked"] == true, "time {i}: {found:?}");
        e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
        e.run_id("tool.hand-made.trees", json!({})).unwrap();
    }
    assert_eq!((p.stopped(), p.failed()), (vec!["Bad".to_string()], false));
    assert_eq!(p.log().len(), 6, "not called again: {:?}", p.log());
}

#[test]
fn the_engine_is_made_from_what_is_here() {
    use sha2::{Digest, Sha256};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = std::fs::read_to_string(root.join("crates/plugins/engine/made-from.txt")).unwrap();
    assert_eq!(list.lines().count(), 4);
    for line in list.lines() {
        let (hash, file) = line.split_once("  ").unwrap();
        let mut bytes = std::fs::read(root.join(file)).unwrap();
        if !file.ends_with(".wasm") {
            bytes = String::from_utf8(bytes).unwrap().replace("\r\n", "\n").into_bytes();
        }
        let now: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(now, hash, "{file} changed since the engine was made: scripts/make-engine.sh");
    }
}

fn asker(name: &str, act: &str) -> Plugin {
    let f = Folder::new(name);
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    m["checks"] = json!([{ "id": "bench", "title": { "en": "Bench" }, "objects": "amenity=bench" }]);
    m["actions"] = json!([{ "id": "look", "name": { "en": "Look" }, "description": { "en": "Looks" } }]);
    m["network"] = json!([{ "host": "example.org", "reason": { "en": "to look" } }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    let source = format!("let seen = 'nothing';\nconst URL = 'https://example.org/a';\nfunction run(t, selection) {{ seen = host.get(selection)[0].id; return {{ edits: [], select: [net.fetch(URL)] }}; }}\nfunction check(n, objects) {{ seen = objects[0].id; net.fetch(URL); return []; }}\nfunction act(name, area) {{ {act} }}");
    std::fs::write(f.0.join("plugin.js"), source).unwrap();
    let p = Plugin::load(&f.0, "en").unwrap();
    p.answer_with([("https://example.org/a".to_string(), "hello".to_string())].into());
    p
}

const LOOK: &str = "plugin.hand-made.look";

fn look(e: &mut Editor) -> Result<Value, String> {
    e.run_id(LOOK, json!({ "bbox": [1.0, 2.0, 3.0, 4.0] }))
}

#[test]
fn an_action_asks_its_site_and_lists_what_it_finds() {
    let p = asker(
        "act",
        r#"const row = { title: `${name} ${net.fetch(URL)}`, detail: JSON.stringify(area), severity: "warning", ids: ["w1"] };
        return [row, { ...row, title: " " }, { ...row, ids: ["bench"] }, { ...row, ids: [] }, { ...row, at: { lat: 100, lon: 0 } }, { ...row, link: "https://evil.com/" }, { ...row, link: "javascript:alert(1)" }, { ...row, ids: [], at: { lat: 1, lon: 2 }, link: "https://example.org/b" }];"#,
    );
    let mut e = editor(p.clone());
    let got = look(&mut e).unwrap();
    assert_eq!(got["plugin"], "hand-made");
    let rows = got["findings"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!((rows[0]["title"].as_str(), rows[0]["detail"].as_str()), (Some("look hello"), Some(r#"{"south":1,"west":2,"north":3,"east":4}"#)));
    assert_eq!((&rows[1]["at"], &rows[1]["link"]), (&json!([1.0, 2.0]), &json!("https://example.org/b")));
    assert_eq!(p.log().len(), 6, "why the others aren't there: {:?}", p.log());
    assert!(e.run_id(LOOK, json!({})).unwrap_err().contains("bbox"));
    let call = mapache_editor::ActionCall::new(LOOK, json!({ "bbox": [1.0, 2.0, 3.0, 4.0] }));
    assert!(e.run_with(&call, &mapache_editor::Grants::NONE).unwrap_err().contains("network"));
    let batch = mapache_editor::ActionCall::new("edit.batch", json!({ "calls": [{ "action": LOOK, "params": call.params }] }));
    assert!(e.run_with(&batch, &mapache_editor::Grants::NONE).unwrap_err().contains("network"));
    e.remove_module("plugin.hand-made");
    assert!(look(&mut e).unwrap_err().contains("unknown action"));
}

#[test]
fn what_reads_the_data_never_reaches_the_network() {
    let p = asker("apart", r#"return [{ title: [seen, host.get(["w-1", "n-1"]).length, host.values("highway", ["highway"], { lat: 0, lon: 0 }, 1000).length, host.find("highway", { lat: 0, lon: 0 }, 1000, 9).length, host.parents("n-1").length].join(), detail: "", severity: "info", ids: ["w1"] }];"#);
    let mut e = editor(p.clone());
    e.check_wait = std::time::Duration::from_secs(20);
    let why = e.run_id("tool.hand-made.trees", json!({})).unwrap_err();
    assert!(why.contains("only a plugin's actions reach the network"), "{why}");
    e.run_id("draw.node", json!({ "lat": 0.0002, "lon": 0.0005, "tags": { "amenity": "bench" } })).unwrap();
    e.run_id("data.validate", json!({})).unwrap();
    assert!(p.log().iter().any(|l| l.text.contains("in check")) && p.log().iter().all(|l| !l.text.contains("hello")), "{:?}", p.log());
    assert_eq!(look(&mut e).unwrap()["findings"][0]["title"], "nothing,0,0,0,0");
}

fn reviewer(name: &str, act: &str, review: &str) -> Plugin {
    let f = Folder::new(name);
    let mut m = manifest();
    (m["file"], m["tools"]) = (json!("plugin.js"), json!([]));
    m["actions"] = json!([{ "id": "look", "name": { "en": "Look" }, "description": { "en": "Looks" }, "review": { "around": { "query": "highway", "metres": 100 } } }]);
    m["network"] = json!([{ "host": "example.org", "reason": { "en": "to look" } }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(f.0.join("plugin.js"), format!("let seen = 'nothing';\nfunction act(name, area) {{ {act} }}\nfunction review(name, area, findings, params) {{ {review} }}")).unwrap();
    let p = Plugin::load(&f.0, "en").unwrap();
    p.answer_with([("https://example.org/a".to_string(), "Main".to_string())].into());
    p
}

const THREE: &str = r#"const said = net.fetch("https://example.org/a");
return [0, 0.001, 0.002].map((lon, i) => ({ title: `${seen} ${i}`, detail: "", severity: "info", ids: [], at: { lat: 0.0001, lon }, link: "https://example.org/a", data: `${said} ${i}` }));"#;

#[test]
fn a_review_says_what_still_stands_and_how_to_fix_it() {
    let review = r#"seen = "the data";
let refused = "";
try { net.fetch("https://example.org/a"); } catch (e) { refused = e.payload; }
const [road] = host.get(host.find("highway", findings[0].at, 100, 1));
const named = road.tags.some((t) => t.key === "name");
return findings.flatMap((f, i) => {
  if (i === 1) return [];
  if (i === 2) return [{ finding: 2, title: "A bench", fix: { label: "Add it", edits: [edit.addNode("new:a", f.at), edit.addNode("new:b", { lat: 0, lon: 0 }), edit.addWay("new:w", ["new:a", "new:b"], { name: f.data })] } }];
  return named ? [] : [{ finding: 0, severity: "warning", detail: [name, area.south, JSON.stringify(params), refused, host.find("amenity", f.at, 100, 9).length].join("|"), ids: [road.id], fix: { label: "Name it", edits: [edit.setTag(road.id, "name", f.data)] } }];
}).reverse();"#;
    let p = reviewer("review", THREE, review);
    let mut e = editor(p.clone());
    e.run_id("draw.node", json!({ "lat": 0.0, "lon": 0.0005, "tags": { "amenity": "bench" } })).unwrap();
    let got = look(&mut e).unwrap_or_else(|why| panic!("{why} {:?}", p.log()));
    let rows = got["findings"].as_array().unwrap();
    assert_eq!((rows.len(), &got["left_out"], &got["plugin"], got.get("area")), (2, &json!(1), &json!("hand-made"), None));
    let road = &rows[0];
    assert_eq!(road["detail"], "look|1|{}|only a plugin's actions reach the network, not its tools and checks|0");
    assert_eq!((&road["title"], &road["severity"], &road["at"], &road["link"], road.get("data")), (&json!("nothing 0"), &json!("warning"), &json!([0.0001, 0.0]), &json!("https://example.org/a"), None));
    assert_eq!((&road["fix"]["label"], &road["fix"]["action"], &road["fix"]["params"]["name"]), (&json!("Name it"), &json!("edit.apply"), &json!("Name it (Hand made)")));
    assert_eq!((&rows[1]["title"], &rows[1]["fix"]["params"]["select"]), (&json!("A bench"), &json!(["new:w"])), "not its nodes");
    let steps = e.layer().unwrap().history.len_done();
    for row in rows {
        e.run_id("edit.apply", row["fix"]["params"].clone()).unwrap();
    }
    assert_eq!((e.layer().unwrap().history.len_done(), e.selection().len()), (steps + 2, 1));
    let again = look(&mut e).unwrap();
    assert_eq!((again["findings"].as_array().unwrap().len(), &again["findings"][0]["title"], &again["left_out"]), (1, &json!("A bench"), &json!(2)));
    let call = ActionCall::new(LOOK, json!({ "bbox": [1.0, 2.0, 3.0, 4.0] }));
    let found = e.detached_with(&call).unwrap()().unwrap();
    assert_eq!((&found["findings"][0]["title"], &found["findings"][0]["data"]), (&json!("nothing 0"), &json!("Main 0")));
    assert_eq!(e.review_with(&call, &found).unwrap()().unwrap(), again, "as the app does it, on threads");
    assert!(editor(asker("no-review", "return [];")).review_job(LOOK, &json!({ "findings": [] })).is_none());
}

#[test]
fn a_review_changes_only_what_its_row_shows() {
    let review = r#"const fix = (id) => ({ label: "x", edits: [edit.setTag(id, "a", "b")] });
return [{ finding: 0, ids: ["w-1"], fix: fix("n-1") }, { finding: 1, ids: ["road"] }, { finding: 2 }, { finding: 2, detail: "again" }, { finding: 7 }, { finding: 2, link: "https://example.org/?w-1" }];"#;
    let p = reviewer("review-odd", THREE, review);
    let mut e = editor(p.clone());
    let got = look(&mut e).unwrap();
    assert_eq!((got["findings"].as_array().unwrap().len(), &got["findings"][0]["title"], &got["findings"][0]["link"], &got["left_out"]), (1, &json!("nothing 2"), &json!("https://example.org/a"), &json!(2)), "{got}");
    let log: String = p.log().iter().map(|l| l.text.clone() + "\n").collect();
    for why in ["its fix changes n-1", "\"road\" isn't an object's id", "two of the same finding", "a finding it wasn't given", "review()[].link isn't read"] {
        assert!(log.contains(why), "{why}: {log}");
    }
}

#[test]
fn a_review_that_fails_turns_its_action_off() {
    let p = reviewer("review-fails", THREE, "return missing;");
    let mut e = editor(p.clone());
    for _ in 0..3 {
        assert!(p.stopped().is_empty());
        assert!(look(&mut e).unwrap_err().contains("The plugin Hand made failed (ReferenceError"));
    }
    assert_eq!((p.stopped(), p.failed()), (vec!["Look".to_string()], true));
    assert!(e.detached(LOOK, &json!({ "bbox": [1.0, 2.0, 3.0, 4.0] })).unwrap()().unwrap_err().contains("several times in a row"));
    let mut e = editor(reviewer("review-loops", THREE, "while (true);"));
    let began = Instant::now();
    assert!(look(&mut e).unwrap_err().contains("took longer than"));
    assert!(began.elapsed().as_secs() < 9);
    let source = "function act() { return []; }";
    let f = Folder::new("review-none");
    let mut m = manifest();
    (m["file"], m["tools"]) = (json!("plugin.js"), json!([]));
    m["actions"] = json!([{ "id": "look", "name": "Look", "description": "Looks", "review": {} }]);
    m["network"] = json!([{ "host": "example.org", "reason": "to look" }]);
    std::fs::write(f.0.join("plugin.js"), source).unwrap();
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    assert!(Plugin::load(&f.0, "en").err().unwrap().contains("no function review"));
    for (review, why) in [(json!({ "query": "highway" }), "query"), (json!({ "around": { "query": "highway |", "metres": 10 } }), "\"review\": \"query\""), (json!({ "around": { "query": "highway", "metres": 2000 } }), "from 1 to 1000")] {
        m["actions"][0]["review"] = review;
        let e = Manifest::parse(&m.to_string()).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn an_action_that_loops_is_stopped_and_one_refused_says_why() {
    let mut e = editor(asker("act-loop", "while (true);"));
    let began = Instant::now();
    assert!(look(&mut e).unwrap_err().contains("took longer than"));
    assert!(began.elapsed().as_secs() < 5);
    let mut e = editor(asker("act-other", "net.fetch('https://evil.com/');"));
    assert!(look(&mut e).unwrap_err().contains("isn't one of the sites in plugin.json"));
}

#[test]
fn sites_and_actions_go_together() {
    let site = json!([{ "host": "example.org", "reason": { "en": "to look" } }]);
    let action = json!([{ "id": "look", "name": { "en": "Look" }, "description": { "en": "Looks" } }]);
    let read = |network: &Value, actions: &Value| {
        let mut m = manifest();
        (m["network"], m["actions"]) = (network.clone(), actions.clone());
        crate::Manifest::parse(&m.to_string()).map(|_| ())
    };
    assert!(read(&site, &action).is_ok() && read(&json!([]), &json!([])).is_ok());
    assert!(read(&site, &json!([])).is_err() && read(&json!([]), &action).is_err());
    for bad in [json!([{ "host": "127.0.0.1", "reason": { "en": "x" } }]), json!([{ "host": "*.org", "reason": { "en": "x" } }]), json!([{ "host": "example.org" }]), json!([{ "host": "example.org", "reason": { "es": "x" } }])] {
        assert!(read(&bad, &action).is_err(), "{bad}");
    }
}

fn read_folder(name: &str, manifest: &str) -> Result<Plugin, String> {
    let f = Folder::new(name);
    std::fs::write(f.0.join("plugin.json"), manifest).unwrap();
    std::fs::write(f.0.join("code.wasm"), trees()).unwrap();
    Plugin::load(&f.0, "en")
}

#[test]
fn a_manifest_out_of_measure_is_refused() {
    let with = |change: &dyn Fn(&mut Value)| {
        let mut m = manifest();
        change(&mut m);
        Manifest::parse(&m.to_string()).err()
    };
    let nested = "in:".repeat(200_000) + "type=route";
    assert!(with(&|m| m["tools"][0]["applies"]["query"] = json!(nested)).unwrap().contains("over 2000"));
    assert!(with(&|m| m["checks"] = json!([{ "id": "a", "title": "A", "objects": "in:".repeat(20) + "building" }])).unwrap().contains("inside another"));
    assert!(with(&|m| m["tools"][0]["applies"]["query"] = json!(r"name~/(\w{10}){10}/")).unwrap().contains("too large"));
    assert!(with(&|m| m["name"] = json!((0..100).map(|i| (format!("l{i}"), "x")).chain([("en".to_string(), "x")]).collect::<std::collections::BTreeMap<_, _>>())).unwrap().contains("languages"));
    assert!(with(&|m| m["tools"] = (0..51).map(|i| { let mut t = manifest()["tools"][0].clone(); t["id"] = json!(format!("t{i}")); t }).collect()).unwrap().contains("over 50"));
    assert!(with(&|m| m["description"] = json!("x".repeat(1001))).unwrap().contains("over 1000"));
    for odd in ["a\u{1b}[2Jb", "a\nb", "a\u{202e}b"] {
        assert!(with(&|m| m["author"] = json!(odd)).unwrap().contains("isn't shown") && with(&|m| m["tools"][0]["name"] = json!(odd)).is_some());
    }
    assert_eq!(with(&|m| m["name"] = json!({ "en": "Trees 🌳", "ar": "أشجار", "es": "Árboles" })), None);
    let long = manifest().to_string() + &" ".repeat(300 << 10);
    assert!(read_folder("manifest-long", &long).err().unwrap().contains("too large"));
}

#[test]
#[cfg(unix)]
fn a_file_without_an_end_isnt_read() {
    use std::os::unix::fs::symlink;
    let began = Instant::now();
    for (i, (file, to)) in [("plugin.json", "/dev/zero"), ("code.wasm", "/dev/zero")].into_iter().enumerate() {
        let f = Folder::new(&format!("endless-{i}"));
        std::fs::write(f.0.join("plugin.json"), manifest().to_string()).unwrap();
        let _ = std::fs::remove_file(f.0.join(file));
        symlink(to, f.0.join(file)).unwrap();
        assert!(Plugin::load(&f.0, "en").err().unwrap().contains("link out"), "{file}");
    }
    let f = Folder::new("a-folder");
    std::fs::create_dir(f.0.join("plugin.json")).unwrap();
    assert!(Plugin::load(&f.0, "en").err().unwrap().contains("isn't a file"));
    assert!(began.elapsed().as_secs() < 2);
}

#[test]
fn what_it_asks_of_mapache_has_an_end_too() {
    let source = r#"
const near = { lat: 0, lon: 0 };
function run(tool, [way], params) {
  if (params.many === 1) host.get(Array(100000).fill(way));
  if (params.many === 2) for (;;) host.values("natural~/a[a-z ]{200}!/ | highway", ["*"], near, 1000);
  if (params.many === 3) host.values("highway", Array(20000).fill("a*b*c"), near, 1000);
  if (params.many === 4) host.values("in:".repeat(200000) + "highway", ["name"], near, 1000);
  if (params.many === 5) for (;;) geometry.along(Array(5000).fill(near), 1e9);
  return { edits: [], select: [] };
}
function check() { return []; }"#;
    let nodes: Vec<Value> = (0..2000).map(|i| json!([0.0, f64::from(i) * 1e-6])).collect();
    for (many, why) in [(1, "64 MB"), (2, "took longer than 1 s"), (3, "over 100"), (4, "over 2000"), (5, "took longer than 1 s")] {
        let mut e = editor(javascript(&format!("js-ask-{many}"), source).unwrap());
        e.run_id("draw.way", json!({ "nodes": nodes, "tags": { "highway": "track" } })).unwrap();
        e.run_id("selection.query", json!({ "query": "highway=track" })).unwrap();
        let began = Instant::now();
        let err = e.run_id("tool.hand-made.trees", json!({ "many": many })).unwrap_err();
        assert!(err.contains(why), "{many}: {err}");
        assert!(began.elapsed().as_secs_f64() < 4.0, "{many}: {:?}", began.elapsed());
    }
}

#[test]
fn an_answer_of_another_shape_says_where() {
    let said = |name: &str, body: &str| {
        let p = javascript(name, &format!("function check() {{ return []; }}\nfunction run(tool, selection) {{ {body} }}")).unwrap();
        let err = editor(p.clone()).run_id("tool.hand-made.trees", json!({})).unwrap_err();
        assert!(!err.contains("wasm"), "{err}");
        err
    };
    assert_eq!(said("shape-1", "return { edits: [] };"), "run().select is missing: it must be a list");
    assert!(said("shape-2", r#"return { edits: [{ tag: "set-tag", val: [selection[0], "lanes", 2] }], select: [] };"#).starts_with("run().edits[0].val[2] must be a text"));
    assert!(said("shape-3", r#"return { edits: [{ tag: "setTag", val: [] }], select: [] };"#).contains(r#"or "set-members" or "delete", not "setTag""#));
    assert!(said("shape-4", "return host.get(selection[0]);").starts_with("host.get(argument 1) must be a list"));
    assert!(said("shape-5", "return Date.now();").contains("no clock"));
    assert_eq!(said("shape-6", r#"throw "a\u001b[2J\u202eb\nc";"#), "a [2J b c");
}

#[test]
fn a_slow_search_of_a_manifest_is_given_up() {
    let f = Folder::new("slow-search");
    let mut m = manifest();
    m["file"] = json!("plugin.js");
    m["checks"] = json!([{ "id": "slow", "title": "Slow", "objects": "note~/[a-h][a-p]{20}[i-p][a-p]{100}!|[a-h][a-p]{21}[i-p][a-p]{100}!|[a-h][a-p]{22}[i-p][a-p]{100}!/" }]);
    std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
    std::fs::write(f.0.join("plugin.js"), format!("{NOTHING}function check() {{ return []; }}")).unwrap();
    let p = Plugin::load(&f.0, "en").unwrap();
    let mut e = editor(p.clone());
    let mut seed = 1_u32;
    let mut letters = || (0..40_000).map(|_| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); char::from(b'a' + (seed >> 16) as u8 % 16) }).collect::<String>();
    let calls: Vec<Value> = (0..30).map(|i| json!({ "action": "draw.node", "params": { "lat": 0.1, "lon": f64::from(i) * 0.001, "tags": { "note": letters() } } })).collect();
    e.run_id("edit.batch", json!({ "calls": calls })).unwrap();
    let began = Instant::now();
    e.check_wait = std::time::Duration::ZERO;
    e.run_id("data.validate", json!({})).unwrap();
    let took = began.elapsed();
    assert!(e.wait_for_checks(std::time::Duration::from_secs(5)));
    let said: Vec<String> = e.take_events().into_iter().filter_map(|v| if let mapache_editor::Event::Message(m) = v { Some(m) } else { None }).collect();
    assert!(said.iter().any(|m| m.contains("A search of the plugin Hand made took too long")), "{took:?} {said:?} {:?}", p.log());
}

#[test]
fn edits_out_of_the_selection_are_said() {
    let source = r#"function check() { return []; }
function run(tool, [way]) { return { edits: [way, "w-7", "w-10"].map((id) => ({ tag: "set-tag", val: [id, "lit", "yes"] })), select: [] }; }"#;
    let mut e = editor(javascript("js-outside", source).unwrap());
    for lat in [0.1, 0.2] {
        e.run_id("draw.way", json!({ "nodes": [[lat, 0.0], [lat, 0.001]], "tags": { "highway": "track" } })).unwrap();
    }
    e.run_id("selection.query", json!({ "query": "highway=residential" })).unwrap();
    e.take_events();
    let r = e.run_id("tool.hand-made.trees", json!({})).unwrap();
    assert_eq!(r["outside_selection"], 2, "{r}");
    assert!(e.take_events().iter().any(|v| matches!(v, mapache_editor::Event::Message(m) if m.contains("2 objects that weren't selected"))));
}

#[test]
fn an_unknown_icon_is_a_puzzle_piece() {
    let f = Folder::new("icons");
    let mut m = manifest();
    let load = |m: &Value| {
        std::fs::write(f.0.join("plugin.json"), m.to_string()).unwrap();
        std::fs::write(f.0.join("code.wasm"), trees()).unwrap();
        Plugin::load(&f.0, "en").unwrap()
    };
    let icon = |p: Plugin| editor(p).tool("hand-made.trees").unwrap().info().icon;
    m["tools"][0]["icon"] = json!("tree-pine");
    let p = load(&m);
    assert!(p.log().is_empty() && icon(p) == "tree-pine");
    m["tools"][0]["icon"] = json!("tree-pin");
    let p = load(&m);
    assert!(p.log()[0].text.contains("no icon \"tree-pin\""), "{:?}", p.log());
    assert_eq!(icon(p), "puzzle");
}

#[test]
fn a_mistake_says_whose_it_is() {
    let source = r#"function check() { return []; }
function run(tool, sel, params) { if (params.many) throw "Zoom in"; return missing; }"#;
    let mut e = editor(javascript("js-whose", source).unwrap());
    let mut why = |many: Value| e.run_id("tool.hand-made.trees", json!({ "many": many })).unwrap_err();
    assert_eq!(why(json!(1)), "Zoom in");
    assert_eq!(why(Value::Null), "The plugin Hand made failed (ReferenceError: missing is not defined)");
    e.set_language("es");
    assert!(e.run_id("tool.hand-made.trees", json!({})).unwrap_err().contains("The plugin Hecho a mano failed"));
}

#[test]
fn a_tool_can_only_select() {
    let source = r#"function check() { return []; }
function run(tool, [way], params) { return { edits: params.many ? [{ tag: "set-tag", val: [way, "highway", "residential"] }] : [], select: params.many === 2 ? [] : ["n-1", "n-2"] }; }"#;
    let mut e = editor(javascript("js-select", source).unwrap());
    let steps = |e: &Editor| e.layer().unwrap().history.len_done();
    let before = steps(&e);
    for params in [json!({}), json!({ "many": 1 })] {
        e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
        e.take_events();
        let r = e.run_id("tool.hand-made.trees", params).unwrap();
        assert_eq!((r["changed"].as_bool(), steps(&e)), (Some(false), before));
        let mut selected: Vec<String> = e.selection().iter().filter_map(|&p| e.osm_id(p)).map(|i| i.to_string()).collect();
        selected.sort();
        assert_eq!(selected, ["n-1", "n-2"]);
        assert!(e.take_events().iter().any(|v| matches!(v, mapache_editor::Event::SelectionChanged)));
    }
    e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
    e.run_id("tool.hand-made.trees", json!({ "many": 2 })).unwrap();
    assert_eq!(e.selection().len(), 1);
    assert_eq!(e.journal().last().unwrap().action, "tool.hand-made.trees", "a session replays it");
}

#[test]
fn agents_know_what_is_a_plugins() {
    let mut e = editor(plugin("whose", &trees()));
    let spec = e.actions().into_iter().find(|a| a.id == "tool.hand-made.trees").unwrap();
    assert_eq!((spec.plugin.as_deref(), spec.category.as_str()), (Some("hand-made"), "Plugins"));
    assert!(e.actions().iter().filter(|a| a.plugin.is_some()).count() == 1, "none of Mapache's own");
    e.run_id("selection.clear", json!({})).unwrap();
    let call = ActionCall::new("tool.hand-made.trees", json!({}));
    assert_eq!(e.run_with(&call, &mapache_editor::Grants::NONE).unwrap_err(), "from the plugin hand-made, not from Mapache: Select one road");
    assert_eq!(e.run(&call).unwrap_err(), "Select one road");
}

#[test]
fn agents_know_an_actions_error_is_a_plugins() {
    let mut e = editor(asker("whose-action", "throw 'Zoom in';"));
    let call = ActionCall::new(LOOK, json!({ "bbox": [1.0, 2.0, 3.0, 4.0] }));
    let said = "from the plugin hand-made, not from Mapache: Zoom in";
    assert_eq!(e.run_with(&call, &mapache_editor::Grants { network: true, files: false }).unwrap_err(), said);
    assert_eq!(e.detached_with(&call).unwrap()().unwrap_err(), said);
    assert_eq!(e.detached(LOOK, &call.params).unwrap()().unwrap_err(), "Zoom in");
}

#[test]
fn a_slow_tool_isnt_shown_again() {
    let source = "function check() { return []; }\nfunction run(tool, sel, params) { if (params.many !== 1) while (true); return { edits: [], select: [] }; }";
    let p = javascript("js-slow", source).unwrap();
    let mut e = editor(p.clone());
    let show = |e: &mut Editor| {
        let began = Instant::now();
        let why = e.preview_tool("hand-made.trees", &json!({})).unwrap_err();
        (why.contains("No preview"), began.elapsed().as_secs_f64())
    };
    let (said, took) = show(&mut e);
    assert!(said && took < 0.9, "{took}");
    for _ in 0..5 {
        let (said, took) = show(&mut e);
        assert!(said && took < 0.05, "{took}");
    }
    assert!(!p.failed() && p.log().is_empty(), "{:?}", p.log());
    e.run_id("tool.hand-made.trees", json!({ "many": 1 })).unwrap();
    e.preview_tool("hand-made.trees", &json!({ "many": 1 })).unwrap();
}

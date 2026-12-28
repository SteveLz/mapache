use std::path::{Path, PathBuf};
use std::time::Instant;

use mapache_core::testkit::Builder;
use mapache_core::{DataSet, Prim};
use mapache_editor::{ActionCall, Editor};
use serde_json::{json, Value};

use crate::runtime::{Brings, Code, Edit, Outcome, Place};
use crate::{adapter, Level, Manifest, Plugin};

const TOOLS: Brings = Brings { tools: true, checks: false, actions: false };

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
        "format": "mapache-plugin/1", "api": "0.1", "id": "hand-made",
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
    let mut m: Vec<u8> = vec![0; 20 + 4];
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

#[test]
fn edits_that_cant_be_made_are_refused() {
    let (mut ds, road) = road();
    let way = ds.osm_id(road).to_string();
    let node = |id: &str, lat: f64| Edit::AddNode((id.into(), Place { lat, lon: 0.0 }, vec![]));
    let tag = |id: &str, k: &str, v: Option<&str>| Edit::SetTag((id.into(), k.into(), v.map(Into::into)));
    let before = (ds.live_counts(), ds.tag_vec(road));
    let bad: [(Vec<Edit>, Vec<&str>, &str); 12] = [
        (vec![tag("w999", "a", Some("b"))], vec![], "no object w999"),
        (vec![tag("new:1", "a", Some("b"))], vec![], "no object new:1"),
        (vec![tag("rubbish", "a", Some("b"))], vec![], "no object rubbish"),
        (vec![node("new:1", 0.0), node("new:1", 1.0)], vec![], "two new objects"),
        (vec![node("n5", 0.0)], vec![], "must start with"),
        (vec![node("new:1", f64::NAN)], vec![], "nowhere"),
        (vec![node("new:1", 91.0)], vec![], "nowhere"),
        (vec![tag(&way, "a", Some("b")), tag(&way, "a", None)], vec![], "two values for a"),
        (vec![node("new:1", 0.0)], vec!["new:2"], "no object new:2"),
        (vec![tag(&way, "note", Some(&"ñ".repeat(256)))], vec![], "256 characters, over OSM's 255"),
        (vec![tag(&way, &"k".repeat(256), Some("b"))], vec![], "over OSM's 255"),
        (vec![tag(&way, "note", Some("a\nb"))], vec![], "isn't shown"),
    ];
    for (edits, select, why) in bad {
        let e = adapter::output(&mut ds, "x".into(), Outcome { edits, select: select.into_iter().map(Into::into).collect() }).err().expect(why);
        assert!(e.contains(why), "{e}");
        assert_eq!((ds.live_counts(), ds.tag_vec(road)), before);
    }
    assert!(adapter::output(&mut ds, "x".into(), Outcome { edits: vec![tag(&way, " ", Some("b"))], select: vec![] }).is_err());
    let good = vec![tag(&way, "surface", Some("asphalt")), tag(&way, "name", None), tag(&way, "surface", Some("asphalt"))];
    let out = adapter::output(&mut ds, "x".into(), Outcome { edits: good, select: vec![] }).unwrap();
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
    code.stopped().unwrap();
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
  const at = host.along(way.places, params.gap);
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
    for _ in 0..3 {
        assert!(!p.failed());
        assert!(its_issues(&mut e).is_empty());
        assert!(e.take_events().iter().any(|v| matches!(v, mapache_editor::Event::Message(m) if m.contains("The plugin hand-made"))));
    }
    assert!(p.failed(), "{:?}", p.log());
    let began = Instant::now();
    assert!(its_issues(&mut e).is_empty() && began.elapsed().as_secs() < 1);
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
    let p = asker("apart", r#"return [{ title: [seen, host.get(["w-1", "n-1"]).length, host.values("highway", ["highway"], { lat: 0, lon: 0 }, 1000).length].join(), detail: "", severity: "info", ids: ["w1"] }];"#);
    let mut e = editor(p.clone());
    e.check_wait = std::time::Duration::from_secs(20);
    let why = e.run_id("tool.hand-made.trees", json!({})).unwrap_err();
    assert!(why.contains("only a plugin's actions reach the network"), "{why}");
    e.run_id("draw.node", json!({ "lat": 0.0002, "lon": 0.0005, "tags": { "amenity": "bench" } })).unwrap();
    e.run_id("data.validate", json!({})).unwrap();
    assert!(p.log().iter().any(|l| l.text.contains("in check")) && p.log().iter().all(|l| !l.text.contains("hello")), "{:?}", p.log());
    assert_eq!(look(&mut e).unwrap()["findings"][0]["title"], "nothing,0,0");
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
  if (params.many === 5) for (;;) host.along(Array(5000).fill(near), 1e9);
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
    assert!(said("shape-3", r#"return { edits: [{ tag: "setTag", val: [] }], select: [] };"#).contains(r#"must be "set-tag" or "add-node", not "setTag""#));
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
    assert!(said.iter().any(|m| m.contains("A search of the plugin hand-made took too long")), "{took:?} {said:?} {:?}", p.log());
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

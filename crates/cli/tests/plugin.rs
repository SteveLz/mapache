use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let f = std::env::temp_dir().join(format!("mapache-cli-plugin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir_all(&f).unwrap();
        Folder(f)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn plugin(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_mapache-cli")).arg("plugin").args(args).current_dir(dir).env("MAPACHE_CONFIG_DIR", dir.join("config")).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn example(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples").join(name).to_str().unwrap().to_string()
}

#[test]
fn a_new_one_passes_its_tests() {
    let f = Folder::new("new");
    let (ok, said) = plugin(&f.0, &["new", "my-plugin"]);
    assert!(ok, "{said}");
    let (ok, said) = plugin(&f.0, &["check", "my-plugin"]);
    assert!(ok && said.contains("My plugin 0.1.0 (my-plugin)") && said.contains("tool.my-plugin.lamp") && said.contains("my-plugin/spaces"), "{said}");
    let (ok, said) = plugin(&f.0, &["test", "my-plugin"]);
    assert!(ok, "{said}");
}

#[test]
fn a_new_one_takes_no_other_place() {
    let f = Folder::new("refused");
    let kept = f.0.join("mine/notes.txt");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "mine").unwrap();
    let (ok, said) = plugin(&f.0, &["new", "mine"]);
    assert!(!ok && said.contains("something in it already"), "{said}");
    assert_eq!(std::fs::read_dir(f.0.join("mine")).unwrap().count(), 1);
    let (ok, said) = plugin(&f.0, &["new", "My Plugin"]);
    assert!(!ok && said.contains("lower-case") && !f.0.join("My Plugin").exists(), "{said}");
}

#[test]
fn a_test_says_what_came_out_otherwise() {
    let f = Folder::new("changed");
    plugin(&f.0, &["new", "mine"]);
    let code = f.0.join("mine/plugin.js");
    let js = std::fs::read_to_string(&code).unwrap();
    std::fs::write(&code, js.replace("street_lamp", "tree")).unwrap();
    let (ok, said) = plugin(&f.0, &["test", "mine"]);
    assert!(!ok && said.contains("FAILED   lamp") && said.contains("ok       spaces") && said.contains("1 of 2 failed"), "{said}");
    assert!(plugin(&f.0, &["test", "mine", "--accept"]).0);
    assert!(plugin(&f.0, &["test", "mine"]).0, "accepted");
    std::fs::write(&code, js.replace("const issues = [];", "const issues = nope;")).unwrap();
    std::fs::write(f.0.join("mine/tests/spaces.json"), r#"{ "data": "street.osm", "check": "spaces", "expect": { "issues": [] } }"#).unwrap();
    let (ok, said) = plugin(&f.0, &["test", "mine"]);
    assert!(!ok && said.contains("nope is not defined"), "{said}");
    std::fs::write(f.0.join("mine/tests/spaces.json"), r#"{ "data": "street.osm", "chek": "spaces" }"#).unwrap();
    assert!(plugin(&f.0, &["test", "mine"]).1.contains("\"chek\" isn't one of"));
}

#[test]
fn a_test_sees_all_that_changes() {
    let f = Folder::new("shapes");
    plugin(&f.0, &["new", "mine"]);
    let write = |path: &str, text: &str| std::fs::write(f.0.join("mine").join(path), text).unwrap();
    let code = |edits: &str| write("plugin.js", &format!("function run(tool, [id]) {{ const [way] = host.get([id]); return {{ edits: [{edits}], select: [], message: \"Done\" }}; }}\nfunction check() {{ return []; }}"));
    write("tests/street.osm", r#"<osm version="0.6"><node id="1" version="1" lat="40" lon="0"/><node id="2" version="1" lat="40" lon="0.001"/><node id="3" version="1" lat="40" lon="0.002"/><node id="4" version="1" lat="41" lon="0"><tag k="natural" v="tree"/></node>
        <way id="1" version="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><tag k="highway" v="service"/></way><relation id="1" version="1"><member type="way" ref="1" role="a"/><tag k="type" v="site"/></relation></osm>"#);
    std::fs::remove_file(f.0.join("mine/tests/spaces.json")).unwrap();
    write("tests/lamp.json", r#"{ "data": "street.osm", "tool": "lamp", "select": ["w1"], "expect": { "message": "Done", "selected": ["w1"], "changes": [
        { "id": "w-1", "tags": {}, "nodes": ["n1", "n4"] }, { "id": "n1", "lat": 40.0005, "lon": 0 }, { "id": "w1", "nodes": ["n1", "n3"] }, { "id": "r1", "members": [{ "id": "w1", "role": "b" }] }, { "id": "n2", "deleted": true }] } }"#);
    let all = [
        r#"{ tag: "add-way", val: ["new:1", ["n1", "n4"], []] }"#,
        r#"{ tag: "move-node", val: ["n1", { lat: 40.0005, lon: 0 }] }"#,
        r#"{ tag: "set-nodes", val: ["w1", ["n1", "n3"]] }"#,
        r#"{ tag: "set-members", val: ["r1", [{ id: "w1", role: "b" }]] }"#,
    ];
    code(&all.join(","));
    let (ok, said) = plugin(&f.0, &["test", "mine"]);
    assert!(ok, "{said}");
    for left_out in 0..all.len() {
        let others: Vec<&str> = all.iter().enumerate().filter(|(i, _)| *i != left_out).map(|(_, e)| *e).collect();
        code(&others.join(","));
        assert!(!plugin(&f.0, &["test", "mine"]).0, "without {}", all[left_out]);
    }
}

#[test]
fn a_review_is_tried_on_a_file() {
    let f = Folder::new("review");
    plugin(&f.0, &["new", "mine"]);
    let write = |path: &str, text: &str| std::fs::write(f.0.join("mine").join(path), text).unwrap();
    for old in ["lamp", "spaces"] {
        std::fs::remove_file(f.0.join(format!("mine/tests/{old}.json"))).unwrap();
    }
    let manifest = |review: &str| {
        write(
            "plugin.json",
            &format!(r#"{{ "format": "mapache-plugin/1", "api": "0.2", "id": "mine", "name": {{ "en": "Mine" }}, "description": {{ "en": "x" }}, "version": "1", "author": "x", "licence": "CC0-1.0", "file": "plugin.js",
            "network": [{{ "host": "example.org", "reason": {{ "en": "to ask" }} }}], "actions": [{{ "id": "names", "name": {{ "en": "Names" }}, "description": {{ "en": "x" }}{review} }}] }}"#),
        )
    };
    write("plugin.js", r#"function act(name, area) { return net.fetch("https://example.org/names").trim().split("\n").map((l) => l.split(" = ")).map(([id, data]) => ({ title: data, detail: "", severity: "info", ids: [id], data })); }
        function review(name, area, findings) { return findings.flatMap((f, finding) => host.get(f.ids).filter((o) => o.tags.every((t) => t.value !== f.data)).map(() => ({ finding, fix: { label: "Name it", edits: [edit.setTag(f.ids[0], "name", f.data)] } }))); }"#);
    write("tests/names.txt", "w1 = Calle Mayor\nw1 = residential\nw7 = Nowhere\n");
    write("tests/names.json", r#"{ "action": "names", "area": [39, -1, 41, 1], "data": "street.osm", "answers": { "https://example.org/names": "names.txt" },
        "expect": { "left_out": 2, "findings": [{ "title": "Calle Mayor", "detail": "", "severity": "info", "ids": ["w1"], "at": null, "link": null, "fix": { "label": "Name it", "edits": [{ "id": "w1", "tags": { "name": "Calle Mayor" } }] } }] } }"#);
    let test = || plugin(&f.0, &["test", "mine"]);
    manifest(r#", "review": {}"#);
    let (ok, said) = test();
    assert!(ok, "{said}");
    manifest("");
    let (ok, said) = test();
    assert!(!ok && said.contains("never sees \"data\""), "{said}");
    let (ok, said) = plugin(&f.0, &["act", "mine", "names", "39,-1,41,1", "nowhere.osm"]);
    assert!(!ok && said.contains("nowhere.osm"), "{said}");
}

#[test]
fn the_examples_pass_their_tests() {
    let f = Folder::new("examples");
    for name in ["street-names", "osmose", "parking-spaces", "polygons-and-stars"] {
        let (ok, said) = plugin(&f.0, &["test", &example(name)]);
        assert!(ok, "{name}: {said}");
    }
}

#[test]
#[ignore = "builds WebAssembly: make plugins"]
fn in_rust_too() {
    let f = Folder::new("rust");
    let (ok, said) = plugin(&f.0, &["new", "my-plugin", "--rust"]);
    assert!(ok, "{said}");
    let built = Command::new("cargo").args(["build", "--release", "--target", "wasm32-unknown-unknown"]).current_dir(f.0.join("my-plugin")).env_remove("CARGO_TARGET_DIR").status().unwrap();
    assert!(built.success());
    for folder in ["my-plugin".to_string(), example("tree-row")] {
        let (ok, said) = plugin(&f.0, &["test", &folder]);
        assert!(ok, "{folder}: {said}");
    }
}

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default)]
pub struct SessionFile {
    pub version: u32,
    pub view: (f64, f64, f64),
    #[serde(default)]
    pub active: Option<usize>,
    #[serde(default)]
    pub layers: Vec<DataEntry>,
    #[serde(default)]
    pub references: Vec<ReferenceEntry>,
    #[serde(default)]
    pub imagery: Vec<ImageryEntry>,
    #[serde(default)]
    pub photos: Vec<String>,
    #[serde(default)]
    pub notes: bool,
    #[serde(default)]
    pub windows: Windows,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Windows {
    #[serde(default)]
    pub left: Option<bool>,
    #[serde(default)]
    pub right: Option<bool>,
    #[serde(default)]
    pub left_tab: Option<String>,
    #[serde(default)]
    pub view3d: Option<View3dState>,
    #[serde(default)]
    pub changesets: bool,
    #[serde(default)]
    pub review: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct View3dState {
    pub center: (f64, f64),
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: [f32; 3],
    #[serde(default)]
    pub lift: Option<f32>,
    pub mode: String,
    #[serde(default)]
    pub below: bool,
    #[serde(default)]
    pub layers: std::collections::BTreeMap<String, bool>,
    #[serde(default)]
    pub follow: bool,
    #[serde(default)]
    pub guessed: bool,
    #[serde(default)]
    pub walk: bool,
    #[serde(default)]
    pub look: f32,
    #[serde(default)]
    pub imagery: bool,
    #[serde(default)]
    pub terrain: bool,
    #[serde(default)]
    pub terrain_source: String,
    #[serde(default)]
    pub no_select: bool,
}

#[derive(Serialize, Deserialize)]
pub struct DataEntry {
    pub name: String,
    pub path: Option<PathBuf>,
    pub visible: bool,
    pub unsaved: bool,
    #[serde(default)]
    pub before: crate::autosave::Before,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<PinEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PinEntry {
    pub name: String,
    pub objects: Vec<String>,
}

pub fn pins(l: &mapache_editor::Layer) -> Vec<PinEntry> {
    let ds = &l.ds;
    l.selection_history()
        .pins()
        .iter()
        .map(|p| PinEntry { name: p.name.clone(), objects: p.prims.iter().filter(|&&x| ds.is_live(x)).map(|&x| ds.osm_id(x).to_string()).collect() })
        .filter(|p| !p.objects.is_empty())
        .collect()
}

pub fn restore_pins(l: &mut mapache_editor::Layer, pins: &[PinEntry]) {
    let found = pins
        .iter()
        .map(|p| mapache_editor::selection_history::Pin { name: p.name.clone(), prims: p.objects.iter().filter_map(|id| l.ds.find(id.parse().ok()?)).filter(|&x| l.ds.is_live(x)).collect() })
        .filter(|p| !p.prims.is_empty())
        .collect();
    l.set_pins(found);
}

#[derive(Serialize, Deserialize)]
pub struct ReferenceEntry {
    pub name: String,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

impl ReferenceEntry {
    pub fn of(r: &mapache_editor::ReferenceLayer) -> Self {
        ReferenceEntry { name: r.name.clone(), path: r.path.clone(), url: r.url.clone(), visible: r.visible, task_url: r.task.as_ref().map(|t| t.boundary_url()), site: r.task.as_ref().and_then(|t| t.site.clone()) }
    }

    pub fn address(&self) -> Option<&str> {
        self.url.as_deref().or_else(|| self.task_url.as_deref().filter(|_| !self.path.is_file()))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ImageryEntry {
    pub source: crate::imagery::SourceEntry,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub offset: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_lat: Option<f64>,
}

pub fn imagery_values(entries: &[ImageryEntry]) -> Vec<serde_json::Value> {
    entries.iter().filter_map(|e| serde_json::to_value(e).ok()).collect()
}

pub fn imagery_entries(values: &[serde_json::Value]) -> Vec<ImageryEntry> {
    values.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect()
}

pub const VERSION: u32 = 1;

pub fn save_path(session: &std::path::Path, path: &std::path::Path) -> Option<PathBuf> {
    if !mapache_io::is_osm_xml(path) {
        return Some(path.to_path_buf());
    }
    let dir = session.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    let dir = dir.canonicalize().ok()?;
    let path = dir.join(path);
    let folder = path.parent()?.canonicalize().ok()?;
    let name = path.file_name()?;
    folder.starts_with(&dir).then(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_come_back_with_the_session() {
        let xml = r#"<osm version="0.6"><node id="1" lat="40.0" lon="-3.0" version="1"/><node id="2" lat="40.1" lon="-3.0" version="1"/></osm>"#;
        let (ds, _) = mapache_io::osm_xml::read(xml.as_bytes()).unwrap();
        let mut ed = mapache_editor::Editor::new();
        ed.add_layer(mapache_editor::Layer::new("work", ds, None));
        ed.run_id("draw.node", serde_json::json!({"lat": 40.2, "lon": -3.0, "tags": {"natural": "tree"}})).unwrap();
        ed.run_id("selection.pin", serde_json::json!({"ids": ["n1", "n-1"], "name": "Plaza"})).unwrap();
        ed.run_id("selection.pin", serde_json::json!({"ids": ["n2"]})).unwrap();
        let l = ed.layer().unwrap();
        let mut saved = pins(l);
        assert_eq!(saved, [PinEntry { name: "Plaza".into(), objects: vec!["n1".into(), "n-1".into()] }, PinEntry { name: String::new(), objects: vec!["n2".into()] }]);
        saved.push(PinEntry { name: "Gone".into(), objects: vec!["w7".into()] });
        let saved: Vec<PinEntry> = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut out = Vec::new();
        mapache_io::osm_xml::write(&l.ds, &mut out).unwrap();
        let (ds, _) = mapache_io::osm_xml::read(&out[..]).unwrap();
        let mut back = mapache_editor::Layer::new("work", ds, None);
        restore_pins(&mut back, &saved);
        assert_eq!(pins(&back), saved[..2]);
        ed.run_id("selection.set", serde_json::json!({"ids": ["n2", "n-1"]})).unwrap();
        ed.run_id("tool.delete", serde_json::json!({})).unwrap();
        assert_eq!(pins(ed.layer().unwrap()), [PinEntry { name: "Plaza".into(), objects: vec!["n1".into()] }]);
    }

    #[test]
    fn downloaded_references_keep_their_address() {
        let mut e = mapache_editor::Editor::new();
        let data = || mapache_io::vector::read_geojson(r#"{"type":"Point","coordinates":[6,45]}"#).unwrap();
        let task = "https://tm.example.org/api/v2/projects/5/tasks/queries/xml/?tasks=1";
        e.add_reference_from("https://example.org/a%20walk.gpx?v=2", data(), None, None);
        e.add_reference_from(task, data(), Some("Task 1".into()), Some("https://tasks.example.org"));
        e.add_reference("/tmp/mine.gpx".into(), data());
        let saved = serde_json::to_string(&e.references().iter().map(ReferenceEntry::of).collect::<Vec<_>>()).unwrap();
        let back: Vec<ReferenceEntry> = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.iter().map(|r| (r.name.as_str(), r.address())).collect::<Vec<_>>(), [("a walk.gpx", Some("https://example.org/a%20walk.gpx?v=2")), ("Task 1", Some(task)), ("mine.gpx", None)]);
        assert_eq!(back[1].site.as_deref(), Some("https://tasks.example.org"));

        let old = |path: &str| serde_json::from_value::<ReferenceEntry>(serde_json::json!({ "name": "Task 1", "path": path, "visible": true, "task_url": task })).unwrap();
        assert_eq!(old("/nowhere/mapache-1-reference-0.osm").address(), Some(task));
        assert_eq!(old(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).address(), None);
    }

    #[test]
    fn an_imagery_offset_comes_back_with_where_it_was_set() {
        let old = r#"{"source": {"id": "a", "name": "A", "url": "https://example.org/{zoom}/{x}/{y}.png", "kind": "tms", "min_zoom": 0, "max_zoom": 19}, "name": "A", "visible": true, "opacity": 1.0, "offset": [12.5, -3.0]}"#;
        let mut e: ImageryEntry = serde_json::from_str(old).unwrap();
        assert_eq!((e.offset, e.offset_lat), ([12.5, -3.0], None));
        assert!(!serde_json::to_string(&e).unwrap().contains("offset_lat"), "none, not written");
        e.offset_lat = Some(39.47);
        let back: ImageryEntry = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back.offset_lat, Some(39.47));
    }

    #[test]
    fn sessions_only_save_into_their_own_folder() {
        let root = std::env::temp_dir().join(format!("mapache-session-{}", std::process::id()));
        let dir = root.join("work");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let session = dir.join("s.mapache");
        assert_eq!(save_path(&session, &dir.join("a.osm")), Some(dir.join("a.osm")));
        assert_eq!(save_path(&session, &dir.join("sub/b.osm")), Some(dir.join("sub/b.osm")));
        assert_eq!(save_path(&session, std::path::Path::new("a.osm")), Some(dir.join("a.osm")));
        assert_eq!(save_path(&session, &dir.join("../x.osm")), None);
        assert_eq!(save_path(&session, &dir.join("sub/../../x.osm")), None);
        assert_eq!(save_path(&session, std::path::Path::new("/etc/x.osm")), None);
        assert_eq!(save_path(&session, &dir.join("gone/c.osm")), None);
        assert_eq!(save_path(&session, std::path::Path::new("/data/spain.osm.pbf")), Some(PathBuf::from("/data/spain.osm.pbf")));
        let _ = std::fs::remove_dir_all(&root);
    }
}

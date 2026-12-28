//! What {{name}} does. What it is called, the selection its tool takes and
//! the objects its check is given are in `plugin.json`. Build it with
//!
//!     cargo build --release --target wasm32-unknown-unknown
//!
//! What it can ask of Mapache is explained in `mapache/api/plugin.wit`.

use mapache_plugin::{Edit, Fix, Issue, Object, Outcome, Plugin, Severity, Tag, geometry, host, read_params};

/// The tool's parameters, as `plugin.json` lists them.
#[derive(serde::Deserialize)]
struct Params {
    metres: f64,
}

struct MyPlugin;
mapache_plugin::plugin!(MyPlugin);

impl Plugin for MyPlugin {
    /// A tool, run on the selection. It answers with the edits it proposes:
    /// Mapache checks them, previews them and makes them one step to undo.
    fn run(_tool: &str, selection: &[String], params: &str) -> Result<Outcome, String> {
        let params: Params = read_params(params)?;
        let way = host::get(selection).pop().ok_or("The line isn't there any more")?;
        let line = way.line().ok_or("Download the whole line first")?;
        let at = geometry::along(&line, params.metres).ok_or("The line has no length")?;
        let lamp = Edit::AddNode(("new:1".into(), at, vec![Tag::new("highway", "street_lamp")]));
        Ok(Outcome { edits: vec![lamp], select: vec!["new:1".into()], message: None })
    }

    /// A check, given some of the objects at a time. It answers with what
    /// it finds wrong, each with a fix if there is one.
    fn check(_check: &str, objects: &[Object]) -> Result<Vec<Issue>, String> {
        Ok(objects.iter().filter_map(extra_spaces).collect())
    }
}

fn extra_spaces(object: &Object) -> Option<Issue> {
    let value = object.tag("name")?;
    let right = value.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    (value != right).then(|| Issue {
        severity: Severity::Warning,
        detail: value.into(),
        ids: vec![object.id.clone()],
        key: Some("name".into()),
        fix: Some(Fix { label: format!("Change to “{right}”"), edits: vec![Edit::SetTag((object.id.clone(), "name".into(), Some(right)))] }),
        at: None,
    })
}

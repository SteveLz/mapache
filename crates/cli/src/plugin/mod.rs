mod new;
mod test;

use std::path::Path;

use mapache_editor::Editor;
use mapache_plugins::{Manifest, Plugin};
use serde_json::{json, Value};

pub fn command(args: &[String], editor: impl FnOnce() -> Editor, usage: &str) -> Result<(), String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["new", folder] => new::create(Path::new(folder), false),
        ["new", folder, "--rust"] | ["new", "--rust", folder] => new::create(Path::new(folder), true),
        ["test", folder] => test::run(Path::new(folder), false),
        ["test", folder, "--accept"] | ["test", "--accept", folder] => test::run(Path::new(folder), true),
        ["check", folder] => check(Path::new(folder)),
        ["issues", folder, file] => issues(editor(), Path::new(folder), file),
        ["act", folder, action, area, file @ ..] if file.len() < 2 => act(editor(), Path::new(folder), action, area, file.first().copied()),
        ["run", folder, tool, file, ids, rest @ ..] if rest.len() < 2 => {
            let params = rest.first().map_or(Ok(json!({})), |p| serde_json::from_str(p).map_err(|e| format!("the parameters: {e}")))?;
            run(editor(), Path::new(folder), tool, file, ids, params)
        }
        _ => Err(usage.into()),
    }
}

fn check(folder: &Path) -> Result<(), String> {
    let plugin = Plugin::load(folder, "en")?;
    let m = plugin.manifest();
    println!("{} {} ({}), by {}, {}", m.name.get("en").unwrap_or_default(), m.version, m.id, m.author, m.licence);
    for t in &m.tools {
        println!("  tool.{}.{}  {}", m.id, t.id, t.name.get("en").unwrap_or_default());
    }
    for c in &m.checks {
        println!("  {}/{}  {}", m.id, c.id, c.title.get("en").unwrap_or_default());
    }
    for a in &m.actions {
        println!("  {}  {}", mapache_plugins::action_id(&m.id, &a.id), a.name.get("en").unwrap_or_default());
    }
    for s in &m.network {
        println!("  connects to {}, {}", s.host, s.reason.get("en").unwrap_or_default());
    }
    println!("It loads.");
    Ok(())
}

fn add(editor: &mut Editor, plugin: Plugin) {
    editor.remove_module(&format!("plugin.{}", plugin.manifest().id));
    editor.add_module(Box::new(plugin), true);
}

fn check_names(manifest: &Manifest, tool: &str, params: &Value) -> Result<(), String> {
    let Some(t) = manifest.tools.iter().find(|t| t.id == tool) else { return Ok(()) };
    let odd = params.as_object().into_iter().flat_map(|p| p.keys()).find(|k| t.params.iter().all(|p| p.name != **k));
    odd.map_or(Ok(()), |k| Err(format!("the tool {tool} has no parameter \"{k}\" ({})", t.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "))))
}

fn issues(mut editor: Editor, folder: &Path, file: &str) -> Result<(), String> {
    let plugin = Plugin::load(folder, "en")?;
    let id = plugin.manifest().id.clone();
    add(&mut editor, plugin);
    editor.run_id("file.open", json!({ "path": file }))?;
    let mine = issues_in(&mut editor, &id)?;
    println!("{}", serde_json::to_string_pretty(&mine).map_err(|e| e.to_string())?);
    Ok(())
}

fn issues_in(editor: &mut Editor, id: &str) -> Result<Vec<Value>, String> {
    let all = editor.run_id("data.validate", json!({ "scope": "all" }))?;
    if editor.checking() {
        return Err("it hasn't finished in a minute".into());
    }
    if let Some(u) = editor.unchecked().first() {
        return Err(u.why.clone());
    }
    Ok(all.as_array().into_iter().flatten().filter(|i| i["plugin"] == json!(id)).cloned().collect())
}

fn act(mut editor: Editor, folder: &Path, action: &str, area: &str, file: Option<&str>) -> Result<(), String> {
    let plugin = Plugin::load(folder, "en")?;
    let id = mapache_plugins::action_id(&plugin.manifest().id, action);
    let area: Vec<f64> = area.split(',').map(|n| n.trim().parse().map_err(|_| format!("\"{n}\" in the area isn't a number"))).collect::<Result<_, String>>()?;
    add(&mut editor, plugin);
    if let Some(file) = file {
        editor.run_id("file.open", json!({ "path": file }))?;
    }
    let found = editor.run_id(&id, json!({ "bbox": area }))?;
    println!("{}", serde_json::to_string_pretty(&found).map_err(|e| e.to_string())?);
    Ok(())
}

fn run(mut editor: Editor, folder: &Path, tool: &str, file: &str, ids: &str, params: Value) -> Result<(), String> {
    let plugin = Plugin::load(folder, "en")?;
    let action = format!("tool.{}.{tool}", plugin.manifest().id);
    check_names(plugin.manifest(), tool, &params)?;
    add(&mut editor, plugin);
    editor.run_id("file.open", json!({ "path": file }))?;
    editor.run_id("selection.set", json!({ "ids": ids.split(',').map(str::trim).collect::<Vec<_>>() }))?;
    let result = editor.run_id(&action, params)?;
    let out = json!({ "result": result, "changes": editor.run_id("data.changes", json!({}))?, "selected": editor.run_id("data.get", json!({}))? });
    println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
    Ok(())
}

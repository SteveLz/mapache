use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mapache_core::query::Query;
use mapache_core::{excerpt, DataSet, OsmId, Prim};
use mapache_editor::{CheckJob, Detached, FoundIssue, Validated};
use mapache_packs::Fix;
use mapache_tools::proposal::{self, Proposed};
use mapache_tools::{Output, ParamKind, Tool, ToolInfo};
use serde_json::{json, Map, Value};

use crate::manifest::Type;
use crate::messages::clean;
use crate::runtime::{Area, Batches, Edit, Finding, Issue, Level, Outcome, Severity, MOST_ISSUES, PREVIEW_TIME};
use crate::Loaded;

const MOST_FINDINGS: usize = 1000;
const MOST_TEXT: usize = 300;
const MOST_OBJECTS: usize = 1000;
const SEARCH: Duration = Duration::from_millis(200);
const SEARCH_EACH: Duration = Duration::from_micros(5);

#[derive(Default)]
struct Patience {
    objects: Cell<u32>,
    spent: Cell<Duration>,
    over: Cell<bool>,
}

impl Patience {
    fn matches(&self, q: &Query, ds: &DataSet, p: Prim) -> bool {
        if self.over.get() {
            return false;
        }
        let began = Instant::now();
        let matches = q.matches(ds, p);
        self.objects.set(self.objects.get().saturating_add(1));
        self.spent.set(self.spent.get() + began.elapsed());
        self.over.set(self.spent.get() > SEARCH + SEARCH_EACH * self.objects.get());
        matches && !self.over.get()
    }
}

pub(crate) struct PluginTool {
    plugin: Arc<Loaded>,
    index: usize,
    query: Option<Query>,
}

impl PluginTool {
    pub(crate) fn new(plugin: Arc<Loaded>, index: usize) -> PluginTool {
        let query = plugin.manifest.tools[index].applies.query.as_deref().and_then(|q| Query::parse_foreign(q).ok());
        PluginTool { plugin, index, query }
    }
}

impl Tool for PluginTool {
    fn info(&self) -> ToolInfo {
        self.plugin.names().tools[self.index].clone()
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        self.plugin.code.stopped()?;
        let a = &self.plugin.manifest.tools[self.index].applies;
        let kind = |p: Prim| match p {
            Prim::Node(_) => Type::Node,
            Prim::Way(_) => Type::Way,
            Prim::Relation(_) => Type::Relation,
        };
        let patience = Patience::default();
        let fits = sel.len() >= a.min && a.max.is_none_or(|m| sel.len() <= m) && sel.iter().all(|&p| a.types.contains(&kind(p)) && self.query.as_ref().is_none_or(|q| patience.matches(q, ds, p)));
        if patience.over.get() {
            return Err(self.plugin.code.gave_up(crate::messages::slow_search(&self.plugin.manifest.id)));
        }
        if fits { Ok(()) } else { Err(a.hint.get(&self.plugin.lang()).unwrap_or_default().to_string()) }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let began = Instant::now();
        let out = self.ask(ds, sel, params, false);
        self.plugin.slow[self.index].store(began.elapsed() > PREVIEW_TIME, Ordering::Relaxed);
        out
    }

    fn preview(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        if self.plugin.slow[self.index].load(Ordering::Relaxed) {
            return Err(crate::messages::no_preview());
        }
        self.ask(ds, sel, params, true)
    }
}

impl PluginTool {
    fn ask(&self, ds: &mut DataSet, sel: &[Prim], params: &Value, preview: bool) -> Result<Output, String> {
        self.check(ds, sel)?;
        let info = self.info();
        let params = complete(&info, params)?;
        let ids: Vec<String> = sel.iter().map(|&p| ds.osm_id(p).to_string()).collect();
        let (code, lang, id, params) = (&self.plugin.code, self.plugin.lang(), &self.plugin.manifest.tools[self.index].id, params.to_string());
        let outcome = if preview {
            code.preview(ds, &lang, id, &ids, &params).unwrap_or_else(|| {
                self.plugin.slow[self.index].store(true, Ordering::Relaxed);
                Err(crate::messages::no_preview())
            })?
        } else {
            code.run(ds, &lang, id, &ids, &params)?
        };
        let name = format!("{} ({})", info.name, self.plugin.names().module.name);
        output(ds, name, outcome).map_err(|e| crate::messages::cant_be_made(&self.plugin.manifest.id, &e))
    }
}

fn complete(info: &ToolInfo, given: &Value) -> Result<Value, String> {
    let mut out = Map::new();
    for p in &info.params {
        let (default, fits): (Value, fn(&ParamKind, &Value) -> bool) = match &p.kind {
            ParamKind::Number { default, .. } => (json!(default), |_, v| v.is_number()),
            ParamKind::Count { .. } => (Value::Null, |_, v| v.is_u64()),
            ParamKind::Bool { default } => (json!(default), |_, v| v.is_boolean()),
            ParamKind::Text { default } => (json!(default), |_, v| v.is_string()),
            ParamKind::Choice { default, .. } => (json!(default), |k, v| matches!(k, ParamKind::Choice { options, .. } if options.iter().any(|(o, _)| v == o))),
        };
        let value = match given.get(p.name).filter(|v| !v.is_null()) {
            Some(v) if fits(&p.kind, v) => v.clone(),
            Some(v) => return Err(format!("\"{}\" can't be {v}", p.name)),
            None => default,
        };
        out.insert(p.name.to_string(), value);
    }
    Ok(Value::Object(out))
}

pub(crate) fn output(ds: &mut DataSet, name: String, outcome: Outcome) -> Result<Output, String> {
    proposal::command(ds, name, outcome.edits.into_iter().map(proposed).collect(), &outcome.select)
}

fn proposed(edit: Edit) -> Proposed {
    match edit {
        Edit::AddNode((id, at, tags)) => Proposed { id, new_at: Some((at.lat, at.lon)), tags: tags.into_iter().map(|t| (t.key, Some(t.value))).collect() },
        Edit::SetTag((id, key, value)) => Proposed { id, new_at: None, tags: vec![(key, value)] },
    }
}

pub(crate) fn check_job(plugin: &Arc<Loaded>, validated: &Validated) -> Option<CheckJob> {
    if plugin.code.stopped().is_err() {
        return None;
    }
    let mut parts: Vec<(usize, DataSet, Vec<Prim>, f64)> = Vec::new();
    let patience = Patience::default();
    for (i, (objects, around)) in plugin.searches.iter().enumerate() {
        if !validated.is_on(plugin.codes[i]) {
            continue;
        }
        let ds = validated.ds;
        let mine: Vec<Prim> = validated.objects().iter().copied().filter(|&p| patience.matches(objects, ds, p)).collect();
        if mine.is_empty() {
            continue;
        }
        let keep = |ds: &DataSet, p: Prim| around.as_ref().is_some_and(|(q, _)| patience.matches(q, ds, p));
        let copy = excerpt::copy_with_surroundings(ds, &mine, around.as_ref().map(|(_, metres)| (*metres, &keep as excerpt::Keep)));
        let mine = mine.iter().filter_map(|&p| copy.find_live(ds.osm_id(p))).collect();
        parts.push((i, copy, mine, around.as_ref().map_or(0.0, |(_, metres)| *metres)));
    }
    if patience.over.get() {
        let why = plugin.code.gave_up(crate::messages::slow_search(&plugin.manifest.id));
        return Some(Box::new(move |_| Err(why)));
    }
    if parts.is_empty() {
        return None;
    }
    let plugin = plugin.clone();
    Some(Box::new(move |stop: &Arc<AtomicBool>| {
        let lang = plugin.lang();
        let mut out = Vec::new();
        for (i, ds, objects, reach) in parts {
            let Some(found) = plugin.code.check(Batches { check: &plugin.manifest.checks[i].id, ds, objects, reach }, &lang, stop)? else { break };
            if found.len() > MOST_ISSUES {
                plugin.code.note(Level::Warning, &format!("{} found too many issues: only the first {MOST_ISSUES} are taken", plugin.codes[i]));
            }
            for issue in found.into_iter().take(MOST_ISSUES) {
                match found_issue(&plugin, i, issue) {
                    Ok(f) => out.push(f),
                    Err(why) => plugin.code.note(Level::Warning, &format!("an issue of {} left out: {why}", plugin.codes[i])),
                }
            }
        }
        Ok(out)
    }))
}

fn found_issue(plugin: &Loaded, i: usize, issue: Issue) -> Result<FoundIssue, String> {
    let ids = issue.ids.iter().map(|id| id.parse::<OsmId>().map_err(|_| format!("\"{id}\" isn't an object's id"))).collect::<Result<Vec<OsmId>, String>>()?;
    if ids.is_empty() {
        return Err("it names no object".into());
    }
    if ids.len() > MOST_OBJECTS || issue.fix.as_ref().is_some_and(|f| f.edits.len() > MOST_OBJECTS) {
        return Err(format!("it names or changes more than {MOST_OBJECTS} objects"));
    }
    let names = plugin.names();
    let fix = issue.fix.map(|f| {
        let edits: Vec<Proposed> = f.edits.into_iter().map(proposed).collect();
        if edits.is_empty() {
            return Err("its fix has no edits".to_string());
        }
        proposal::check(&edits).map_err(|e| format!("its fix can't be made: {e}"))?;
        if let Some(e) = edits.iter().find(|e| !e.id.starts_with("new:") && !issue.ids.contains(&e.id)) {
            return Err(format!("its fix changes {}, which isn't one of its objects", e.id));
        }
        let name = format!("{} ({})", f.label, names.module.name);
        Ok(Fix::new(f.label, "edit.apply", json!({ "name": name, "edits": proposal::to_json(&edits) })))
    });
    Ok(FoundIssue {
        code: plugin.codes[i],
        severity: match issue.severity {
            Severity::Warning => mapache_packs::Severity::Warning,
            Severity::Info => mapache_packs::Severity::Info,
        },
        message: names.checks[i].to_string(),
        detail: issue.detail,
        ids,
        key: issue.key.map(|k| clean(&k, MOST_TEXT)),
        fix: fix.transpose()?,
    })
}

pub(crate) fn action_job(plugin: &Arc<Loaded>, id: &str, params: &Value) -> Option<Detached> {
    let action = plugin.manifest.actions.iter().position(|a| crate::action_id(&plugin.manifest.id, &a.id) == id)?;
    let area = mapache_tools::bbox_param(params, "bbox").and_then(|b| b.ok_or_else(|| "it needs \"bbox\": [min_lat, min_lon, max_lat, max_lon]".into()));
    let plugin = plugin.clone();
    Some(Box::new(move || {
        let [south, west, north, east] = area?.swne();
        let hosts = plugin.manifest.hosts();
        let mut found = plugin.code.act(&plugin.manifest.actions[action].id, Area { south, west, north, east }, &plugin.lang(), hosts.clone())?;
        if found.len() > MOST_FINDINGS {
            plugin.code.note(Level::Warning, &format!("{id} found {}: only the first {MOST_FINDINGS} are taken", found.len(), id = plugin.manifest.actions[action].id));
            found.truncate(MOST_FINDINGS);
        }
        let mut rows = Vec::new();
        for f in found {
            match finding(f, &hosts) {
                Ok(row) => rows.push(row),
                Err(why) => plugin.code.note(Level::Warning, &format!("a finding left out: {why}")),
            }
        }
        Ok(json!({ "plugin": plugin.manifest.id, "findings": rows }))
    }))
}

fn finding(f: Finding, hosts: &[String]) -> Result<Value, String> {
    if f.title.trim().is_empty() {
        return Err("it has no title".into());
    }
    if f.ids.len() > MOST_OBJECTS {
        return Err(format!("it names more than {MOST_OBJECTS} objects"));
    }
    if let Some(id) = f.ids.iter().find(|id| id.parse::<OsmId>().is_err()) {
        return Err(format!("\"{id}\" isn't an object's id"));
    }
    if f.at.is_some_and(|p| !((-90.0..=90.0).contains(&p.lat) && (-180.0..=180.0).contains(&p.lon))) {
        return Err("its place isn't on Earth".into());
    }
    if f.ids.is_empty() && f.at.is_none() {
        return Err("it has no objects and no place".into());
    }
    if let Some(link) = &f.link {
        crate::net::permitted(link, hosts)?;
    }
    let short = |s: &str| clean(s, MOST_TEXT);
    let severity = match f.severity {
        Severity::Warning => "warning",
        Severity::Info => "info",
    };
    Ok(json!({ "title": short(&f.title), "detail": short(&f.detail), "severity": severity, "ids": f.ids, "at": f.at.map(|p| [p.lat, p.lon]), "link": f.link }))
}

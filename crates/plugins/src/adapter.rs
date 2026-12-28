use std::cell::Cell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mapache_core::query::Query;
use mapache_core::{excerpt, DataSet, LatLon, OsmId, Prim};
use mapache_editor::{CheckJob, Checked, Detached, FoundIssue, ReviewJob, Unchecked, Validated};
use mapache_packs::Fix;
use mapache_tools::proposal::{self, Proposed};
use mapache_tools::{Output, ParamKind, Tool, ToolInfo};
use serde_json::{json, Map, Value};

use crate::manifest::Type;
use crate::messages::clean;
use crate::runtime::{Area, Batches, Edit, Finding, Fix as Offered, Found, Issue, Kind, Level, Member, Outcome, Place, Reviewed, Severity, Tag, MOST_ISSUES, MOST_LABEL, PREVIEW_TIME};
use crate::Loaded;

const MOST_FINDINGS: usize = 1000;
const COPYING: Duration = Duration::from_millis(250);
const MOST_REVIEWED: usize = 10_000;
const MOST_DATA: usize = 10_000;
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
        let tool = &self.plugin.manifest.tools[self.index];
        self.plugin.code.stopped(Kind::Tool, &tool.id)?;
        let a = &tool.applies;
        let kind = |p: Prim| match p {
            Prim::Node(_) => Type::Node,
            Prim::Way(_) => Type::Way,
            Prim::Relation(_) => Type::Relation,
        };
        let patience = Patience::default();
        let fits = sel.len() >= a.min && a.max.is_none_or(|m| sel.len() <= m) && sel.iter().all(|&p| a.types.contains(&kind(p)) && self.query.as_ref().is_none_or(|q| patience.matches(q, ds, p)));
        if patience.over.get() {
            return Err(self.plugin.code.gave_up(Kind::Tool, &tool.id, crate::messages::slow_search(self.plugin.names().module.name)));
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
        output(ds, name, outcome).map_err(|e| crate::messages::cant_be_made(self.plugin.names().module.name, &e))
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
    let mut out = proposal::command(ds, name, proposed(outcome.edits)?, &outcome.select)?;
    out.message = outcome.message.map(|m| clean(&m, MOST_TEXT)).filter(|m| !m.trim().is_empty());
    Ok(out)
}

fn proposed(edits: Vec<Edit>) -> Result<Vec<Proposed>, String> {
    let made = |id: String| if id.starts_with("new:") { Ok(id) } else { Err(format!("a new object's id must start with \"new:\", not \"{id}\"")) };
    let there = |id: String| if id.starts_with("new:") { Err(format!("{id} is new: what it is goes in the edit that makes it")) } else { Ok(id) };
    let place = |at: Place| Some((at.lat, at.lon));
    let tags = |all: Vec<Tag>| all.into_iter().map(|t| (t.key, Some(t.value))).collect();
    let members = |all: Vec<Member>| Some(all.into_iter().map(|m| (m.id, m.role)).collect());
    let one = |edit| {
        Ok(match edit {
            Edit::SetTag((id, key, value)) => Proposed { id, tags: vec![(key, value)], ..Proposed::default() },
            Edit::AddNode((id, at, with)) => Proposed { id: made(id)?, at: place(at), tags: tags(with), ..Proposed::default() },
            Edit::AddWay((id, nodes, with)) => Proposed { id: made(id)?, nodes: Some(nodes), tags: tags(with), ..Proposed::default() },
            Edit::AddRelation((id, of, with)) => Proposed { id: made(id)?, members: members(of), tags: tags(with), ..Proposed::default() },
            Edit::MoveNode((id, at)) => Proposed { id: there(id)?, at: place(at), ..Proposed::default() },
            Edit::SetNodes((id, nodes)) => Proposed { id: there(id)?, nodes: Some(nodes), ..Proposed::default() },
            Edit::SetMembers((id, of)) => Proposed { id: there(id)?, members: members(of), ..Proposed::default() },
            Edit::Delete(id) => Proposed { id, delete: true, ..Proposed::default() },
        })
    };
    edits.into_iter().map(one).collect()
}

struct Copied {
    ds: DataSet,
    reach: f64,
    checks: Vec<(usize, Vec<Prim>)>,
}

pub(crate) fn check_job(plugin: &Arc<Loaded>, validated: &Validated) -> Option<CheckJob> {
    let began = Instant::now();
    let ds = validated.ds;
    let mut copies: Vec<Copied> = Vec::new();
    let mut unchecked: Vec<Unchecked> = Vec::new();
    let not = |i: usize, why: String| Unchecked { code: plugin.codes[i], title: plugin.names().checks[i].to_string(), why };
    let slow = || crate::messages::slow_search(plugin.names().module.name);
    let gave_up = |i: usize| not(i, plugin.code.gave_up(Kind::Check, &plugin.manifest.checks[i].id, slow()));
    let patience = Patience::default();
    for (i, (objects, _)) in plugin.searches.iter().enumerate() {
        if !validated.is_on(plugin.codes[i]) {
            continue;
        }
        if let Err(off) = plugin.code.stopped(Kind::Check, &plugin.manifest.checks[i].id) {
            if !validated.objects().is_empty() {
                unchecked.push(not(i, off));
            }
            continue;
        }
        if patience.over.get() {
            unchecked.push(not(i, slow()));
            continue;
        }
        let mine: Vec<Prim> = validated.objects().iter().copied().filter(|&p| patience.matches(objects, ds, p)).collect();
        if patience.over.get() {
            unchecked.push(gave_up(i));
        } else if !mine.is_empty() {
            let around = &plugin.manifest.checks[i].around;
            match copies.iter_mut().find(|c| plugin.manifest.checks[c.checks[0].0].around == *around) {
                Some(c) => c.checks.push((i, mine)),
                None => copies.push(Copied { ds: DataSet::default(), reach: around.as_ref().map_or(0.0, |a| a.metres), checks: vec![(i, mine)] }),
            }
        }
    }
    let patience = Patience::default();
    copies.retain_mut(|c| {
        let around = plugin.searches[c.checks[0].0].1.as_ref();
        if patience.over.get() {
            unchecked.extend(c.checks.iter().map(|&(i, _)| not(i, slow())));
            return false;
        }
        let all: Vec<Prim> = c.checks.iter().flat_map(|(_, mine)| mine).copied().collect();
        let keep = |ds: &DataSet, p: Prim| around.is_some_and(|(q, _)| patience.matches(q, ds, p));
        c.ds = excerpt::copy_with_surroundings(ds, &all, &[], around.map(|(_, metres)| (*metres, &keep as excerpt::Keep)));
        if patience.over.get() {
            unchecked.extend(c.checks.iter().map(|&(i, _)| gave_up(i)));
            return false;
        }
        for (_, mine) in &mut c.checks {
            *mine = mine.iter().filter_map(|&p| c.ds.find_live(ds.osm_id(p))).collect();
        }
        true
    });
    plugin.copied_in(began.elapsed(), "checks", "ask for less in \"objects\" and \"around\", or for the same \"around\" in several checks, which is copied once");
    if copies.is_empty() && unchecked.is_empty() {
        return None;
    }
    let plugin = plugin.clone();
    Some(Box::new(move |stop: &Arc<AtomicBool>| {
        let lang = plugin.lang();
        let mut found: Vec<(usize, FoundIssue)> = Vec::new();
        'copies: for Copied { mut ds, reach, checks } in copies {
            for (i, objects) in checks {
                let answer = match plugin.code.check(Batches { check: &plugin.manifest.checks[i].id, ds: &mut ds, objects, reach }, &lang, stop) {
                    Ok(Some(answer)) => answer,
                    Ok(None) => break 'copies,
                    Err(why) => {
                        unchecked.push(Unchecked { code: plugin.codes[i], title: plugin.names().checks[i].to_string(), why });
                        continue;
                    }
                };
                if answer.len() > MOST_ISSUES {
                    plugin.code.note(Level::Warning, &format!("{} found too many issues: only the first {MOST_ISSUES} are taken", plugin.codes[i]));
                }
                for issue in answer.into_iter().take(MOST_ISSUES) {
                    match found_issue(&plugin, i, issue) {
                        Ok(f) => found.push((i, f)),
                        Err(why) => plugin.code.note(Level::Warning, &format!("an issue of {} left out: {why}", plugin.codes[i])),
                    }
                }
            }
        }
        found.sort_by_key(|(i, _)| *i);
        let issues = found.into_iter().map(|(_, f)| f).collect();
        Checked { issues, unchecked }
    }))
}

fn fix(f: Offered, ids: &[String], plugin: &str) -> Result<(Fix, Vec<Proposed>), String> {
    let edits = proposed(f.edits).map_err(|e| format!("its fix can't be made: {e}"))?;
    if edits.is_empty() {
        return Err("its fix has no edits".to_string());
    }
    proposal::check(&edits).map_err(|e| format!("its fix can't be made: {e}"))?;
    if let Some(e) = edits.iter().find(|e| !e.is_new() && !ids.contains(&e.id)) {
        return Err(format!("its fix changes {}, which isn't one of its objects", e.id));
    }
    let name = format!("{} ({plugin})", f.label);
    Ok((Fix::new(f.label, "edit.apply", json!({ "name": name, "edits": proposal::to_json(&edits) })), edits))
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
    let fix = issue.fix.map(|f| fix(f, &issue.ids, names.module.name).map(|(fix, _)| fix));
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
        at: issue.at.map(on_earth).transpose()?,
    })
}

fn on_earth(p: Place) -> Result<LatLon, String> {
    LatLon::checked(p.lat, p.lon).ok_or_else(|| "its place isn't on Earth".into())
}

pub(crate) fn action_job(plugin: &Arc<Loaded>, id: &str, params: &Value) -> Option<Detached> {
    let action = plugin.manifest.actions.iter().position(|a| crate::action_id(&plugin.manifest.id, &a.id) == id)?;
    let area = mapache_tools::bbox_param(params, "bbox").and_then(|b| b.ok_or_else(|| "it needs \"bbox\": [min_lat, min_lon, max_lat, max_lon]".into()));
    let plugin = plugin.clone();
    Some(Box::new(move || {
        let [south, west, north, east] = area?.swne();
        let hosts = plugin.manifest.hosts();
        let reviewed = plugin.reviews[action].is_some();
        if reviewed {
            plugin.code.stopped(Kind::Review, &plugin.manifest.actions[action].id)?;
        }
        let most = if reviewed { MOST_REVIEWED } else { MOST_FINDINGS };
        let mut found = plugin.code.act(&plugin.manifest.actions[action].id, Area { south, west, north, east }, &plugin.lang(), hosts.clone())?;
        if found.len() > most {
            plugin.code.note(Level::Warning, &format!("{id} found {}: only the first {most} are taken", found.len(), id = plugin.manifest.actions[action].id));
            found.truncate(most);
        }
        let mut rows = Vec::new();
        for mut f in found {
            let data = f.data.take().filter(|_| reviewed);
            match finding(f, &hosts).and_then(|row| with_data(row, data)) {
                Ok(row) => rows.push(row),
                Err(why) => plugin.code.note(Level::Warning, &format!("a finding left out: {why}")),
            }
        }
        let mut answer = json!({ "plugin": plugin.manifest.id, "findings": rows });
        if reviewed {
            answer["area"] = json!([south, west, north, east]);
        }
        Ok(answer)
    }))
}

fn with_data(mut row: Value, data: Option<String>) -> Result<Value, String> {
    if let Some(data) = data {
        if data.chars().count() > MOST_DATA {
            return Err(format!("its data has more than {MOST_DATA} characters"));
        }
        row["data"] = json!(data);
    }
    Ok(row)
}

pub(crate) fn review_job(plugin: &Arc<Loaded>, id: &str, found: &Value, ds: &DataSet) -> Option<ReviewJob> {
    let action = plugin.manifest.actions.iter().position(|a| crate::action_id(&plugin.manifest.id, &a.id) == id)?;
    let around = plugin.reviews[action].as_ref()?.as_ref();
    let began = Instant::now();
    let rows: Vec<Value> = found["findings"].as_array().cloned().unwrap_or_default();
    let findings: Vec<Finding> = rows.iter().map(as_finding).collect();
    let mut objects: Vec<Prim> = findings.iter().flat_map(|f| &f.ids).filter_map(|id| ds.find_live(id.parse().ok()?)).collect();
    objects.sort_unstable();
    objects.dedup();
    let places: Vec<LatLon> = findings.iter().filter_map(|f| f.at.and_then(|p| on_earth(p).ok())).collect();
    let patience = Patience::default();
    let keep = |ds: &DataSet, p: Prim| around.is_some_and(|(q, _)| patience.matches(q, ds, p));
    let mut copy = excerpt::copy_with_surroundings(ds, &objects, &places, around.map(|(_, metres)| (*metres, &keep as excerpt::Keep)));
    let took = began.elapsed();
    let gave_up = if patience.over.get() {
        Some(plugin.code.gave_up(Kind::Review, &plugin.manifest.actions[action].id, crate::messages::slow_search(plugin.names().module.name)))
    } else {
        (took > COPYING).then(crate::messages::too_much)
    };
    plugin.copied_in(took, "reviews", "ask for less in \"around\"");
    let at = |i: usize| found["area"][i].as_f64().unwrap_or_default();
    let area = Area { south: at(0), west: at(1), north: at(2), east: at(3) };
    let (plugin, reach) = (plugin.clone(), around.map_or(0.0, |(_, metres)| *metres));
    Some(Box::new(move |stop: &Arc<AtomicBool>| {
        if let Some(why) = gave_up {
            return Err(why);
        }
        let entry = &plugin.manifest.actions[action];
        let Some(mut said) = plugin.code.review(Found { action: &entry.id, area, findings: &findings, ds: &mut copy, reach }, &plugin.lang(), stop)? else {
            return Err("stopped".into());
        };
        said.sort_by_key(|r| r.finding);
        let (mut out, mut last): (Vec<Value>, Option<u32>) = (Vec::new(), None);
        for r in said {
            let finding = r.finding;
            let row = match rows.get(finding as usize) {
                None => Err("it says of a finding it wasn't given".to_string()),
                Some(_) if last == Some(finding) => Err("two of the same finding".to_string()),
                Some(row) => reviewed(row, r, plugin.names().module.name),
            };
            last = Some(finding);
            match row {
                Ok(row) => out.push(row),
                Err(why) => plugin.code.note(Level::Warning, &format!("a reviewed finding left out: {why}")),
            }
        }
        let left_out = rows.len() - out.len();
        if out.len() > MOST_FINDINGS {
            plugin.code.note(Level::Warning, &format!("{} still stand of what {} found: only the first {MOST_FINDINGS} are listed", out.len(), entry.id));
            out.truncate(MOST_FINDINGS);
        }
        Ok(json!({ "plugin": plugin.manifest.id, "findings": out, "left_out": left_out }))
    }))
}

fn as_finding(row: &Value) -> Finding {
    let text = |k: &str| row[k].as_str().map(str::to_string);
    Finding {
        title: text("title").unwrap_or_default(),
        detail: text("detail").unwrap_or_default(),
        severity: if row["severity"] == "warning" { Severity::Warning } else { Severity::Info },
        ids: row["ids"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_string)).collect(),
        at: row["at"][0].as_f64().zip(row["at"][1].as_f64()).map(|(lat, lon)| Place { lat, lon }),
        link: text("link"),
        data: text("data"),
    }
}

fn reviewed(row: &Value, r: Reviewed, plugin: &str) -> Result<Value, String> {
    let was = as_finding(row);
    let link = was.link.clone();
    let now = Finding { title: r.title.unwrap_or(was.title), detail: r.detail.unwrap_or(was.detail), severity: r.severity.unwrap_or(was.severity), ids: r.ids.unwrap_or(was.ids), at: r.at.or(was.at), link: None, data: None };
    let ids = now.ids.clone();
    let mut out = finding(now, &[])?;
    out["link"] = json!(link);
    if let Some(f) = r.fix {
        let (mut fix, edits) = fix(Offered { label: clean(&f.label, MOST_LABEL), edits: f.edits }, &ids, plugin)?;
        let parts: HashSet<&String> = edits.iter().flat_map(|e| e.nodes.iter().flatten().chain(e.members.iter().flatten().map(|(id, _)| id))).collect();
        let mut made: Vec<&String> = edits.iter().filter(|e| e.is_new() && !parts.contains(&e.id)).map(|e| &e.id).collect();
        made.dedup();
        if !made.is_empty() {
            fix.params["select"] = json!(made);
        }
        out["fix"] = json!(fix);
    }
    Ok(out)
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
    let at = f.at.map(on_earth).transpose()?;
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
    Ok(json!({ "title": short(&f.title), "detail": short(&f.detail), "severity": severity, "ids": f.ids, "at": at.map(|p| [p.lat(), p.lon()]), "link": f.link }))
}

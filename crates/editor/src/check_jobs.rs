use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mapache_core::{DataSet, LatLon, NodeIdx, OsmId, Prim};
use mapache_validator::{Fix, Issue, Scope, Severity};

use crate::{is_ignored, Editor, Event};

#[derive(Clone, Debug)]
pub struct FoundIssue {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub detail: String,
    pub ids: Vec<OsmId>,
    pub key: Option<String>,
    pub fix: Option<Fix>,
    pub at: Option<LatLon>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unchecked {
    pub code: &'static str,
    pub title: String,
    pub why: String,
}

#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub issues: Vec<FoundIssue>,
    pub unchecked: Vec<Unchecked>,
}

pub type CheckJob = Box<dyn FnOnce(&Arc<AtomicBool>) -> Checked + Send>;

pub struct Validated<'a> {
    pub ds: &'a DataSet,
    scope: Scope,
    objects: OnceCell<Vec<Prim>>,
}

impl Validated<'_> {
    pub fn objects(&self) -> &[Prim] {
        self.objects.get_or_init(|| {
            let mut objects = mapache_validator::objects_in(self.ds, self.scope);
            if self.scope == Scope::Changes {
                let mut there: HashSet<Prim> = objects.iter().copied().collect();
                let nodes: Vec<NodeIdx> = objects.iter().filter_map(|p| p.node()).collect();
                let ways = nodes.into_iter().flat_map(|n| self.ds.parent_ways(n)).map(Prim::Way);
                objects.extend(ways.filter(|&w| self.ds.is_live(w) && there.insert(w)));
            }
            objects
        })
    }

    pub fn is_on(&self, code: &str) -> bool {
        mapache_validator::is_enabled(code)
    }
}

type Answer = (&'static str, Checked);

#[derive(Default)]
pub(crate) struct CheckJobs {
    of: Option<(u64, u64)>,
    scope: Option<Scope>,
    stop: Arc<AtomicBool>,
    answers: Option<Mutex<Receiver<Answer>>>,
    pending: BTreeSet<&'static str>,
    began: Option<Instant>,
    found: BTreeMap<&'static str, Found>,
}

#[derive(Default)]
struct Found {
    issues: Vec<Issue>,
    hidden: usize,
    unchecked: Vec<Unchecked>,
}

impl Drop for CheckJobs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Editor {
    pub(crate) fn start_check_jobs(&mut self, scope: Scope) {
        let timing = std::env::var_os("MAPACHE_TIMING").is_some();
        let t = Instant::now();
        let mut jobs: Vec<(&'static str, CheckJob)> = Vec::new();
        if let Some(l) = self.layer() {
            let validated = Validated { ds: &l.ds, scope, objects: OnceCell::new() };
            jobs = self.modules.iter().filter(|(_, on)| *on).filter_map(|(m, _)| Some((m.info().id, m.check_job(&validated)?))).collect();
        }
        let of = self.layer().map(|l| (l.uid, l.ds.generation()));
        let mut before = std::mem::take(&mut self.check_jobs);
        let mut now = CheckJobs::default();
        (now.of, now.scope) = (of, Some(scope));
        if timing && !jobs.is_empty() {
            eprintln!("validate: copied for {} modules in {:.1} ms", jobs.len(), t.elapsed().as_secs_f64() * 1000.0);
        }
        if !jobs.is_empty() {
            now.began = Some(Instant::now());
            now.pending = jobs.iter().map(|(id, _)| *id).collect();
            if before.of.map(|o| o.0) == of.map(|o| o.0)
                && let Some(l) = self.layer()
            {
                now.found = std::mem::take(&mut before.found).into_iter().filter(|(id, _)| now.pending.contains(id)).collect();
                for f in now.found.values_mut() {
                    f.issues.retain(|i| i.prims.iter().all(|&p| l.ds.is_live(p)));
                }
            }
            let (tx, rx) = std::sync::mpsc::channel();
            now.answers = Some(Mutex::new(rx));
            for (id, job) in jobs {
                let (tx, stop, wake) = (tx.clone(), now.stop.clone(), self.check_waker.clone());
                std::thread::spawn(move || {
                    let answer = job(&stop);
                    if timing {
                        eprintln!("validate: {id} answered in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
                    }
                    if tx.send((id, answer)).is_ok()
                        && let Some(wake) = wake
                    {
                        wake();
                    }
                });
            }
        }
        self.check_jobs = now;
        self.list_found();
    }

    pub fn checking(&self) -> bool {
        !self.check_jobs.pending.is_empty()
    }

    pub fn checking_for(&self) -> Option<Duration> {
        self.check_jobs.began.filter(|_| self.checking()).map(|t| t.elapsed())
    }

    pub fn poll_checks(&mut self) -> bool {
        let mut any = false;
        loop {
            let next = match &self.check_jobs.answers {
                Some(rx) => rx.lock().unwrap_or_else(|e| e.into_inner()).try_recv(),
                None => return any,
            };
            match next {
                Ok(answer) => any |= self.take_answer(answer),
                Err(TryRecvError::Empty) => return any,
                Err(TryRecvError::Disconnected) => {
                    self.check_jobs.answers = None;
                    self.check_jobs.pending.clear();
                    return true;
                }
            }
        }
    }

    pub fn wait_for_checks(&mut self, most: Duration) -> bool {
        let end = Instant::now() + most;
        while self.checking() {
            let next = match &self.check_jobs.answers {
                Some(rx) => rx.lock().unwrap_or_else(|e| e.into_inner()).recv_timeout(end.saturating_duration_since(Instant::now())),
                None => break,
            };
            match next {
                Ok(answer) => {
                    self.take_answer(answer);
                }
                Err(RecvTimeoutError::Timeout) => return false,
                Err(RecvTimeoutError::Disconnected) => self.check_jobs.pending.clear(),
            }
        }
        true
    }

    fn take_answer(&mut self, (module, answer): Answer) -> bool {
        self.check_jobs.pending.remove(module);
        if self.issues_stale() || self.issues_for != self.check_jobs.of {
            return false;
        }
        let mut said: Vec<String> = self.check_jobs.found.get(module).map(|f| f.unchecked.iter().map(|u| u.why.clone()).collect()).unwrap_or_default();
        for Unchecked { why, .. } in &answer.unchecked {
            if !said.contains(why) {
                said.push(why.clone());
                self.emit(Event::Message(format!("⚠ {why}")));
            }
        }
        let Some(l) = self.layer() else { return false };
        let settings = mapache_validator::check_settings();
        let mut issues: Vec<Issue> = answer
            .issues
            .into_iter()
            .filter_map(|f| {
                let prims = f.ids.iter().map(|&id| l.ds.find_live(id)).collect::<Option<Vec<Prim>>>().filter(|p| !p.is_empty())?;
                let mut i = mapache_validator::issue(f.severity, f.code, &f.message, f.detail, prims, f.fix);
                (i.key, i.at) = (f.key, f.at);
                i.severity = match settings.get(f.code).and_then(|s| s.severity) {
                    Some(mapache_packs::pack::Severity::Info) => Severity::Info,
                    Some(_) => Severity::Warning,
                    None if i.severity == Severity::Info => Severity::Info,
                    None => Severity::Warning,
                };
                Some(i)
            })
            .collect();
        let all = issues.len();
        issues.retain(|i| !is_ignored(&l.ds, &self.ignored, i));
        let hidden = all - issues.len();
        self.check_jobs.found.insert(module, Found { issues, hidden, unchecked: answer.unchecked });
        self.list_found();
        true
    }

    fn list_found(&mut self) {
        let mut found: Vec<Issue> = self.check_jobs.found.values().flat_map(|f| f.issues.iter().cloned()).collect();
        found.sort_by_key(|i| i.severity);
        self.issues.truncate(self.own_issues.0);
        self.issues.extend(found);
        self.ignored_hidden = self.own_issues.1 + self.check_jobs.found.values().map(|f| f.hidden).sum::<usize>();
        self.object_issues.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    pub fn unchecked(&self) -> Vec<&Unchecked> {
        let of = self.check_jobs.of.map(|(uid, _)| uid);
        if of.is_none() || self.layer().map(|l| l.uid) != of {
            return Vec::new();
        }
        self.check_jobs.found.values().flat_map(|f| &f.unchecked).collect()
    }

    pub(crate) fn unchecked_json(&self) -> Vec<serde_json::Value> {
        let one = |u: &&Unchecked| serde_json::json!({ "code": u.code, "message": u.title, "detail": u.why, "plugin": mapache_validator::plugin_of(u.code) });
        self.unchecked().iter().map(one).collect()
    }

    pub fn issues_json(&self) -> serde_json::Value {
        let Some(l) = self.layer() else { return serde_json::Value::Null };
        let mut v = mapache_validator::to_json(&l.ds, self.issues());
        if let Some(all) = v.as_array_mut() {
            all.extend(self.unchecked_json().into_iter().map(|mut u| {
                u["unchecked"] = true.into();
                u["severity"] = "warning".into();
                u["ids"] = serde_json::json!([]);
                u
            }));
        }
        v
    }

    pub(crate) fn found_now(&self) -> &[Issue] {
        if self.checking() || self.issues_stale() { &[] } else { self.issues.get(self.own_issues.0..).unwrap_or_default() }
    }

    pub fn check_changes(&mut self) -> bool {
        let any = self.modules.iter().any(|(m, on)| *on && m.has_check_jobs());
        if any && (self.issues_stale() || self.check_jobs.scope != Some(Scope::Changes)) {
            self.validate(Scope::Changes);
        }
        any && self.checking()
    }

    pub(crate) fn settle_checks(&mut self) {
        if !self.check_wait.is_zero() {
            self.check_changes();
        }
    }

    pub(crate) fn issue_named(&self, p: &serde_json::Value) -> Result<Issue, String> {
        let l = self.layer().ok_or("no layer")?;
        let at = match p.get("id").and_then(serde_json::Value::as_str) {
            Some(id) => self.issues().iter().position(|i| mapache_validator::issue_id(&l.ds, i) == id).ok_or("no such issue in the last validation: validate again")?,
            None => {
                let at = mapache_tools::u64_param(p, "index").map_err(|_| "missing \"id\", the issue's")? as usize;
                if at >= self.own_issues.0 && at < self.issues().len() {
                    return Err("expected this issue's \"id\": a plugin's have no fixed place in the list".into());
                }
                at
            }
        };
        let issue = self.issues().get(at).cloned().ok_or("no such issue")?;
        if at >= self.own_issues.0 && self.checking() {
            return Err("Plugins are still checking the data. Try again in a moment".into());
        }
        Ok(issue)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{channel, Sender};

    use serde_json::{json, Value};

    use super::*;
    use crate::module::{Module, ModuleInfo};

    const CODE: &str = "slow/bench";

    struct Slow(Mutex<Vec<Receiver<Checked>>>);

    impl Module for Slow {
        fn info(&self) -> ModuleInfo {
            ModuleInfo { id: "slow", name: "Slow", description: "", opt_in: true, early: true }
        }
        fn has_check_jobs(&self) -> bool {
            true
        }
        fn check_job(&self, validated: &Validated) -> Option<CheckJob> {
            if validated.objects().is_empty() {
                return None;
            }
            let answer = self.0.lock().unwrap().pop()?;
            Some(Box::new(move |_| answer.recv().unwrap_or_else(|_| unchecked("not told"))))
        }
    }

    type Answers = Vec<Sender<Checked>>;

    fn checked(issues: Vec<FoundIssue>) -> Checked {
        Checked { issues, unchecked: Vec::new() }
    }

    fn unchecked(why: &str) -> Checked {
        Checked { issues: Vec::new(), unchecked: vec![Unchecked { code: CODE, title: "Bench".into(), why: why.into() }] }
    }

    fn editor(n: usize) -> (Editor, Answers) {
        let (answers, asked): (Answers, Vec<_>) = (0..n).map(|_| channel()).unzip();
        let mut e = Editor::new();
        e.add_module(Box::new(Slow(Mutex::new(asked.into_iter().rev().collect()))), true);
        e.run_id("file.new", json!({})).unwrap();
        for lon in [0.0, 0.001] {
            e.run_id("draw.node", json!({ "lat": 0.0, "lon": lon, "tags": { "amenity": "bench" } })).unwrap();
        }
        e.run_id("draw.node", json!({ "lat": 0.0, "lon": 0.002 })).unwrap();
        (e, answers)
    }

    fn found(id: &str, value: &str) -> FoundIssue {
        let fix = Fix::new("Change", "edit.apply", json!({ "edits": [{ "id": id, "tags": { "backrest": value } }] }));
        FoundIssue { code: CODE, severity: Severity::Error, message: "Bench".into(), detail: value.into(), ids: vec![id.parse().unwrap()], key: Some("backrest".into()), fix: Some(fix), at: None }
    }

    fn benches(e: &Editor) -> Vec<String> {
        let ds = &e.layer().unwrap().ds;
        let mut v: Vec<String> = mapache_core::query::Query::parse("amenity=bench").unwrap().run(ds).into_iter().map(|p| ds.osm_id(p).to_string()).collect();
        v.sort();
        v
    }

    fn tag(e: &Editor, id: &str) -> Option<String> {
        let ds = &e.layer().unwrap().ds;
        ds.tag(ds.find_live(id.parse().unwrap()).unwrap(), "backrest").map(str::to_string)
    }

    fn list(e: &Editor) -> Vec<Value> {
        mapache_validator::to_json(&e.layer().unwrap().ds, e.issues()).as_array().unwrap().clone()
    }

    fn settle(e: &mut Editor) {
        assert!(e.wait_for_checks(Duration::from_secs(10)));
    }

    #[test]
    fn a_review_has_what_the_checks_find() {
        let (mut e, answers) = editor(1);
        let ids = benches(&e);
        let late = |e: &mut Editor| e.run_id("data.review", json!({})).unwrap()["issues"].as_array().unwrap().iter().filter(|i| i["plugin"] == "slow").count();
        e.check_wait = Duration::ZERO;
        assert!(e.check_changes(), "they are at it");
        assert_eq!(late(&mut e), 0);
        answers[0].send(checked(vec![found(&ids[0], "yes")])).unwrap();
        settle(&mut e);
        assert!(!e.check_changes(), "they did, about this");
        assert_eq!(late(&mut e), 1);
    }

    #[test]
    fn issues_that_come_later_move_no_other() {
        let (mut e, answers) = editor(2);
        let ids = benches(&e);
        e.validate(Scope::Changes);
        assert!(e.checking());
        let own = list(&e);
        assert!(!own.is_empty() && own.iter().all(|i| i["plugin"].is_null()));
        answers[0].send(checked(vec![found(&ids[0], "yes"), found(&ids[1], "no")])).unwrap();
        settle(&mut e);
        let all = list(&e);
        assert_eq!(all[..own.len()], own[..], "the others where they were");
        let late = &all[own.len()..];
        assert_eq!(late.len(), 2);
        assert!(late.iter().all(|i| i["severity"] == "warning" && i["plugin"] == "slow"), "never an error: {late:?}");
        assert!(e.run_id("issue.fix", json!({ "index": own.len() })).unwrap_err().contains("\"id\""), "no place of its own");
        let second = late.iter().find(|i| i["detail"] == "no").unwrap();
        e.run_id("issue.fix", json!({ "id": second["id"] })).unwrap();
        assert_eq!((tag(&e, &ids[0]), tag(&e, &ids[1]).as_deref()), (None, Some("no")));
        assert_eq!(e.journal().last().unwrap().action, "edit.apply");
        e.run_id("edit.undo", json!({})).unwrap();
        assert_eq!(tag(&e, &ids[1]), None, "one step");
    }

    #[test]
    fn a_fix_never_lands_on_another_issue() {
        let (mut e, answers) = editor(2);
        let ids = benches(&e);
        e.validate(Scope::Changes);
        answers[0].send(checked(vec![found(&ids[0], "yes"), found(&ids[1], "no")])).unwrap();
        settle(&mut e);
        let before = list(&e);
        let of = |v: &[Value], detail: &str| v.iter().find(|i| i["detail"] == detail).unwrap()["id"].clone();
        let (yes, no) = (of(&before, "yes"), of(&before, "no"));
        e.run_id("edit.set_tags", json!({ "ids": [ids[0]], "tags": { "colour": "red" } })).unwrap();
        assert!(e.run_id("issue.fix", json!({ "id": no })).is_err());
        e.validate(Scope::Changes);
        assert_eq!(list(&e).iter().filter(|i| !i["plugin"].is_null()).count(), 2, "still listed meanwhile");
        assert!(e.run_id("issue.fix", json!({ "id": no })).unwrap_err().contains("still checking"));
        assert!(e.run_id("issue.ignore", json!({ "id": no })).is_err());
        answers[1].send(checked(vec![found(&ids[1], "no")])).unwrap();
        settle(&mut e);
        assert!(e.run_id("issue.fix", json!({ "id": yes })).unwrap_err().contains("no such issue"));
        assert_eq!(of(&list(&e), "no"), no, "the same issue keeps its id");
        e.run_id("issue.fix", json!({ "id": no })).unwrap();
        assert_eq!((tag(&e, &ids[0]), tag(&e, &ids[1]).as_deref()), (None, Some("no")));
    }

    #[test]
    fn an_answer_about_data_that_changed_is_dropped() {
        let (mut e, answers) = editor(1);
        let ids = benches(&e);
        e.validate(Scope::Changes);
        let own = list(&e).len();
        e.run_id("edit.set_tags", json!({ "ids": [ids[0]], "tags": { "colour": "red" } })).unwrap();
        answers[0].send(checked(vec![found(&ids[0], "yes")])).unwrap();
        settle(&mut e);
        assert_eq!(list(&e).len(), own);
    }

    #[test]
    fn ignored_ones_and_a_check_that_fails() {
        let (mut e, answers) = editor(5);
        let ids = benches(&e);
        e.validate(Scope::Changes);
        answers[0].send(checked(vec![found(&ids[0], "yes")])).unwrap();
        settle(&mut e);
        let id = list(&e).last().unwrap()["id"].clone();
        let p = e.layer().unwrap().ds.find_live(ids[0].parse().unwrap()).unwrap();
        assert!(e.object_issues(p).iter().any(|i| i.code == CODE), "in the properties panel too");
        e.run_id("issue.ignore", json!({ "id": id })).unwrap();
        e.validate(Scope::Changes);
        answers[1].send(checked(vec![FoundIssue { message: "Banco".into(), ..found(&ids[0], "yes") }])).unwrap();
        settle(&mut e);
        assert!(list(&e).iter().all(|i| i["plugin"].is_null()));
        assert_eq!(e.ignored_hidden, 1);
        e.validate(Scope::Changes);
        answers[2].send(unchecked("The plugin slow failed (no reason)")).unwrap();
        settle(&mut e);
        let said = |e: &mut Editor| e.take_events().iter().any(|v| matches!(v, Event::Message(m) if m.contains("The plugin slow failed")));
        assert!(said(&mut e) && !e.checking());
        assert_eq!(e.unchecked().len(), 1);
        let last = e.issues_json().as_array().unwrap().last().unwrap().clone();
        assert_eq!((&last["unchecked"], &last["message"], &last["plugin"]), (&json!(true), &json!("Bench"), &json!("slow")));
        assert_eq!(e.run_id("data.review", json!({})).unwrap()["unchecked"][0]["code"], CODE);
        e.validate(Scope::Changes);
        assert_eq!(e.unchecked().len(), 1, "meanwhile too");
        answers[3].send(unchecked("The plugin slow failed (no reason)")).unwrap();
        settle(&mut e);
        assert!(!said(&mut e) && e.unchecked().len() == 1);
        e.validate(Scope::Changes);
        answers[4].send(checked(Vec::new())).unwrap();
        settle(&mut e);
        assert!(e.unchecked().is_empty());
        assert!(e.run_id("data.review", json!({})).unwrap()["unchecked"].is_null());
    }

    #[test]
    fn edits_as_data_are_all_or_none() {
        let (mut e, _) = editor(0);
        let ids = benches(&e);
        let steps = |e: &Editor| e.layer().unwrap().history.len_done();
        let before = steps(&e);
        assert!(e.run_id("edit.apply", json!({ "edits": [{ "id": ids[0], "tags": { "backrest": "yes" } }, { "id": "n99", "tags": { "a": "b" } }] })).is_err());
        assert_eq!((tag(&e, &ids[0]), steps(&e)), (None, before));
        e.run_id("edit.apply", json!({ "edits": [{ "id": ids[0], "tags": { "backrest": "yes" } }, { "id": "new:1", "lat": 0.0, "lon": 0.003, "tags": { "amenity": "bench" } }], "select": ["new:1"] })).unwrap();
        assert_eq!((benches(&e).len(), steps(&e), e.selection().len()), (3, before + 1, 1));
        e.run_id("edit.undo", json!({})).unwrap();
        assert_eq!(benches(&e), ids);
    }
}

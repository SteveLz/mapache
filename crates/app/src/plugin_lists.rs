use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use eframe::egui;
use egui::{Color32, Vec2};
use mapache_core::{LatLon, Prim};
use mapache_editor::{ActionCall, ActionSpec, Editor};
use mapache_validator::Severity;
use serde_json::{json, Value};

use crate::finding_marks::{Mark, RowId};
use crate::fix_preview::FixPreview;
use crate::i18n::{tr, tr_msg, trf};
use crate::icons;

pub struct Offer {
    pub spec: ActionSpec,
    pub plugin: String,
}

struct Row {
    title: Arc<str>,
    detail: String,
    severity: Severity,
    ids: Vec<String>,
    at: Option<[f64; 2]>,
    link: Option<String>,
    fix: Option<Fix>,
    place: Option<LatLon>,
}

impl Row {
    fn is(&self, other: &Row) -> bool {
        (&self.title, &self.ids, self.at) == (&other.title, &other.ids, other.at)
    }

    fn place(&self, editor: &Editor) -> Option<LatLon> {
        if let Some([lat, lon]) = self.at {
            return LatLon::checked(lat, lon);
        }
        let ds = &editor.layer()?.ds;
        self.ids.iter().filter_map(|id| ds.find_live(id.parse().ok()?)).find_map(|p| {
            let points = ds.points_of(p);
            points.get(points.len() / 2).copied()
        })
    }
}

struct Fix {
    label: String,
    call: ActionCall,
}

type Of = Option<(u64, u64)>;

fn now(editor: &Editor) -> Of {
    editor.layer().map(|l| (l.uid, l.ds.generation()))
}

struct Found {
    said: Value,
    listed: Option<Result<(Vec<Row>, u64), String>>,
    of: Of,
    review: Option<Review>,
    placed: Option<Of>,
    current: Option<usize>,
}

struct Review {
    answer: Receiver<Result<Value, String>>,
    of: Of,
    stop: Arc<AtomicBool>,
}

impl Drop for Review {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Found {
    fn new(said: Value) -> Found {
        Found { said, listed: None, of: None, review: None, placed: None, current: None }
    }

    fn follow(&mut self, id: &str, editor: &Editor, ctx: &egui::Context) {
        let now = now(editor);
        let looking = self.review.as_ref().is_some_and(|r| r.of == now);
        let failed = matches!(self.listed, Some(Err(_)));
        if looking || failed || (self.listed.is_some() && (self.of == now || editor.issues_stale())) {
            return;
        }
        self.review = editor.review_job(id, &self.said).map(|job| {
            let ((tx, answer), stop) = (channel(), Arc::<AtomicBool>::default());
            let raised = stop.clone();
            crate::loader::reply(&tx, ctx, move || job(&raised));
            Review { answer, of: now, stop }
        });
        if self.review.is_none() {
            self.list(Ok(rows(&self.said)), now);
        }
    }

    fn poll(&mut self) {
        let Some(review) = &self.review else { return };
        let answer = match review.answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the plugin stopped".to_string()),
            Ok(answer) => answer,
        };
        let of = review.of;
        self.review = None;
        self.list(answer.map(|v| rows(&v)), of);
    }

    fn list(&mut self, listed: Result<(Vec<Row>, u64), String>, of: Of) {
        let was = self.current.and_then(|i| self.rows().get(i));
        let current = was.and_then(|was| listed.as_ref().ok()?.0.iter().position(|r| r.is(was)));
        *self = Found { said: std::mem::take(&mut self.said), listed: Some(listed), of, review: self.review.take(), placed: None, current };
    }

    fn rows(&self) -> &[Row] {
        match &self.listed {
            Some(Ok((rows, _))) => rows,
            _ => &[],
        }
    }

    fn place(&mut self, editor: &Editor) {
        let now = now(editor);
        if self.placed == Some(now) || (self.placed.is_some() && editor.issues_stale()) {
            return;
        }
        self.placed = Some(now);
        if let Some(Ok((rows, _))) = &mut self.listed {
            for row in rows {
                row.place = row.place(editor);
            }
        }
    }
}

#[derive(Default)]
pub struct Lists {
    pub offers: Vec<Offer>,
    asked: BTreeMap<String, Receiver<Result<Value, String>>>,
    found: BTreeMap<String, Result<Found, String>>,
    pub marks: Vec<Mark>,
    pub lit: Vec<RowId>,
    pub pointed: Vec<RowId>,
    reveal: bool,
}

fn rows(answer: &Value) -> (Vec<Row>, u64) {
    let text = |f: &Value, k: &str| f[k].as_str().unwrap_or_default().to_string();
    let row = |f: &Value| Row {
        title: text(f, "title").into(),
        detail: text(f, "detail"),
        severity: if f["severity"] == "warning" { Severity::Warning } else { Severity::Info },
        ids: f["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(str::to_string)).collect(),
        at: f["at"][0].as_f64().zip(f["at"][1].as_f64()).map(|(lat, lon)| [lat, lon]),
        link: f["link"].as_str().map(str::to_string),
        fix: f["fix"].as_object().map(|x| Fix { label: x["label"].as_str().unwrap_or_default().to_string(), call: ActionCall::new(x["action"].as_str().unwrap_or_default(), x["params"].clone()) }),
        place: None,
    };
    (answer["findings"].as_array().into_iter().flatten().map(row).collect(), answer["left_out"].as_u64().unwrap_or_default())
}

impl Lists {
    pub fn ask(&mut self, editor: &Editor, ctx: &egui::Context, call: &ActionCall) {
        if self.asked.contains_key(&call.action) {
            return;
        }
        match editor.detached(&call.action, &call.params) {
            Some(work) => {
                let (tx, rx) = channel();
                crate::loader::reply(&tx, ctx, work);
                self.asked.insert(call.action.clone(), rx);
            }
            None => {
                self.found.insert(call.action.clone(), Err(format!("unknown action: {}", call.action)));
            }
        }
    }

    pub fn poll(&mut self) {
        let offers = &self.offers;
        let offered = |id: &String| offers.iter().any(|o| o.spec.id == *id);
        let found = &mut self.found;
        self.asked.retain(|id, rx| match rx.try_recv() {
            Err(TryRecvError::Empty) => offered(id),
            Err(TryRecvError::Disconnected) => false,
            Ok(answer) => {
                found.insert(id.clone(), answer.map(Found::new));
                false
            }
        });
        self.found.retain(|id, _| offered(id));
        self.found.values_mut().filter_map(|f| f.as_mut().ok()).for_each(Found::poll);
    }

    pub fn busy(&self) -> bool {
        !self.asked.is_empty() || self.found.values().flatten().any(|f| f.listed.is_none() || f.review.is_some())
    }

    pub fn picked(&mut self, row: RowId, editor: &Editor, calls: &mut Vec<ActionCall>) {
        self.go_to(row);
        self.reveal = true;
        let found = self.offers.get(row.0).and_then(|o| self.found.get(&o.spec.id));
        if let (Some(l), Some(Ok(found))) = (editor.layer(), found) {
            let live = found.rows().get(row.1).map_or_else(Vec::new, |r| live(r, editor));
            if !live.is_empty() {
                calls.push(crate::map::select(&l.ds, &live));
            }
        }
    }

    fn go_to(&mut self, (list, row): RowId) {
        for (n, o) in self.offers.iter().enumerate() {
            if let Some(Ok(found)) = self.found.get_mut(&o.spec.id) {
                found.current = (n == list).then_some(row);
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, editor: &Editor, fixes: &mut FixPreview, calls: &mut Vec<ActionCall>) {
        let mut close = None;
        let mut gone_to = None;
        let reveal = std::mem::take(&mut self.reveal);
        self.marks.clear();
        self.lit.clear();
        for (n, o) in self.offers.iter().enumerate() {
            let id = &o.spec.id;
            if let Some(Ok(found)) = self.found.get_mut(id) {
                found.follow(id, editor, ui.ctx());
                found.place(editor);
            }
            let first = matches!(self.found.get(id), Some(Ok(f)) if f.listed.is_none());
            let asked = first || self.asked.contains_key(id);
            let from = trf("From the plugin {plugin}", &[("plugin", &o.plugin)]);
            ui.horizontal(|ui| {
                let icon = o.spec.icon.as_deref().unwrap_or("puzzle");
                let label = icons::with(icon, &o.spec.name);
                if ui.add_enabled(!asked, egui::Button::new(label)).on_hover_text(format!("{}\n{from}", o.spec.description)).clicked() {
                    calls.push(ActionCall::new(id.clone(), json!({})));
                }
                if asked {
                    ui.spinner();
                }
            });
            let found = self.found.get(id).filter(|_| !asked).and_then(|f| match f {
                Ok(f) => Some(f.listed.as_ref()?.as_ref().map(|listed| (f, listed))),
                Err(why) => Some(Err(why)),
            });
            match found {
                None => {}
                Some(Err(why)) => {
                    crate::ui::notice_raw(ui, crate::ui::Status::Warning, &tr_msg(why));
                }
                Some(Ok((_, (rows, 0)))) if rows.is_empty() => {
                    ui.label(crate::theme::hint(tr("Nothing found in the area.")));
                }
                Some(Ok((f, (rows, left_out)))) => {
                    let open = crate::theme::collapsible_with(ui, &format!("issues.found.{id}"), &o.spec.name, Some(rows.len()), true, |ui| {
                        if crate::theme::icon_button(ui, "x").on_hover_text(tr("Clear the list")).clicked() {
                            close = Some(id.clone());
                        }
                    });
                    if open {
                        let pointed = self.pointed.iter().filter(|(list, _)| *list == n).map(|(_, row)| *row).collect();
                        let shown = list(ui, id, rows, Options { current: f.current, pointed, reveal, fixes: f.of == now(editor) }, editor, fixes, calls);
                        gone_to = gone_to.or(shown.gone_to.map(|row| (n, row)));
                        self.lit.extend(shown.pointed.or(f.current).map(|row| (n, row)));
                        self.marks.extend(rows.iter().enumerate().filter_map(|(row, r)| Some(Mark { row: (n, row), at: r.place?, severity: r.severity, title: r.title.clone() })));
                        if *left_out > 0 {
                            let n = usize::try_from(*left_out).unwrap_or(usize::MAX);
                            ui.label(crate::theme::hint(crate::i18n::trn("{n} left out by the plugin, going by the data you have open", "{n} left out by the plugin, going by the data you have open", n)));
                        }
                    }
                }
            }
        }
        if let Some(id) = close {
            self.found.remove(&id);
        }
        if let Some(row) = gone_to {
            self.go_to(row);
        }
        if !self.offers.is_empty() {
            ui.add_space(crate::theme::space::S);
        }
    }
}

const ROW: f32 = 38.0;

struct Options {
    current: Option<usize>,
    pointed: Vec<usize>,
    reveal: bool,
    fixes: bool,
}

#[derive(Default)]
struct Shown {
    pointed: Option<usize>,
    gone_to: Option<usize>,
}

fn list(ui: &mut egui::Ui, id: &str, rows: &[Row], options: Options, editor: &Editor, fixes: &mut FixPreview, calls: &mut Vec<ActionCall>) -> Shown {
    let mut out = Shown::default();
    let most = (ui.available_height() / 2.0).max(4.0 * ROW);
    let fix_w = ui.painter().layout_no_wrap(tr("Fix").to_string(), egui::FontId::proportional(crate::theme::size::BODY), Color32::WHITE).size().x + 2.0 * crate::theme::space::M + crate::theme::space::S;
    crate::ui::Scroll::vertical().id_salt(id).max_height(most).auto_shrink([false, true]).show(ui, |ui| {
        crate::ui::virtual_rows_to(ui, ROW, rows.len(), options.current.filter(|_| options.reveal), |ui, i| {
            let row = &rows[i];
            let link_w = if row.link.is_some() { crate::theme::ROW } else { 0.0 };
            let fix_w = if row.fix.is_some() { fix_w } else { 0.0 };
            let (rect, resp) = crate::ui::row_with(ui, crate::ui::RowOpts::new(ROW).soft(true).selected(options.current == Some(i)).flash(if options.pointed.contains(&i) { 1.0 } else { 0.0 }));
            if ui.rect_contains_pointer(rect) {
                out.pointed = Some(i);
            }
            let (icon, color) = crate::theme::severity(ui, row.severity);
            let painter = ui.painter_at(rect);
            painter.text(rect.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, icons::icon(icon), egui::FontId::proportional(crate::theme::size::ROW_ICON), color);
            let width = (rect.width() - 32.0 - link_w - fix_w).max(0.0);
            let line = |text: String, size: f32, color: Color32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let (ink, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
            let under = [row.ids.join(", "), row.detail.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let title = line(row.title.to_string(), crate::theme::size::BODY, ink);
            let y = rect.top() + 3.0;
            let below = y + 1.0 + title.size().y;
            painter.galley(egui::pos2(rect.left() + 28.0, y), title, ink);
            painter.galley(egui::pos2(rect.left() + 28.0, below), line(under.clone(), crate::theme::size::SMALL, weak), weak);
            let mut used = false;
            if let Some(link) = &row.link {
                let b = egui::Rect::from_min_size(egui::pos2(rect.right() - fix_w - link_w, rect.center().y - 11.0), Vec2::new(link_w - 2.0, 22.0));
                if ui.put(b, egui::Button::new(egui::RichText::new(icons::icon("external-link")).weak()).frame(false)).on_hover_text(link).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                    used = true;
                }
            }
            if let Some(fix) = &row.fix {
                let b = egui::Rect::from_min_size(egui::pos2(rect.right() - fix_w, rect.center().y - 11.0), Vec2::new(fix_w - 4.0, 22.0));
                let r = ui.scope(|ui| {
                    if !options.fixes {
                        ui.disable();
                    }
                    let r = ui.put(b, egui::Button::new(tr("Fix")));
                    fixes.offer(r, &fix.label, &fix.call.action, &fix.call.params, &[]).on_disabled_hover_text(tr("The data changed: the plugin is looking at it again"))
                });
                if r.inner.clicked() {
                    make(fix, row, editor, calls);
                    used = true;
                }
            }
            let mut tip = format!("{}\n{under}", row.title);
            if row.at.is_none() && !row.ids.iter().any(|id| is_open(editor, id)) {
                tip = format!("{tip}\n{}", tr("It isn't in the data you have open."));
            }
            let resp = resp.on_hover_text(tip);
            if resp.clicked() && !used {
                out.gone_to = Some(i);
                go_to(row, editor, calls);
            }
        });
    });
    out
}

fn is_open(editor: &Editor, id: &str) -> bool {
    editor.layer().is_some_and(|l| id.parse().ok().and_then(|id| l.ds.find_live(id)).is_some())
}

fn make(fix: &Fix, row: &Row, editor: &Editor, calls: &mut Vec<ActionCall>) {
    if fix.call.params.get("select").is_none()
        && let Some(l) = editor.layer()
    {
        calls.push(crate::map::select(&l.ds, &live(row, editor)));
    }
    calls.push(fix.call.clone());
}

fn live(row: &Row, editor: &Editor) -> Vec<Prim> {
    editor.layer().map_or_else(Vec::new, |l| row.ids.iter().filter_map(|id| l.ds.find_live(id.parse().ok()?)).collect())
}

fn go_to(row: &Row, editor: &Editor, calls: &mut Vec<ActionCall>) {
    let mut points: Vec<[f64; 2]> = row.at.into_iter().collect();
    if let Some(l) = editor.layer() {
        let live = live(row, editor);
        if !live.is_empty() {
            calls.push(crate::map::select(&l.ds, &live));
            let b = l.ds.bbox_of(&live);
            if points.is_empty() && !b.is_empty() {
                points = vec![[b.min.lat(), b.min.lon()], [b.max.lat(), b.max.lon()]];
            }
        }
    }
    if !points.is_empty() {
        calls.push(ActionCall::new("view.fit", json!({ "points": points, "meters": 60 })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r#"
const PLACES = [0, 0.001].map((lon) => ({ lat: 0, lon }));
function act() { return PLACES.map((at, i) => ({ title: `Bench ${i}`, detail: "", severity: "info", ids: [], at })); }
function review(name, area, findings) {
  return findings.flatMap((f, finding) => (host.find("amenity=bench", f.at, 10, 1).length ? [] : [{ finding, fix: { label: "Add it", edits: [edit.addNode("new:1", f.at, { amenity: "bench" })] } }]));
}"#;

    const ID: &str = "plugin.benches.look";

    fn editor(name: &str, source: &str) -> (Editor, Lists) {
        let folder = std::env::temp_dir().join(format!("mapache-app-lists-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let manifest = json!({ "format": "mapache-plugin/1", "api": mapache_plugins::API, "id": "benches", "name": "Benches", "description": "x", "version": "1", "author": "x", "licence": "CC0-1.0", "file": "plugin.js",
            "network": [{ "host": "example.org", "reason": "to look" }],
            "actions": [{ "id": "look", "name": "Look", "description": "Looks", "review": { "around": { "query": "amenity=bench", "metres": 10 } } }] });
        std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
        std::fs::write(folder.join("plugin.js"), source).unwrap();
        let plugin = mapache_plugins::Plugin::load(&folder, "en").unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        let mut e = Editor::new();
        e.add_module(Box::new(plugin), true);
        e.run_id("file.new", json!({})).unwrap();
        let spec = e.actions().into_iter().find(|a| a.id == ID).unwrap();
        (e, Lists { offers: vec![Offer { spec, plugin: "Benches".into() }], ..Default::default() })
    }

    fn settle(lists: &mut Lists, editor: &Editor, ctx: &egui::Context) {
        let began = std::time::Instant::now();
        loop {
            lists.poll();
            if let Some(Ok(f)) = lists.found.get_mut(ID) {
                f.follow(ID, editor, ctx);
            }
            if !lists.busy() {
                return;
            }
            assert!(began.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_list_follows_the_data_and_its_fixes_are_of_it() {
        let ctx = egui::Context::default();
        let (mut e, mut lists) = editor("follows", SOURCE);
        lists.ask(&e, &ctx, &ActionCall::new(ID, json!({ "bbox": [0, 0, 1, 1] })));
        settle(&mut lists, &e, &ctx);
        let listed = |lists: &Lists| {
            let Some(Ok(f)) = lists.found.get(ID) else { panic!() };
            let (rows, left_out) = f.listed.as_ref().unwrap().as_ref().unwrap();
            (rows.iter().map(|r| r.title.to_string()).collect::<Vec<_>>(), *left_out, f.of)
        };
        assert_eq!(listed(&lists), (vec!["Bench 0".to_string(), "Bench 1".into()], 0, now(&e)));
        let mut calls = Vec::new();
        let Some(Ok(Found { listed: Some(Ok((rows, _))), .. })) = lists.found.get(ID) else { panic!() };
        make(rows[0].fix.as_ref().unwrap(), &rows[0], &e, &mut calls);
        let steps = e.layer().unwrap().history.len_done();
        for c in &calls {
            e.run(c).unwrap();
        }
        assert_eq!((e.layer().unwrap().history.len_done(), e.selection().len()), (steps + 1, 1));
        lists.poll();
        let Some(Ok(f)) = lists.found.get_mut(ID) else { panic!() };
        f.follow(ID, &e, &ctx);
        assert!(f.review.is_none() && f.of != now(&e));
        e.validate(mapache_validator::Scope::Changes);
        settle(&mut lists, &e, &ctx);
        assert_eq!(listed(&lists), (vec!["Bench 1".to_string()], 1, now(&e)));
        e.run_id("edit.undo", json!({})).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        settle(&mut lists, &e, &ctx);
        assert_eq!(listed(&lists).0.len(), 2, "undone, it is missing again");
    }

    #[test]
    fn a_review_that_fails_isnt_tried_at_each_edit() {
        let ctx = egui::Context::default();
        let (mut e, mut lists) = editor("throws", &SOURCE.replace("findings.flatMap", "missing.flatMap"));
        let ask = ActionCall::new(ID, json!({ "bbox": [0, 0, 1, 1] }));
        lists.ask(&e, &ctx, &ask);
        settle(&mut lists, &e, &ctx);
        e.run_id("draw.node", json!({ "lat": 0.5, "lon": 0.5, "tags": { "amenity": "bench" } })).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        let Some(Ok(f)) = lists.found.get_mut(ID) else { panic!() };
        f.follow(ID, &e, &ctx);
        assert!(f.review.is_none() && matches!(&f.listed, Some(Err(why)) if why.contains("ReferenceError")));
    }

    fn frame(lists: &mut Lists, editor: &Editor, ctx: &egui::Context) -> Vec<ActionCall> {
        let mut calls = Vec::new();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(300.0, 600.0))), ..Default::default() };
        ctx.run_ui(input, |ui| lists.ui(ui, editor, &mut FixPreview::default(), &mut calls)).textures_delta.clear();
        calls
    }

    #[test]
    fn the_rows_in_sight_are_marked_on_the_map() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let source = r#"function act() {
  const row = { title: "Here", detail: "", severity: "info", ids: [], at: { lat: 1, lon: 2 } };
  return [row, { ...row, title: "Line", severity: "warning", ids: ["w9", "w-4"], at: undefined }, { ...row, title: "Away", ids: ["n5"], at: undefined }];
}
function review(name, area, findings) { return findings.map((f, finding) => ({ finding })); }"#;
        let (mut e, mut lists) = editor("marks", source);
        e.run_id("draw.way", json!({ "nodes": [[0.0, 0.0], [0.0, 0.001], [0.0, 0.002]], "tags": { "highway": "residential" } })).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        lists.ask(&e, &ctx, &ActionCall::new(ID, json!({ "bbox": [0, 0, 1, 1] })));
        settle(&mut lists, &e, &ctx);
        frame(&mut lists, &e, &ctx);
        let marks = |lists: &mut Lists| std::mem::take(&mut lists.marks).iter().map(|m| (m.row, m.title.to_string(), m.at.lat(), m.at.lon())).collect::<Vec<_>>();
        assert_eq!(marks(&mut lists), [((0, 0), "Here".into(), 1.0, 2.0), ((0, 1), "Line".into(), 0.0, 0.001)], "on the line, not beside it");
        assert!(lists.lit.is_empty());
        let mut calls = Vec::new();
        lists.picked((0, 1), &e, &mut calls);
        assert_eq!(calls.iter().map(|c| c.action.as_str()).collect::<Vec<_>>(), ["selection.set"]);
        frame(&mut lists, &e, &ctx);
        assert_eq!((&lists.lit, lists.reveal), (&vec![(0, 1)], false));
        e.run_id("draw.node", json!({ "lat": 0.5, "lon": 0.5, "tags": { "amenity": "bench" } })).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        let Some(Ok(f)) = lists.found.get_mut(ID) else { panic!() };
        let rows = rows(&json!({ "findings": [{ "title": "Line", "ids": ["w9", "w-4"], "at": null }] }));
        f.list(Ok(rows), now(&e));
        frame(&mut lists, &e, &ctx);
        assert_eq!((marks(&mut lists).len(), &lists.lit), (1, &vec![(0, 0)]));
        lists.found.clear();
        frame(&mut lists, &e, &ctx);
        assert!(lists.marks.is_empty() && lists.lit.is_empty());
    }
}

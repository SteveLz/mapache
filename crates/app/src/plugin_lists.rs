use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui;
use egui::{Color32, Vec2};
use mapache_editor::{ActionCall, ActionSpec, Editor};
use mapache_validator::Severity;
use serde_json::{json, Value};

use crate::i18n::{tr, tr_msg, trf};
use crate::icons;

pub struct Offer {
    pub spec: ActionSpec,
    pub plugin: String,
}

struct Row {
    title: String,
    detail: String,
    severity: Severity,
    ids: Vec<String>,
    at: Option<[f64; 2]>,
    link: Option<String>,
}

#[derive(Default)]
pub struct Lists {
    pub offers: Vec<Offer>,
    asked: BTreeMap<String, Receiver<Result<Value, String>>>,
    found: BTreeMap<String, Result<Vec<Row>, String>>,
}

fn rows(answer: &Value) -> Vec<Row> {
    let text = |f: &Value, k: &str| f[k].as_str().unwrap_or_default().to_string();
    let row = |f: &Value| Row {
        title: text(f, "title"),
        detail: text(f, "detail"),
        severity: if f["severity"] == "warning" { Severity::Warning } else { Severity::Info },
        ids: f["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(str::to_string)).collect(),
        at: f["at"][0].as_f64().zip(f["at"][1].as_f64()).map(|(lat, lon)| [lat, lon]),
        link: f["link"].as_str().map(str::to_string),
    };
    answer["findings"].as_array().into_iter().flatten().map(row).collect()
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
                found.insert(id.clone(), answer.map(|v| rows(&v)));
                false
            }
        });
        self.found.retain(|id, _| offered(id));
    }

    pub fn busy(&self) -> bool {
        !self.asked.is_empty()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, editor: &Editor, calls: &mut Vec<ActionCall>) {
        let mut close = None;
        for o in &self.offers {
            let id = &o.spec.id;
            let asked = self.asked.contains_key(id);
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
            match self.found.get(id) {
                None => {}
                Some(_) if asked => {}
                Some(Err(why)) => {
                    crate::ui::notice_raw(ui, crate::ui::Status::Warning, &tr_msg(why));
                }
                Some(Ok(rows)) if rows.is_empty() => {
                    ui.label(crate::theme::hint(tr("Nothing found in the area.")));
                }
                Some(Ok(rows)) => {
                    let open = crate::theme::collapsible_with(ui, &format!("issues.found.{id}"), &o.spec.name, Some(rows.len()), true, |ui| {
                        if crate::theme::icon_button(ui, "x").on_hover_text(tr("Clear the list")).clicked() {
                            close = Some(id.clone());
                        }
                    });
                    if open {
                        list(ui, id, rows, editor, calls);
                    }
                }
            }
        }
        if let Some(id) = close {
            self.found.remove(&id);
        }
        if !self.offers.is_empty() {
            ui.add_space(crate::theme::space::S);
        }
    }
}

const ROW: f32 = 38.0;

fn list(ui: &mut egui::Ui, id: &str, rows: &[Row], editor: &Editor, calls: &mut Vec<ActionCall>) {
    let most = (ui.available_height() / 2.0).max(4.0 * ROW);
    crate::ui::Scroll::vertical().id_salt(id).max_height(most).auto_shrink([false, true]).show_rows(ui, ROW, rows.len(), |ui, shown| {
        for row in &rows[shown] {
            let link_w = if row.link.is_some() { crate::theme::ROW } else { 0.0 };
            let (rect, resp) = crate::theme::row_sized(ui, Vec2::new(ui.available_width(), ROW), false, true);
            let (icon, color) = crate::theme::severity(ui, row.severity);
            let painter = ui.painter_at(rect);
            painter.text(rect.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, icons::icon(icon), egui::FontId::proportional(crate::theme::size::ROW_ICON), color);
            let width = rect.width() - 32.0 - link_w;
            let line = |text: String, size: f32, color: Color32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let (ink, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
            let under = [row.ids.join(", "), row.detail.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let title = line(row.title.clone(), crate::theme::size::BODY, ink);
            let y = rect.top() + 3.0;
            let below = y + 1.0 + title.size().y;
            painter.galley(egui::pos2(rect.left() + 28.0, y), title, ink);
            painter.galley(egui::pos2(rect.left() + 28.0, below), line(under.clone(), crate::theme::size::SMALL, weak), weak);
            let mut opened = false;
            if let Some(link) = &row.link {
                let b = egui::Rect::from_min_size(egui::pos2(rect.right() - link_w, rect.center().y - 11.0), Vec2::new(link_w - 2.0, 22.0));
                if ui.put(b, egui::Button::new(egui::RichText::new(icons::icon("external-link")).weak()).frame(false)).on_hover_text(link).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                    opened = true;
                }
            }
            let mut tip = format!("{}\n{under}", row.title);
            if row.at.is_none() && !row.ids.iter().any(|id| is_open(editor, id)) {
                tip = format!("{tip}\n{}", tr("It isn't in the data you have open."));
            }
            let resp = resp.on_hover_text(tip);
            if resp.clicked() && !opened {
                go_to(row, editor, calls);
            }
        }
    });
}

fn is_open(editor: &Editor, id: &str) -> bool {
    editor.layer().is_some_and(|l| id.parse().ok().and_then(|id| l.ds.find_live(id)).is_some())
}

fn go_to(row: &Row, editor: &Editor, calls: &mut Vec<ActionCall>) {
    let mut points: Vec<[f64; 2]> = row.at.into_iter().collect();
    if let Some(l) = editor.layer() {
        let live: Vec<_> = row.ids.iter().filter_map(|id| l.ds.find_live(id.parse().ok()?)).collect();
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

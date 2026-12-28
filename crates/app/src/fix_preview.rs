use eframe::egui;
use mapache_core::{Command, Prim};
use mapache_editor::changes::{self, Change, What};
use mapache_editor::{ActionCall, Editor};
use serde_json::Value;

use crate::i18n::{tr, tr_msg, trf, trn};

const MOST_LINES: usize = 8;
const MOST_TAGS: usize = 8;

enum Said {
    Changes(Vec<String>, usize),
    Refused(String),
    Nothing,
}

#[derive(Default)]
pub struct FixPreview {
    fix: Option<(ActionCall, Vec<Prim>)>,
    said: Option<Said>,
    asked: bool,
    was_asked: bool,
}

impl FixPreview {
    pub fn offer(&mut self, r: egui::Response, label: &str, action: &str, params: &Value, objects: &[Prim]) -> egui::Response {
        let hook = !self.asked && std::env::var("MAPACHE_FIX_HOVER").is_ok_and(|l| l == label);
        if r.hovered() || hook {
            self.asked = true;
            if self.fix.as_ref().is_none_or(|(c, of)| c.action != action || of != objects || c.params != *params) {
                (self.fix, self.said) = (Some((ActionCall::new(action, params.clone()), objects.to_vec())), None);
            }
        }
        let show = |ui: &mut egui::Ui| {
            ui.set_max_width(crate::theme::ROW * 12.0);
            ui.label(label);
            match &self.said {
                None | Some(Said::Nothing) => {}
                Some(Said::Refused(why)) => {
                    crate::ui::notice_raw(ui, crate::ui::Status::Warning, &tr_msg(why));
                }
                Some(Said::Changes(lines, more)) => {
                    for line in lines {
                        ui.label(crate::theme::hint(line));
                    }
                    if *more > 0 {
                        ui.label(crate::theme::hint(trn("and {n} more", "and {n} more", *more)));
                    }
                }
            }
        };
        if hook {
            egui::Tooltip::always_open(r.ctx.clone(), r.layer_id, r.id.with("pointed"), r.rect).show(show);
            return r;
        }
        r.on_hover_ui(show)
    }

    pub fn take_asked(&mut self) -> bool {
        self.was_asked = std::mem::take(&mut self.asked);
        if !self.was_asked {
            (self.fix, self.said) = (None, None);
        }
        self.was_asked
    }

    pub fn is_said(&self) -> bool {
        self.said.is_some()
    }

    pub fn work_out(&mut self, editor: &mut Editor) -> Option<Result<Command, String>> {
        let (call, objects) = self.fix.as_ref()?;
        let done = editor.preview_fix(call, objects);
        self.said = Some(match &done {
            None => Said::Nothing,
            Some(Err(why)) => Said::Refused(why.clone()),
            Some(Ok((_, changes))) => {
                let (lines, more) = lines(changes);
                Said::Changes(lines, more)
            }
        });
        Some(done?.map(|(command, _)| command))
    }

    pub fn is_changing(&self) -> bool {
        self.asked != self.was_asked || (self.asked && self.said.is_none())
    }
}

fn lines(all: &[Change]) -> (Vec<String>, usize) {
    if all.is_empty() {
        return (vec![tr("It would change nothing").to_string()], 0);
    }
    let several = changes::objects(all) > 1;
    (all.iter().take(MOST_LINES).map(|c| line(c, several)).collect(), all.len().saturating_sub(MOST_LINES))
}

fn line(c: &Change, several: bool) -> String {
    let text = match &c.what {
        What::Made { tags, area } => {
            let new = match c.object {
                Prim::Node(_) => tr("New point"),
                Prim::Way(_) if *area => tr("New area"),
                Prim::Way(_) => tr("New line"),
                Prim::Relation(_) => tr("New relation"),
            };
            let tags = tags.iter().map(|(k, v)| format!("{k}={v}"));
            let rest = (tags.len() > MOST_TAGS).then(|| "…".to_string());
            return std::iter::once(new.to_string()).chain(tags.take(MOST_TAGS)).chain(rest).collect::<Vec<_>>().join(", ");
        }
        What::Deleted => tr("Deleted").to_string(),
        What::Moved => tr("Moved").to_string(),
        What::Points => tr("Goes through other points").to_string(),
        What::Order => tr("Its members in another order").to_string(),
        What::Tag { key, was: Some(was), now: Some(now) } => format!("{key}: {was} → {now}"),
        What::Tag { key, was: None, now } => trf("Added {tag}", &[("tag", &format!("{key}={}", now.as_deref().unwrap_or_default()))]),
        What::Tag { key, was: Some(was), now: None } => trf("Removed {tag}", &[("tag", &format!("{key}={was}"))]),
        What::Member { id, was, now } => {
            let role = |r: &str| if r.is_empty() { tr("no role").to_string() } else { r.to_string() };
            match (was, now) {
                (Some(was), Some(now)) => trf("Member {id}: {was} → {now}", &[("id", id), ("was", &role(was)), ("now", &role(now))]),
                (None, Some(now)) if !now.is_empty() => trf("Member {id} added as {role}", &[("id", id), ("role", now)]),
                (None, _) => trf("Member {id} added", &[("id", id)]),
                (Some(_), None) => trf("Member {id} removed", &[("id", id)]),
            }
        }
    };
    if several { format!("{} · {text}", c.id) } else { text }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn said(e: &mut Editor, edits: Value) -> (Vec<String>, usize) {
        lines(&e.preview_fix(&ActionCall::new("edit.apply", json!({ "edits": edits })), &[]).unwrap().unwrap().1)
    }

    #[test]
    fn a_fix_says_what_it_changes() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.way", json!({ "nodes": [[0.0, 0.0], [0.0, 0.001]], "tags": { "highway": "path", "ref": "7" } })).unwrap();
        let line = e.layer().unwrap().ds.id_strings(e.selection().iter().copied()).remove(0);
        assert_eq!(said(&mut e, json!([{ "id": line, "tags": { "highway": "track", "name": "X", "ref": null } }])), (vec!["highway: path → track".into(), "Removed ref=7".into(), "Added name=X".into()], 0));
        let bench = json!({ "id": "new:1", "lat": 1, "lon": 1, "tags": { "amenity": "bench" } });
        assert_eq!(said(&mut e, json!([{ "id": line, "tags": { "ref": null } }, bench])).0, ["New point, amenity=bench".to_string(), format!("{line} · Removed ref=7")]);
        assert_eq!(said(&mut e, json!([{ "id": line, "tags": { "ref": "7" } }])).0, ["It would change nothing"]);
        let many: Vec<Value> = (0..20).map(|i| json!({ "id": format!("new:{i}"), "lat": 1, "lon": i })).collect();
        let (lines, more) = said(&mut e, json!(many));
        assert_eq!((lines.len(), more), (MOST_LINES, 20 - MOST_LINES));
    }

    #[test]
    fn a_fix_is_worked_out_when_it_is_pointed_at() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.node", json!({ "lat": 0.0, "lon": 0.0, "tags": { "name": "A" } })).unwrap();
        let point = e.selection().to_vec();
        e.run_id("selection.clear", json!({})).unwrap();
        let mut p = FixPreview::default();
        let fixes = [("edit.set_tags", json!({ "tags": { "name": "B" } })), ("edit.set_tags", json!({ "tags": { "name": "C" } })), ("tool.delete", json!(null)), (mapache_validator::CHOOSE_TYPE, json!(null))];
        let frame = |p: &mut FixPreview, at: [f32; 2]| {
            let input = egui::RawInput { events: vec![egui::Event::PointerMoved(at.into())], screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(400.0))), ..Default::default() };
            ctx.run_ui(input, |ui| {
                for (n, (action, params)) in fixes.iter().enumerate() {
                    let r = ui.put(egui::Rect::from_min_size([10.0, 10.0 + 50.0 * n as f32].into(), egui::Vec2::new(80.0, 30.0)), egui::Button::new("Fix"));
                    p.offer(r, "Fix it", action, params, &point);
                }
            })
            .textures_delta
            .clear();
        };
        frame(&mut p, [20.0, 20.0]);
        for (y, says) in [(20.0, Some("name: A → B")), (70.0, Some("name: A → C")), (120.0, Some("Deleted")), (170.0, None)] {
            frame(&mut p, [20.0, y]);
            assert!(p.is_changing() && p.take_asked() && !p.is_said(), "another one, at {y}");
            assert_eq!(p.work_out(&mut e).is_some(), says.is_some(), "at {y}");
            match (&p.said, says) {
                (Some(Said::Changes(lines, 0)), Some(says)) => assert_eq!(*lines, [says]),
                (Some(Said::Nothing), None) => {}
                _ => panic!("something else was said at {y}"),
            }
            frame(&mut p, [21.0, y]);
            assert!(!p.is_changing() && p.take_asked() && p.is_said(), "the same one, at {y}");
        }
        frame(&mut p, [300.0, 300.0]);
        assert!(p.is_changing() && !p.take_asked() && !p.is_said(), "none");
        assert!(e.selection().is_empty(), "nothing gets selected");
    }
}

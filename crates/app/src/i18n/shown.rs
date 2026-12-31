use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui::{self, LayerId, Shape};

use super::{fit, fixed, spell_keys, split, Part, KEY_SYMBOLS};

#[derive(Default)]
pub struct Finder {
    exact: HashMap<String, Vec<usize>>,
    capitals: HashMap<String, Vec<usize>>,
    templates: Vec<(usize, usize, Vec<Part>)>,
    sorted: bool,
    found: HashMap<String, Vec<usize>>,
}

const REMEMBERED: usize = 20_000;

impl Finder {
    pub fn add(&mut self, i: usize, form: &str) {
        if form.trim().is_empty() {
            return;
        }
        self.found.clear();
        let spelled = if cfg!(target_os = "macos") || !form.contains(KEY_SYMBOLS) { form.to_string() } else { spell_keys(form) };
        let mut parts = split(spelled.trim());
        if spelled.starts_with(char::is_whitespace) {
            parts.insert(0, Part::Value(String::new()));
        }
        if spelled.ends_with(char::is_whitespace) {
            parts.push(Part::Value(String::new()));
        }
        if parts.iter().any(|p| matches!(p, Part::Value(_))) {
            if parts.iter().any(|p| matches!(p, Part::Text(t) if t.chars().any(char::is_alphabetic))) {
                self.templates.push((fixed(&parts), i, parts));
                self.sorted = false;
            }
            return;
        }
        for (map, text) in [(&mut self.capitals, spelled.to_uppercase()), (&mut self.exact, spelled)] {
            let places = map.entry(text).or_default();
            if !places.contains(&i) {
                places.push(i);
            }
        }
    }

    pub fn find(&mut self, drawn: &str) -> &[usize] {
        if !self.sorted {
            self.templates.sort_by_key(|t| std::cmp::Reverse(t.0));
            self.sorted = true;
        }
        if !self.found.contains_key(drawn) {
            if self.found.len() >= REMEMBERED {
                self.found.clear();
            }
            let mut out = Vec::new();
            self.look(drawn, 3, &mut out);
            self.found.insert(drawn.to_string(), out);
        }
        &self.found[drawn]
    }

    fn look(&self, drawn: &str, depth: u8, out: &mut Vec<usize>) {
        let s = drawn.trim_matches(|c: char| c.is_whitespace() || is_icon(c));
        if !s.chars().any(char::is_alphabetic) {
            return;
        }
        if let Some(places) = self.exact.get(s).or_else(|| self.capitals.get(&s.to_uppercase())) {
            out.extend(places);
            return;
        }
        if depth == 0 {
            return;
        }
        let mut each = |parts: &mut dyn Iterator<Item = &str>| parts.for_each(|p| self.look(p, depth - 1, out));
        if s.contains(is_icon) {
            return each(&mut s.split(is_icon));
        }
        let fitting = |(_, _, parts): &&(usize, usize, Vec<Part>)| fit(parts, s).is_some_and(|v| v.iter().all(|(name, value)| can_be(name, value)));
        if let Some((most, i, parts)) = self.templates.iter().find(fitting) {
            each(&mut fit(parts, s).unwrap_or_default().into_iter().map(|(_, value)| value));
            out.push(*i);
            let same = self.templates.iter().skip_while(|t| t.0 > *most).take_while(|t| t.0 == *most);
            out.extend(same.filter(|t| t.1 != *i).filter(fitting).map(|t| t.1));
            return;
        }
        for joint in ["\n", " · "] {
            if s.contains(joint) {
                return each(&mut s.split(joint));
            }
        }
    }
}

fn can_be(name: &str, value: &str) -> bool {
    !value.contains('\n') && (name != "n" || (value.chars().any(|c| c.is_ascii_digit()) && !value.chars().any(char::is_alphabetic) && !value.contains('·')))
}

fn is_icon(c: char) -> bool {
    ('\u{e000}'..='\u{f8ff}').contains(&c)
}

#[derive(Default)]
struct Reader {
    asked: Option<LayerId>,
    drawn: Option<Vec<Arc<egui::Galley>>>,
}

pub fn read(ctx: &egui::Context, window: LayerId) -> Option<Vec<Arc<egui::Galley>>> {
    let reader = ctx.plugin_or_default::<Reader>();
    let mut reader = reader.lock();
    reader.asked = Some(window);
    reader.drawn.take()
}

impl egui::Plugin for Reader {
    fn debug_name(&self) -> &'static str {
        "texts on screen"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let Some(window) = self.asked.take() else {
            self.drawn = None;
            return;
        };
        let ctx = ui.ctx();
        let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
        layers.reverse();
        layers.extend([ui.layer_id(), LayerId::background()]);
        let mut done = HashSet::from([window]);
        let drawn = self.drawn.get_or_insert_default();
        ctx.graphics(|g| {
            for list in layers.into_iter().filter(|l| done.insert(*l)).filter_map(|l| g.get(l)) {
                for s in list.all_entries() {
                    galleys(&s.shape, s.clip_rect, drawn);
                }
            }
        });
    }
}

fn galleys(shape: &Shape, clip: egui::Rect, out: &mut Vec<Arc<egui::Galley>>) {
    match shape {
        Shape::Text(t) if clip.intersects(t.visual_bounding_rect()) => out.push(t.galley.clone()),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| galleys(s, clip, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: &[&str] = &["Layers", "Open file…", "{n} nodes", "{n} ways", "Lane {n} of {road}", "Residential road", " · from {file}", "Data", "data", "Road {name}", "Delete ⌘⌫"];

    fn found(drawn: &str) -> Vec<&'static str> {
        let mut f = Finder::default();
        for (i, t) in TEXTS.iter().enumerate() {
            f.add(i, t);
        }
        f.add(0, "Capas");
        f.find(drawn).iter().map(|&i| TEXTS[i]).collect()
    }

    #[test]
    fn found_as_they_are_drawn() {
        assert_eq!(found("Layers"), ["Layers"]);
        assert_eq!(found("Capas"), ["Layers"], "by its translation");
        assert_eq!(found("CAPAS"), ["Layers"], "a section's title");
        assert_eq!(found(&crate::icons::with("folder-open", "Open file…")), ["Open file…"]);
        assert_eq!(found(crate::i18n::tr("Delete ⌘⌫")), ["Delete ⌘⌫"]);
        assert_eq!(found("data"), ["data"], "as it is written, first");
        assert_eq!(found("DATA"), ["Data", "data"], "it can be either");
    }

    #[test]
    fn found_with_values_and_joined() {
        assert_eq!(found("3 nodes · 1,234 ways"), ["{n} nodes", "{n} ways"]);
        assert_eq!(found("Lane 2 of Residential road"), ["Residential road", "Lane {n} of {road}"], "a value too");
        assert_eq!(found("Capas · from a.osm"), ["Layers", " · from {file}"]);
        assert_eq!(found("Road A-1\nOpen file…"), ["Road {name}", "Open file…"], "one under the other");
    }

    #[test]
    fn what_the_user_wrote_is_not_a_text() {
        for drawn in ["", "42.35", "Calle Mayor", "several nodes", "highway=residential", "\u{e0fe}"] {
            assert!(found(drawn).is_empty(), "{drawn}: {:?}", found(drawn));
        }
    }

    #[test]
    fn every_text_is_found() {
        let texts: Vec<_> = crate::i18n::source("es").into_iter().filter(|e| !e.id.is_empty()).collect();
        let mut f = Finder::default();
        for (i, e) in texts.iter().enumerate() {
            for form in std::iter::once(&e.id).chain(&e.plural).chain(&e.strs) {
                f.add(i, form);
            }
        }
        let mut missed = Vec::new();
        for (i, e) in texts.iter().enumerate().filter(|(_, e)| !e.id.contains('{') && e.id.chars().any(char::is_alphabetic)) {
            for form in [&e.id, &e.strs[0]] {
                if !f.find(crate::i18n::spelled(form)).contains(&i) {
                    missed.push(form.clone());
                }
            }
        }
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn read_from_what_egui_draws() {
        let ctx = egui::Context::default();
        let window = LayerId::new(egui::Order::Middle, egui::Id::unique("asks"));
        let pass = |ask: bool| {
            let mut read = None;
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.label("on the panel");
                egui::Window::new("other").show(ui.ctx(), |ui| ui.label("in a window"));
                egui::Window::new("asks").id(egui::Id::unique("asks")).show(ui.ctx(), |ui| ui.label("its own"));
                if ask {
                    read = super::read(ui.ctx(), window);
                }
            });
            out.textures_delta.clear();
            read.map(|g| g.iter().map(|g| g.job.text.clone()).collect::<Vec<_>>())
        };
        for _ in 0..3 {
            pass(true);
        }
        let read = pass(true).unwrap();
        let at = |t: &str| read.iter().position(|r| r == t);
        assert!(at("in a window").unwrap() < at("on the panel").unwrap(), "{read:?}: what is over the rest, first");
        assert_eq!(at("its own"), None);
        pass(false);
        pass(false);
        assert!(pass(true).is_none(), "not read while nobody asks");
    }
}

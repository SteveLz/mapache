use eframe::egui;
use mapache_editor::config::ImagerySet;

use crate::i18n::{tr, trn};
use crate::imagery::Imagery;
use crate::session::{imagery_entries, imagery_values, ImageryEntry};

#[derive(Default)]
pub struct Sets {
    pub list: Vec<ImagerySet>,
    name: String,
    naming: Option<(usize, String, bool)>,
}

impl Sets {
    pub fn new(list: Vec<ImagerySet>) -> Sets {
        Sets { list, ..Default::default() }
    }

    pub fn save(&mut self, name: &str, layers: &[ImageryEntry]) -> usize {
        let i = self.named(name).unwrap_or_else(|| {
            self.list.push(ImagerySet { name: name.to_string(), layers: Vec::new(), start: false });
            self.list.len() - 1
        });
        self.list[i].layers = imagery_values(layers);
        i
    }

    fn named(&self, name: &str) -> Option<usize> {
        self.list.iter().position(|s| s.name == name)
    }

    pub fn start(&self) -> Option<usize> {
        self.list.iter().position(|s| s.start)
    }

    pub fn set_start(&mut self, which: Option<usize>) {
        for (i, s) in self.list.iter_mut().enumerate() {
            s.start = Some(i) == which;
        }
    }

    fn can_be_called(&self, i: usize, name: &str) -> bool {
        !name.is_empty() && self.named(name).is_none_or(|j| j == i)
    }

    fn end_naming(&mut self, keep: bool) -> bool {
        let Some((i, typed, _)) = self.naming.take() else { return false };
        let typed = typed.trim();
        if !keep || !self.can_be_called(i, typed) || self.list[i].name == typed {
            return false;
        }
        self.list[i].name = typed.to_string();
        true
    }

    fn naming_row(&mut self, ui: &mut egui::Ui) -> bool {
        let Some((i, typed, focus)) = &mut self.naming else { return false };
        let field = ui.add(crate::ui::TextEdit::singleline(typed).desired_width(f32::INFINITY));
        if std::mem::take(focus) {
            field.request_focus();
        }
        let (i, name) = (*i, typed.trim().to_string());
        if !name.is_empty() && !self.can_be_called(i, &name) {
            crate::ui::notice_small(ui, crate::ui::Status::Warning, tr("Another set has this name"));
        }
        field.lost_focus() && self.end_naming(!ui.input(|i| i.key_pressed(egui::Key::Escape)))
    }

    fn rows(&mut self, ui: &mut egui::Ui, shown: &[serde_json::Value]) -> (Option<usize>, bool) {
        let (mut using, mut clicked, mut changed) = (None, None, false);
        for i in 0..self.list.len() {
            if self.naming.as_ref().is_some_and(|n| n.0 == i) {
                changed |= self.naming_row(ui);
                continue;
            }
            let set = &self.list[i];
            let current = set.layers == shown;
            let actions: &[&str] = if current || shown.is_empty() { &["pencil", "trash-2"] } else { &["refresh-cw", "pencil", "trash-2"] };
            let (row, icons) = crate::ui::list_row_actions(ui, current, &set.name, &trn("{n} layer", "{n} layers", set.layers.len()), false, actions);
            for (icon, &action) in icons.into_iter().zip(actions) {
                let tip = match action {
                    "pencil" => tr("Rename"),
                    "trash-2" => tr("Delete this set"),
                    _ => tr("Update it with the layers shown now"),
                };
                if icon.on_hover_text(tip).clicked() {
                    clicked = Some((i, action));
                }
            }
            if row.on_hover_text(tr("Use these layers in place of the imagery shown now")).clicked() {
                using = Some(i);
            }
        }
        if let Some((i, action)) = clicked {
            changed |= self.end_naming(true);
            match action {
                "pencil" => self.naming = Some((i, self.list[i].name.clone(), true)),
                "trash-2" => {
                    self.list.remove(i);
                    changed = true;
                }
                _ => {
                    self.list[i].layers = shown.to_vec();
                    changed = true;
                }
            }
        }
        (using, changed)
    }

    fn save_row(&mut self, ui: &mut egui::Ui, shown: &[ImageryEntry]) -> bool {
        ui.horizontal(|ui| {
            let field = ui.add(crate::ui::TextEdit::singleline(&mut self.name).hint_text(tr("Save these layers as…")).desired_width(ui.available_width() - crate::theme::ROW * 4.0));
            let name = self.name.trim().to_string();
            let label = if self.named(&name).is_some() { tr("Replace") } else { tr("Save") };
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.add_enabled(!name.is_empty(), egui::Button::new(label)).clicked();
            let saved = !name.is_empty() && (clicked || enter);
            if saved {
                self.save(&name, shown);
                self.name.clear();
            }
            saved
        })
        .inner
    }
}

pub fn menu(ui: &mut egui::Ui, imagery: &mut Imagery) -> bool {
    let mut used = false;
    let any = !imagery.sets.list.is_empty() || !imagery.layers.is_empty();
    ui.add_enabled_ui(any, |ui| {
        let button = egui::Button::new(egui::RichText::new(crate::icons::icon("bookmark")).size(crate::theme::size::ROW_ICON)).frame(false);
        let menu = crate::ui::menu_with(ui, button, true, |ui| {
            ui.reset_style();
            ui.set_width(crate::ui::width::INPUT_LG);
            let shown = imagery.entries();
            let mut sets = std::mem::take(&mut imagery.sets);
            let (using, mut changed) = crate::ui::Scroll::vertical().max_height(280.0).show(ui, |ui| sets.rows(ui, &imagery_values(&shown))).inner;
            if !shown.is_empty() {
                if !sets.list.is_empty() {
                    ui.separator();
                }
                changed |= sets.save_row(ui, &shown);
            }
            if let Some(set) = using.and_then(|i| sets.list.get(i)) {
                imagery.show_only(&imagery_entries(&set.layers));
                used = true;
                ui.close();
            }
            imagery.sets = sets;
            imagery.settings_changed |= changed;
        });
        if menu.inner.is_none() {
            let keep = !ui.input(|i| i.key_pressed(egui::Key::Escape));
            imagery.settings_changed |= imagery.sets.end_naming(keep);
        }
        menu.response.on_hover_text(tr("Your sets of imagery layers"));
    });
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imagery_of(names: &[&str]) -> Imagery {
        let mut im = Imagery::new(egui::Context::default());
        for name in names {
            let c = mapache_editor::config::CustomImagery { name: name.to_string(), url: format!("https://{name}.example/{{z}}/{{x}}/{{y}}.png"), wms: false, max_zoom: 19, headers: Default::default() };
            im.add(std::sync::Arc::new(crate::imagery::Source::custom(&c)));
        }
        im
    }

    #[test]
    fn a_set_is_replaced_by_its_name() {
        let (france, spain) = (imagery_of(&["osm", "ortho"]).entries(), imagery_of(&["osm", "pnoa", "mtn"]).entries());
        let mut sets = Sets::default();
        assert_eq!((sets.save("France", &france), sets.save("Spain", &spain)), (0, 1));
        sets.set_start(Some(1));
        assert_eq!(sets.save("Spain", &france), 1);
        assert_eq!(sets.list.iter().map(|s| (s.name.as_str(), s.layers.len())).collect::<Vec<_>>(), [("France", 2), ("Spain", 2)]);
        assert!(!sets.can_be_called(1, "France") && !sets.can_be_called(1, "") && sets.can_be_called(1, "Spain") && sets.can_be_called(1, "España"));
        sets.list[1].name = "España".into();
        assert_eq!(sets.start(), Some(1));
        sets.set_start(None);
        assert_eq!(sets.start(), None);
    }

    #[test]
    fn renaming_a_set() {
        let mut sets = Sets::default();
        sets.save("France", &[]);
        sets.save("Spain", &[]);
        let mut rename = |to: &str, keep: bool| {
            sets.naming = Some((1, to.to_string(), false));
            (sets.end_naming(keep), sets.list[1].name.clone())
        };
        assert_eq!(rename(" España ", true), (true, "España".into()));
        for (to, keep) in [("France", true), ("  ", true), ("España", true), ("Portugal", false)] {
            assert_eq!(rename(to, keep), (false, "España".into()), "{to:?}");
        }
        assert!(!sets.end_naming(true), "none being renamed");
    }

    #[test]
    fn using_a_set_shows_only_it() {
        let mut sets = Sets::default();
        sets.save("Spain", &imagery_of(&["osm", "pnoa"]).entries());
        let kept: Vec<ImagerySet> = serde_json::from_str(&serde_json::to_string(&sets.list).unwrap()).unwrap();
        let mut im = imagery_of(&["other"]);
        im.show_only(&imagery_entries(&kept[0].layers));
        assert_eq!(im.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["osm", "pnoa"]);
        assert_eq!(imagery_values(&im.entries()), kept[0].layers, "shown as the current one");
    }
}

use std::collections::BTreeSet;

use eframe::egui;
use mapache_tools::{Category, ToolInfo};

use crate::i18n::{tr, tr_msg, trnf, Search};
use crate::icons;
use crate::theme::{size, space};

pub fn can_show(tool: &ToolInfo) -> bool {
    !matches!(tool.id, "move" | "purge") && tool.category != Category::Panel
}

pub fn page(ui: &mut egui::Ui, sections: &[(&'static str, Vec<ToolInfo>)], hidden: &BTreeSet<String>, search: &mut String) -> Option<BTreeSet<String>> {
    let mut now = hidden.clone();
    let listed: Vec<(&str, Vec<&ToolInfo>)> = sections.iter().map(|(title, list)| (*title, list.iter().filter(|t| can_show(t)).collect::<Vec<_>>())).filter(|(_, list)| !list.is_empty()).collect();
    let all: Vec<_> = listed.iter().flat_map(|(_, list)| list).collect();
    let shown = all.iter().filter(|t| !hidden.contains(t.id)).count();
    ui.horizontal(|ui| {
        ui.label(crate::theme::strong(tr("Tools"), size::TITLE));
        ui.label(crate::theme::hint(trnf("{on} of {n} shown", "{on} of {n} shown", all.len(), &[("on", &shown)])));
        crate::theme::info(ui, tr("Which tools the tool column and the radial menu can show, when they apply to what is selected. The others are still in the Tools menu and the command palette, and their shortcuts work."));
    });
    ui.add_space(space::M);
    ui.horizontal(|ui| {
        crate::ui::search_field(ui, search, tr("Search tools"), crate::ui::width::INPUT_MD);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!hidden.is_empty(), egui::Button::new(tr("Show all"))).clicked() {
                now.clear();
            }
        });
    });
    ui.add_space(space::S);
    let q = Search::new(search);
    let mut found = false;
    crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (title, list) in &listed {
            let rows: Vec<_> = list.iter().filter(|t| q.finds(tr(t.name)) || q.finds(t.name) || q.finds(tr(title))).collect();
            if rows.is_empty() {
                continue;
            }
            found = true;
            ui.add_space(space::M);
            let on = list.iter().filter(|t| !hidden.contains(t.id)).count();
            let mut every = on == list.len();
            let name = crate::theme::strong(tr(title), size::SECTION);
            if ui.add(egui::Checkbox::new(&mut every, name).indeterminate(on > 0 && on < list.len())).changed() {
                for t in list {
                    set_hidden(&mut now, t.id, !every);
                }
            }
            ui.indent(("tools", *title), |ui| {
                for t in rows {
                    let mut on = !hidden.contains(t.id);
                    if ui.checkbox(&mut on, icons::with(t.icon, tr(t.name))).on_hover_text(tr_msg(t.description)).changed() {
                        set_hidden(&mut now, t.id, !on);
                    }
                }
            });
        }
        if !found {
            ui.label(crate::theme::hint(tr("No tool is named so")));
        }
    });
    (now != *hidden).then_some(now)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Hide,
    Choose,
}

pub fn button_menu(button: &egui::Response) -> Option<Ask> {
    let mut ask = None;
    button.context_menu(|ui| {
        for (icon, name, what) in [("eye-off", tr("Hide this tool"), Ask::Hide), ("wrench", tr("Choose tools…"), Ask::Choose)] {
            if ui.button(icons::with(icon, name)).clicked() {
                ask = Some(what);
                ui.close();
            }
        }
    });
    ask
}

pub fn set_hidden(hidden: &mut BTreeSet<String>, id: &str, hide: bool) {
    if hide {
        hidden.insert(id.to_string());
    } else {
        hidden.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Page {
        ctx: egui::Context,
        editor: mapache_editor::Editor,
        hidden: BTreeSet<String>,
        search: String,
    }

    impl Page {
        fn new() -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut editor = mapache_editor::Editor::new();
            editor.add_module(Box::new(mapache_mod_sidewalks::Sidewalks), true);
            Page { ctx, editor, hidden: BTreeSet::new(), search: String::new() }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 3000.0))), ..Default::default() };
            let mut changed = None;
            let mut out = self.ctx.run_ui(input, |ui| changed = page(ui, self.editor.tool_sections(), &self.hidden, &mut self.search));
            out.textures_delta.clear();
            if let Some(h) = changed {
                self.hidden = h;
            }
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None }).collect()
        }

        fn press(&mut self, name: &str) {
            self.frame(vec![]);
            let at = self.frame(vec![]).into_iter().find(|(t, _)| t.ends_with(name)).unwrap_or_else(|| panic!("no {name}")).1;
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
        }

        fn hides(&self, id: &str) -> bool {
            self.hidden.contains(id)
        }
    }

    #[test]
    fn one_tool_its_group_and_all_again() {
        let mut p = Page::new();
        p.press("Rotate");
        assert_eq!(p.hidden, BTreeSet::from(["rotate".to_string()]));
        p.press("Transform");
        assert!(p.hidden.is_empty());
        p.press("Transform");
        assert!(p.hides("rotate") && p.hides("scale") && !p.hides("split_way"));
        p.press("Show all");
        assert!(p.hidden.is_empty());
    }

    #[test]
    fn the_search_leaves_the_tools_named_so() {
        let mut p = Page::new();
        p.search = "split way".into();
        p.frame(vec![]);
        let texts: Vec<String> = p.frame(vec![]).into_iter().map(|(t, _)| t).collect();
        assert!(texts.iter().any(|t| t.ends_with("Split way")) && !texts.iter().any(|t| t.ends_with("Rotate")), "{texts:?}");
    }

    #[test]
    fn only_tools_that_can_show_are_listed() {
        let mut p = Page::new();
        p.frame(vec![]);
        let texts: Vec<String> = p.frame(vec![]).into_iter().map(|(t, _)| t).collect();
        assert!(!texts.iter().any(|t| t.ends_with(" Purge") || t.ends_with(" Move")));
        assert!(texts.iter().any(|t| t.ends_with("Delete")));
    }

    #[test]
    fn what_is_hidden_outlives_its_module() {
        let mut p = Page::new();
        let (module, tool) = {
            let m = p.editor.modules().find(|(m, _)| m.id == "sidewalks").unwrap().0;
            let (_, list) = p.editor.tool_sections().iter().find(|(t, _)| *t == m.name).expect("its tools");
            (m.id, list.iter().find(|t| can_show(t)).unwrap().id)
        };
        set_hidden(&mut p.hidden, tool, true);
        p.editor.set_module_enabled(module, false).unwrap();
        p.press("Rotate");
        assert!(p.hides(tool) && p.hides("rotate"));
        p.editor.set_module_enabled(module, true).unwrap();
        assert!(p.hides(tool));
    }
}

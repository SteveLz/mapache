use eframe::egui;

use crate::i18n::{tr, tr_msg, trf};
use crate::icons;
use crate::theme::space;

#[derive(Default)]
pub struct ReferenceAddress {
    open: bool,
    text: String,
    focus: bool,
    asked: Option<String>,
    failed: Option<String>,
}

impl ReferenceAddress {
    pub fn show(&mut self) {
        *self = ReferenceAddress { open: true, focus: true, ..Default::default() };
    }

    pub fn download_failed(&mut self, url: &str, why: &str) {
        if self.asked.as_deref() == Some(url) {
            *self = ReferenceAddress { open: true, focus: true, text: url.to_string(), failed: Some(why.to_string()), asked: None };
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> Option<String> {
        if !self.open {
            return None;
        }
        let (mut open, mut go, mut cancel) = (true, false, false);
        crate::theme::window(ctx, "map", tr("Reference layer from an address"), egui::Id::unique("reference_address_window")).open(&mut open).collapsible(false).default_width(520.0).min_width(crate::ui::width::MODAL_SM).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Address of the file"));
                crate::theme::info(ui, tr("A GPX, GeoJSON, KML, KMZ or OSM file on the web, that opens without signing in. It is only to look at. Copy its data to OSM only if its license allows it."));
            });
            ui.add_space(space::S);
            let r = ui.add(crate::ui::TextEdit::singleline(&mut self.text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).hint_text("https://example.org/route.gpx"));
            crate::ui::focus_once(&r, &mut self.focus);
            if r.changed() {
                self.failed = None;
            }
            let url = self.text.trim();
            let ok = mapache_io::url::is_web(url);
            if let Some(why) = &self.failed {
                ui.add_space(space::S);
                crate::ui::notice(ui, crate::ui::Status::Warning, &trf("Couldn't open it: {why}", &[("why", &tr_msg(why))]));
            } else if !url.is_empty() && !ok && !"https://".starts_with(url) {
                ui.add_space(space::S);
                crate::ui::notice_small(ui, crate::ui::Status::Warning, tr("The address starts with https://"));
            }
            ui.add_space(space::L);
            let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            cancel = crate::theme::dialog_buttons(ui, |ui| ui.button(tr("Cancel")).clicked(), |ui| go = crate::ui::primary_button_if(ui, ok, icons::with("cloud-download", tr("Open"))).clicked() || (ok && entered));
        });
        self.open = open && !cancel && !go;
        if go {
            self.asked = Some(self.text.trim().to_string());
        }
        self.asked.clone().filter(|_| go)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(win: &mut ReferenceAddress, text: &str) -> Option<String> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let frame = |win: &mut ReferenceAddress, events: Vec<egui::Event>| {
            let mut asked = None;
            let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
            ctx.run_ui(input, |ui| asked = win.ui(ui.ctx())).textures_delta.clear();
            asked
        };
        frame(win, vec![]);
        frame(win, vec![]);
        frame(win, vec![egui::Event::Text(text.into())]);
        let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        frame(win, vec![key(true), key(false)])
    }

    #[test]
    fn asks_for_an_address_and_comes_back_if_it_fails() {
        let mut win = ReferenceAddress::default();
        win.show();
        assert_eq!(enter(&mut win, "/tmp/route.gpx"), None, "not on the web");
        assert!(win.open);

        win.show();
        let url = "https://example.org/route.gpx";
        assert_eq!(enter(&mut win, &format!(" {url} ")).as_deref(), Some(url));
        assert!(!win.open, "out of the way while it comes");

        win.download_failed("https://example.org/of-a-session.gpx", "the file is empty");
        assert!(!win.open, "not asked for here");
        win.download_failed(url, "the file is empty");
        assert!(win.open && win.text == url && win.failed.is_some());
        win.show();
        assert!(win.text.is_empty() && win.failed.is_none(), "opened anew, blank");
    }
}

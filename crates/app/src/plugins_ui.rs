use eframe::egui;
use mapache_plugins::{Candidate, Entry, Level, Manifest, Plugins, State};

use crate::i18n::{tr, tr_msg, trf, trn};
use crate::icons;
use crate::ui::Status;

pub enum Out {
    Choose,
    Accept,
    Refuse,
    SetOn(String, bool),
    SetFollow(String, bool),
    Remove(String),
}

fn text<'a>(t: &'a mapache_packs::pack::Text, or: &'a str) -> &'a str {
    t.get(crate::i18n::current()).unwrap_or(or)
}

pub fn page(ui: &mut egui::Ui, plugins: &Plugins, asked: Option<&Candidate>, said: Option<&str>, removing: &mut Option<String>, out: &mut Vec<Out>) {
    use crate::theme::{hint, info, size, space, strong};
    let all = plugins.entries();
    ui.horizontal(|ui| {
        ui.label(strong(tr("Plugins"), size::TITLE));
        let on = all.iter().filter(|e| matches!(&e.state, State::On(p) if !p.failed())).count();
        if !all.is_empty() {
            ui.label(hint(crate::i18n::trnf("{on} of {n} on", "{on} of {n} on", all.len(), &[("on", &on)])));
        }
        info(ui, tr("Tools and checks made by other people, outside Mapache. A plugin works on the data you have open and proposes edits, which you can undo. It can't open your files or upload, and only connects to the sites it names when you add it."));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::theme::warning_pill(ui, tr("Experimental")).on_hover_text(tr("Plugins made now may stop working in a later version of Mapache."));
        });
    });
    ui.add_space(space::M);
    if ui.add_enabled(asked.is_none(), egui::Button::new(icons::with("folder-plus", tr("Add from a folder…")))).clicked() {
        out.push(Out::Choose);
    }
    if let Some(why) = said.filter(|_| asked.is_none()) {
        ui.add_space(space::S);
        crate::ui::notice_raw(ui, Status::Warning, why);
    }
    if let Some(why) = plugins.problem() {
        ui.add_space(space::S);
        crate::ui::notice(ui, Status::Warning, why);
    }
    if let Some(c) = asked {
        ui.add_space(space::M);
        ask(ui, plugins, c.manifest(), out);
    }
    ui.add_space(space::M);
    if all.is_empty() && asked.is_none() {
        crate::ui::empty_state(ui, tr("No plugins yet."));
    }
    for e in all {
        ui.push_id((&e.accepted.id, e.trying), |ui| card(ui, e, removing, out));
        ui.add_space(space::S);
    }
}

fn about(m: &Manifest) -> String {
    format!("{} · {} · {}", m.version, m.author, m.licence)
}

fn ask(ui: &mut egui::Ui, plugins: &Plugins, m: &Manifest, out: &mut Vec<Out>) {
    use crate::theme::{hint, size, space, strong};
    egui::Frame::group(ui.style()).inner_margin(space::L).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(strong(trf("Add {plugin}?", &[("plugin", &text(&m.name, &m.id))]), size::SECTION));
        ui.label(hint(about(m)));
        ui.add(egui::Label::new(text(&m.description, "")).wrap());
        if let Some(page) = m.homepage.as_deref().filter(|p| p.starts_with("https://")) {
            crate::theme::web_link(ui, page, page);
        }
        ui.add_space(space::S);
        if !m.tools.is_empty() || !m.checks.is_empty() {
            ui.label(icons::with("check", tr("It can read the data you have open, and propose edits you can undo.")));
        }
        for s in &m.network {
            ui.add(egui::Label::new(icons::with("globe", &trf("It can connect to {site}, {reason}.", &[("site", &s.host), ("reason", &text(&s.reason, ""))]))).wrap());
        }
        if m.network.is_empty() {
            ui.label(icons::with("x", tr("It can't open your files, use the network or upload.")));
        } else {
            ui.add(egui::Label::new(hint(tr("Only when you run one of its actions. The site gets the area you are looking at, your language and your network address, and none of the data you have open."))).wrap());
            ui.label(icons::with("x", tr("It can't open your files, upload or connect to anything else.")));
        }
        if let Some(now) = plugins.entries().iter().find(|e| e.accepted.id == m.id && !e.trying).and_then(|e| e.manifest.as_ref()) {
            ui.label(icons::with("refresh-cw", &trf("It takes the place of version {version}, which you have.", &[("version", &now.version)])));
        }
        ui.add_space(space::S);
        crate::ui::notice_raw(ui, Status::Warning, tr("Nobody has reviewed it."));
        match crate::ui::inline_confirm(ui, tr("Add plugins only from people you trust, and check what they do before uploading."), tr("Add and turn on"), true, false) {
            Some(true) => out.push(Out::Accept),
            Some(false) => out.push(Out::Refuse),
            None => {}
        }
    });
}

fn card(ui: &mut egui::Ui, e: &Entry, removing: &mut Option<String>, out: &mut Vec<Out>) {
    use crate::theme::{hint, info, size, strong};
    let id = &e.accepted.id;
    let (running, plugin) = match &e.state {
        State::On(p) => (!p.failed(), Some(p)),
        _ => (false, None),
    };
    crate::theme::toggle_card(ui, running).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let name = strong(e.manifest.as_ref().map_or(id.as_str(), |m| text(&m.name, id)), size::SECTION);
            let mut on = running;
            let changeable = !e.trying && !matches!(e.state, State::Broken(_));
            if ui.add_enabled(changeable, egui::Checkbox::new(&mut on, if running { name } else { name.weak() })).changed() {
                out.push(Out::SetOn(id.clone(), on));
            }
            if let Some(m) = &e.manifest {
                info(ui, text(&m.description, ""));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if e.trying {
                    crate::theme::pill(ui, tr("Being tried")).on_hover_text(e.accepted.source.display().to_string());
                } else if crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Remove this plugin")).clicked() {
                    *removing = Some(id.clone());
                }
            });
        });
        if let Some(m) = &e.manifest {
            ui.label(hint(about(m)));
            if !m.network.is_empty() {
                ui.label(hint(icons::with("globe", &trf("Connects to {sites}", &[("sites", &m.hosts().join(", "))]))));
            }
        }
        if removing.as_ref() == Some(id) && !e.trying {
            match crate::ui::inline_confirm(ui, tr("Remove it? What it edited stays."), tr("Remove"), true, true) {
                Some(true) => {
                    out.push(Out::Remove(id.clone()));
                    *removing = None;
                }
                Some(false) => *removing = None,
                None => {}
            }
        }
        if let State::Broken(why) = &e.state {
            crate::ui::notice(ui, Status::Warning, why);
        } else if plugin.is_some() && !running {
            crate::ui::notice_raw(ui, Status::Warning, tr("It failed several times in a row, so it was turned off. Its log says why."));
        }
        if let Some(why) = &e.reload_error {
            crate::ui::notice_raw(ui, Status::Warning, &trf("Its last change couldn't be loaded, so the plugin is as it was: {why}", &[("why", &tr_msg(why))]));
        }
        if !e.trying && !matches!(e.state, State::Broken(_)) {
            let mut follow = e.accepted.follow;
            ui.horizontal(|ui| {
                if ui.checkbox(&mut follow, tr("Load it again when its files change")).changed() {
                    out.push(Out::SetFollow(id.clone(), follow));
                }
                info(ui, tr("For whoever is writing it. Changes in the folder it was added from run without asking you again."));
            });
        }
        let log = plugin.map(|p| p.log()).unwrap_or_default();
        if !log.is_empty() {
            crate::ui::fold(ui, &format!("settings.plugin_log.{id}"), hint(trn("Log ({n} line)", "Log ({n} lines)", log.len())), |ui| {
                if ui.button(icons::with("copy", tr("Copy"))).clicked() {
                    ui.ctx().copy_text(log.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"));
                }
                for l in &log {
                    let ink = match l.level {
                        Level::Error => crate::theme::error(ui),
                        Level::Warning => crate::theme::warning(ui),
                        Level::Info => ui.visuals().weak_text_color(),
                    };
                    ui.add(egui::Label::new(egui::RichText::new(&l.text).monospace().size(size::SMALL).color(ink)).wrap());
                }
            });
        }
    });
}

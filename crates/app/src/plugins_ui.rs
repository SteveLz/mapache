use eframe::egui;
use mapache_plugins::{Address, Candidate, Entry, Level, Manifest, Plugins, Source, State};

use crate::i18n::{tr, tr_msg, trf, trn};
use crate::icons;
use crate::loader::Pending;
use crate::ui::Status;

pub enum Out {
    Choose,
    Download(String),
    Look(String, Address),
    Accept,
    Refuse,
    SetOn(String, bool),
    SetFollow(String, bool),
    Remove(String),
}

#[derive(Default)]
pub enum Adding {
    #[default]
    None,
    Coming(Coming),
    Asked(Box<Candidate>),
    Looked(String, Result<(), String>),
}

pub struct Coming {
    site: String,
    renews: Option<String>,
    work: Pending<Result<Candidate, String>>,
}

impl Adding {
    pub fn download(ctx: &egui::Context, address: Address, renews: Option<String>) -> Adding {
        let site = address.site().to_string();
        Adding::Coming(Coming { site, renews, work: Pending::spawn(ctx, move || Candidate::download(address, crate::i18n::current())) })
    }

    pub fn poll(&mut self, plugins: &Plugins) -> Result<(), String> {
        let Adding::Coming(c) = self else { return Ok(()) };
        let Some(came) = c.work.take() else { return Ok(()) };
        *self = match (c.renews.take(), came) {
            (Some(id), came) => match came.and_then(|new| Ok((plugins.differs(&id, &new)?, new))) {
                Ok((true, new)) => Adding::Asked(Box::new(new)),
                Ok((false, _)) => Adding::Looked(id, Ok(())),
                Err(why) => Adding::Looked(id, Err(why)),
            },
            (None, Ok(new)) => Adding::Asked(Box::new(new)),
            (None, Err(why)) => {
                *self = Adding::None;
                return Err(why);
            }
        };
        Ok(())
    }

    fn is_free(&self) -> bool {
        matches!(self, Adding::None | Adding::Looked(..))
    }
}

#[derive(Default)]
pub struct Page {
    address: Option<String>,
    removing: Option<String>,
    asking: bool,
}

fn text<'a>(t: &'a mapache_packs::pack::Text, or: &'a str) -> &'a str {
    t.get(crate::i18n::current()).unwrap_or(or)
}

pub fn page(ui: &mut egui::Ui, plugins: &Plugins, adding: &Adding, said: Option<&str>, state: &mut Page, out: &mut Vec<Out>) {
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
    let free = adding.is_free();
    ui.horizontal(|ui| {
        if ui.add_enabled(free, egui::Button::new(icons::with("folder-plus", tr("Add from a folder…")))).clicked() {
            state.address = None;
            out.push(Out::Choose);
        }
        if ui.add_enabled(free && state.address.is_none(), egui::Button::new(icons::with("globe", tr("Add from an address…")))).clicked() {
            state.address = Some(String::new());
        }
    });
    if let Adding::Asked(_) = adding {
        state.address = None;
    }
    if let Some(typed) = &mut state.address {
        ui.add_space(space::S);
        if !address(ui, typed, free, out) {
            state.address = None;
        }
    }
    if let Adding::Coming(c) = adding
        && c.renews.is_none()
    {
        ui.add_space(space::S);
        coming(ui, c, out);
    }
    if let Some(why) = said.filter(|_| free) {
        ui.add_space(space::S);
        crate::ui::notice_raw(ui, Status::Warning, why);
    }
    if let Some(why) = plugins.problem() {
        ui.add_space(space::S);
        crate::ui::notice(ui, Status::Warning, why);
    }
    if let Adding::Asked(c) = adding {
        ui.add_space(space::M);
        let question = ask(ui, plugins, c, out);
        if !state.asking {
            question.scroll_to_me(None);
        }
    }
    state.asking = matches!(adding, Adding::Asked(_));
    ui.add_space(space::M);
    if all.is_empty() && free {
        crate::ui::empty_state(ui, tr("No plugins yet."));
    }
    for e in all {
        ui.push_id((&e.accepted.id, e.trying), |ui| card(ui, e, adding, &mut state.removing, out));
        ui.add_space(space::S);
    }
}

fn coming(ui: &mut egui::Ui, c: &Coming, out: &mut Vec<Out>) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(trf("Downloading it from {site}…", &[("site", &c.site)]));
        if ui.button(tr("Cancel")).clicked() {
            out.push(Out::Refuse);
        }
    });
}

fn address(ui: &mut egui::Ui, typed: &mut String, free: bool, out: &mut Vec<Out>) -> bool {
    let mut open = true;
    ui.add_enabled_ui(free, |ui| {
        ui.label(tr("The address of its plugin.json, or its page on GitHub"));
        ui.horizontal(|ui| {
            let field = ui.add(crate::ui::TextEdit::singleline(typed).hint_text("https://github.com/…").desired_width(ui.available_width() * 0.6));
            if typed.is_empty() && ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !typed.trim().is_empty();
            if (ui.add_enabled(ready, egui::Button::new(tr("Download"))).clicked() || entered) && ready {
                out.push(Out::Download(typed.clone()));
            }
            open = !(free && ui.button(tr("Cancel")).clicked());
        });
    });
    open
}

fn about(m: &Manifest) -> String {
    format!("{} · {} · {}", m.version, m.author, m.licence)
}

fn ask(ui: &mut egui::Ui, plugins: &Plugins, c: &Candidate, out: &mut Vec<Out>) -> egui::Response {
    let m = c.manifest();
    let had = plugins.entries().iter().find(|e| e.accepted.id == m.id && !e.trying);
    let before = had.and_then(|e| e.manifest.as_ref());
    let reads_data = |m: &Manifest| !m.tools.is_empty() || !m.checks.is_empty();
    let can = |ui: &mut egui::Ui, icon: &str, what: &str, new: bool| {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::Label::new(icons::with(icon, what)).wrap());
            if new {
                crate::theme::warning_pill(ui, tr("New")).on_hover_text(tr("The version you have doesn't do this."));
            }
        });
    };
    let updates = had.filter(|e| e.accepted.source == *c.source());
    use crate::theme::{hint, size, space, strong};
    egui::Frame::group(ui.style()).inner_margin(space::L).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let name = text(&m.name, &m.id);
        let title = if updates.is_some() { trf("Update {plugin}?", &[("plugin", &name)]) } else { trf("Add {plugin}?", &[("plugin", &name)]) };
        ui.label(strong(title, size::SECTION));
        ui.label(hint(about(m)));
        ui.add(egui::Label::new(text(&m.description, "")).wrap());
        if let Some(page) = m.homepage.as_deref().filter(|p| p.starts_with("https://")) {
            crate::theme::web_link(ui, page, page);
        }
        if let Source::Address(a) = c.source() {
            ui.add(egui::Label::new(icons::with("download", &trf("Downloaded from {address}", &[("address", a)]))).wrap());
        }
        ui.add_space(space::S);
        if reads_data(m) {
            can(ui, "check", tr("It can read the data you have open, and propose edits you can undo."), before.is_some_and(|b| !reads_data(b)));
        }
        for s in &m.network {
            let new = before.is_some_and(|b| b.network.iter().all(|had| had.host != s.host));
            can(ui, "globe", &trf("It can connect to {site}, {reason}.", &[("site", &s.host), ("reason", &text(&s.reason, ""))]), new);
        }
        if m.network.is_empty() {
            ui.label(icons::with("x", tr("It can't open your files, use the network or upload.")));
        } else {
            ui.add(egui::Label::new(hint(tr("Only when you run one of its actions. The site gets the area you are looking at, your language and your network address, and none of the data you have open."))).wrap());
            ui.label(icons::with("x", tr("It can't open your files, upload or connect to anything else.")));
        }
        if let Some(now) = before {
            let what = if now.version == m.version { tr("It takes the place of the one you have: the same version by its number, with other files.").to_string() } else { trf("It takes the place of version {version}, which you have.", &[("version", &now.version)]) };
            ui.add(egui::Label::new(icons::with("refresh-cw", &what)).wrap());
        }
        ui.add_space(space::S);
        crate::ui::notice_raw(ui, Status::Warning, tr("Nobody has reviewed it."));
        let yes = match updates {
            Some(e) if matches!(e.state, State::On(_)) => tr("Update"),
            Some(_) => tr("Update and turn on"),
            None => tr("Add and turn on"),
        };
        match crate::ui::inline_confirm(ui, tr("Add plugins only from people you trust, and check what they do before uploading."), yes, true, false) {
            Some(true) => out.push(Out::Accept),
            Some(false) => out.push(Out::Refuse),
            None => {}
        }
    })
    .response
}

fn card(ui: &mut egui::Ui, e: &Entry, adding: &Adding, removing: &mut Option<String>, out: &mut Vec<Out>) {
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
                    crate::theme::pill(ui, tr("Being tried")).on_hover_text(e.accepted.source.to_string());
                } else if crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Remove this plugin")).clicked() {
                    *removing = Some(id.clone());
                }
            });
        });
        if let Some(m) = &e.manifest {
            ui.label(hint(about(m)));
            if let Source::Address(a) = &e.accepted.source {
                let (address, short) = (a.to_string(), a.to_string().replacen("https://", "", 1));
                let line = egui::Label::new(hint(icons::with("download", &short))).truncate().show_tooltip_when_elided(false);
                ui.add(line).on_hover_text(trf("Downloaded from {address}", &[("address", &address)]));
            }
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
        } else if let Some(off) = plugin.map(|p| p.stopped()).filter(|off| !off.is_empty()) {
            crate::ui::notice_raw(ui, Status::Warning, &trf("Turned off, as it failed several times in a row: {what}", &[("what", &off.join(", "))]));
            if !e.trying && ui.button(tr("Turn on again")).on_hover_text(tr("Its log says why it failed.")).clicked() {
                out.push(Out::SetOn(id.clone(), true));
            }
        }
        if let Some(why) = &e.reload_error {
            crate::ui::notice_raw(ui, Status::Warning, &trf("Its last change couldn't be loaded, so the plugin is as it was: {why}", &[("why", &tr_msg(why))]));
        }
        if let (Source::Address(address), false) = (&e.accepted.source, e.trying) {
            match adding {
                Adding::Coming(c) if c.renews.as_ref() == Some(id) => coming(ui, c, out),
                _ => {
                    if ui.add_enabled(adding.is_free(), egui::Button::new(icons::with("refresh-cw", tr("Look for a new version")))).on_hover_text(tr("At the address it was downloaded from. You are asked before it takes the place of this one.")).clicked() {
                        out.push(Out::Look(id.clone(), address.clone()));
                    }
                }
            }
            match adding {
                Adding::Looked(of, Ok(())) if of == id => {
                    ui.label(hint(icons::with("check", tr("There is nothing new at its address."))));
                }
                Adding::Looked(of, Err(why)) if of == id => {
                    crate::ui::notice_raw(ui, Status::Warning, &trf("A new version can't be added: {why}", &[("why", &tr_msg(why))]));
                }
                _ => {}
            }
        }
        if !e.trying && !matches!(e.state, State::Broken(_)) && matches!(e.accepted.source, Source::Folder(_)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};

    fn none() -> Plugins {
        Plugins::start(&mut mapache_editor::Editor::new(), None, None)
    }

    fn example() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples/street-names")
    }

    struct Drawn {
        ctx: egui::Context,
        page: Page,
        plugins: Plugins,
    }

    impl Drawn {
        fn new() -> Drawn {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            Drawn { ctx, page: Page::default(), plugins: none() }
        }

        fn frame(&mut self, adding: &Adding, events: Vec<Event>) -> (Vec<Out>, Vec<(String, Pos2)>) {
            let mut out = Vec::new();
            let input = RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 600.0))), ..Default::default() };
            let mut drawn = self.ctx.run_ui(input, |ui| page(ui, &self.plugins, adding, None, &mut self.page, &mut out));
            drawn.textures_delta.clear();
            let texts = drawn.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None });
            (out, texts.collect())
        }

        fn click(&mut self, adding: &Adding, text: &str) -> Vec<Out> {
            let (_, texts) = self.frame(adding, Vec::new());
            let exact = texts.iter().find(|(t, _)| t == text);
            let pos = exact.or_else(|| texts.iter().find(|(t, _)| t.contains(text))).unwrap_or_else(|| panic!("no {text} in {texts:?}")).1;
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(adding, vec![Event::PointerMoved(pos)]);
            self.frame(adding, vec![button(true)]);
            let (out, _) = self.frame(adding, vec![button(false)]);
            self.frame(adding, vec![Event::PointerMoved(pos2(690.0, 590.0))]);
            out
        }
    }

    #[test]
    fn an_address_is_typed_and_waited_for() {
        let mut d = Drawn::new();
        assert!(d.click(&Adding::None, "Add from an address").is_empty());
        assert_eq!(d.page.address.as_deref(), Some(""));
        let enter = || Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        assert!(d.click(&Adding::None, "Download").is_empty());
        d.frame(&Adding::None, vec![Event::Text("github.com/ana/trees".into())]);
        assert_eq!(d.page.address.as_deref(), Some("github.com/ana/trees"));
        assert!(matches!(&d.frame(&Adding::None, vec![enter()]).0[..], [Out::Download(a)] if a == "github.com/ana/trees"));
        assert!(matches!(&d.click(&Adding::None, "Download")[..], [Out::Download(_)]));
        let (_answer, work) = std::sync::mpsc::channel();
        let coming = Adding::Coming(Coming { site: "example.org".into(), renews: None, work: work.into() });
        assert!(d.click(&coming, "Add from a folder").is_empty() && d.click(&coming, "Add from an address").is_empty());
        assert!(d.frame(&coming, Vec::new()).1.iter().any(|(t, _)| t == "Downloading it from example.org…"));
        assert!(matches!(d.click(&coming, "Cancel")[..], [Out::Refuse]));
        assert!(d.page.address.is_some() && d.click(&Adding::None, "Cancel").is_empty());
        assert!(d.page.address.is_none());
    }

    #[test]
    fn what_came_is_asked_about_once() {
        let of = |answer: Option<Result<Candidate, String>>| {
            let (tx, work) = std::sync::mpsc::channel();
            if let Some(a) = answer {
                tx.send(a).unwrap();
            }
            (Adding::Coming(Coming { site: String::new(), renews: None, work: work.into() }), tx)
        };
        let (mut waiting, _open) = of(None);
        assert!(waiting.poll(&none()).is_ok() && matches!(waiting, Adding::Coming(_)));
        let (mut failed, _open) = of(Some(Err("why".into())));
        assert_eq!(failed.poll(&none()), Err("why".into()));
        assert!(matches!(failed, Adding::None) && failed.poll(&none()).is_ok());
        let (mut came, _open) = of(Some(Candidate::read(&example(), "en")));
        assert!(came.poll(&none()).is_ok() && matches!(came, Adding::Asked(_)));
        let mut d = Drawn::new();
        d.page.address = Some("typed".into());
        assert!(matches!(d.click(&came, "Add and turn on")[..], [Out::Accept]));
        assert!(d.page.address.is_none());
    }
    #[test]
    fn a_new_version_is_looked_for_and_says_what_is_new() {
        let dir = std::env::temp_dir().join(format!("mapache-plugins-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, folder) = (dir.join("plugins"), dir.join("source"));
        std::fs::create_dir_all(&folder).unwrap();
        for f in ["plugin.json", "plugin.js"] {
            std::fs::copy(example().join(f), folder.join(f)).unwrap();
        }
        let mut e = mapache_editor::Editor::new();
        let mut d = Drawn::new();
        d.plugins = Plugins::start(&mut e, Some(root.clone()), None);
        d.plugins.add(&mut e, Candidate::read(&folder, "en").unwrap()).unwrap();
        let list = root.join("accepted.json");
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&list).unwrap()).unwrap();
        v["plugins"][0]["source"] = "https://example.org/a/plugin.json".into();
        std::fs::write(&list, v.to_string()).unwrap();
        d.plugins = Plugins::start(&mut e, Some(root), None);
        let says = |d: &mut Drawn, adding: &Adding, what: &str| d.frame(adding, Vec::new()).1.iter().any(|(t, _)| t.contains(what));
        assert!(!says(&mut d, &Adding::None, "Load it again when its files change"));
        assert!(matches!(&d.click(&Adding::None, "Look for a new version")[..], [Out::Look(id, a)] if id == "street-names" && a.site() == "example.org"));

        let came = |d: &Drawn, id: &str, answer: Result<Candidate, String>| {
            let (tx, work) = std::sync::mpsc::channel();
            tx.send(answer).unwrap();
            let mut adding = Adding::Coming(Coming { site: String::new(), renews: Some(id.into()), work: work.into() });
            assert!(adding.poll(&d.plugins).is_ok(), "said at the plugin");
            adding
        };
        let same = came(&d, "street-names", Candidate::read(&folder, "en"));
        assert!(says(&mut d, &same, "There is nothing new at its address."));
        let failed = came(&d, "street-names", Err("why".into()));
        assert!(says(&mut d, &failed, "A new version can't be added: why"));
        assert!(matches!(d.click(&failed, "Look for a new version")[..], [Out::Look(..)]), "again");
        let other = came(&d, "trees", Candidate::read(&folder, "en"));
        assert!(matches!(other, Adding::Looked(_, Err(_))));

        let manifest = std::fs::read_to_string(folder.join("plugin.json")).unwrap();
        std::fs::write(folder.join("plugin.js"), std::fs::read_to_string(folder.join("plugin.js")).unwrap() + "\nfunction act() { return []; }\n").unwrap();
        let changed = came(&d, "street-names", Candidate::read(&folder, "en"));
        assert!(says(&mut d, &changed, "the same version by its number") && !says(&mut d, &changed, "New"));
        let mut m: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        m["version"] = "9.0.0".into();
        m["network"] = serde_json::json!([{ "host": "example.org", "reason": { "en": "to ask" } }]);
        m["actions"] = serde_json::json!([{ "id": "ask", "name": { "en": "Ask" }, "description": { "en": "Asks" } }]);
        std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
        let more = came(&d, "street-names", Candidate::read(&folder, "en"));
        let (_, texts) = d.frame(&more, Vec::new());
        let at = |what: &str| texts.iter().filter(|(t, _)| t.contains(what)).map(|(_, p)| p.y).collect::<Vec<_>>();
        assert_eq!(at("New").len(), 1, "{texts:?}");
        assert!((at("New")[0] - at("It can connect to example.org")[0]).abs() < 8.0);
        assert!(!at("It takes the place of version").is_empty());
        d.plugins.add(&mut e, Candidate::read(&folder, "en").unwrap()).unwrap();
        let again = Adding::Asked(Box::new(Candidate::read(&folder, "en").unwrap()));
        assert!(says(&mut d, &again, "Update "));
        assert!(matches!(d.click(&again, "Update")[..], [Out::Accept]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

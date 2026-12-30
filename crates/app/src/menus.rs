use std::path::{Path, PathBuf};

use eframe::egui;
use mapache_editor::Editor;
use crate::i18n::tr;

pub enum Entry {
    Item { id: String, label: String, shortcut: Option<String>, icon: Option<String>, toggle: bool },
    Separator,
    Section { title: String, entries: Vec<Entry> },
    Recent,
}

pub const OPEN_RECENT: &str = "app.open_recent.";
pub const CLEAR_RECENT: &str = "app.clear_recent";
const RECENT_ICON: &str = "clock";

#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    pub path: PathBuf,
    pub label: String,
    pub there: bool,
}

pub fn recent_files(paths: &[&Path]) -> Vec<RecentFile> {
    let name = |p: &Path| p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned();
    paths
        .iter()
        .map(|p| {
            let repeated = paths.iter().filter(|o| o.file_name() == p.file_name()).count() > 1;
            let label = match p.parent() {
                Some(folder) if repeated => format!("{} ({})", name(p), folder.display()),
                _ => name(p),
            };
            RecentFile { path: p.to_path_buf(), label, there: p.exists() }
        })
        .collect()
}

pub const TOGGLES: &[&str] = &["ui.toggle_left", "ui.toggle_right", "ui.toggle_download_bounds", "ui.toggle_osm_map_veil", "ui.toggle_way_direction", "ui.toggle_right_angles", "ui.toggle_oneway_arrows", "ui.toggle_new_highlight", "ui.toggle_wireframe", "ui.toggle_shortcut_tips"];

pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

impl Menu {
    pub fn ids(&self) -> Vec<&str> {
        items(&self.entries).into_iter().filter_map(|e| if let Entry::Item { id, .. } = e { Some(id.as_str()) } else { None }).collect()
    }
}

fn items(entries: &[Entry]) -> Vec<&Entry> {
    entries.iter().flat_map(|e| if let Entry::Section { entries, .. } = e { items(entries) } else { vec![e] }).collect()
}

fn menu_case(name: &str) -> String {
    let t = tr(name);
    if t != name {
        return t.to_string();
    }
    title_case(name)
}

fn title_case(name: &str) -> String {
    const SMALL: &[&str] = &["a", "an", "the", "and", "or", "but", "nor", "at", "by", "for", "in", "of", "on", "to", "up", "as", "via", "into", "onto", "with", "from", "over"];
    name.split(' ')
        .enumerate()
        .map(|(i, w)| {
            if i > 0 && SMALL.contains(&w) {
                return w.to_string();
            }
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn spec(editor: &Editor, keys: &crate::keymap::Keymap) -> Vec<Menu> {
    let shown = |id: &str, label: &str| -> (Option<String>, String) {
        let shortcut = keys.menu_accelerator(id).or_else(|| if cfg!(target_os = "macos") { None } else { keys.get(id) });
        let label = match keys.get(id) {
            Some(k) if shortcut.as_ref() != Some(&k) => format!("{label}  ({})", crate::icons::shortcut(&k)),
            _ => label.to_string(),
        };
        (shortcut, label)
    };
    let item = |id: &str, label: &str, _default: Option<&str>, icon: Option<&str>| {
        let (shortcut, label) = shown(id, label);
        Entry::Item { id: id.into(), label, shortcut, icon: icon.map(Into::into), toggle: TOGGLES.contains(&id) }
    };
    let tools = editor
        .tool_sections()
        .iter()
        .map(|(title, list)| {
            let entries = list
                .iter()
                .map(|i| {
                    let id = format!("tool.{}", i.id);
                    let (shortcut, label) = shown(&id, &menu_case(i.name));
                    Entry::Item { id, label, shortcut, icon: Some(i.icon.into()), toggle: false }
                })
                .collect();
            Entry::Section { title: menu_case(title), entries }
        })
        .collect();
    vec![
        Menu {
            title: tr("File"),
            entries: vec![
                item("app.open_dialog", tr("Open…"), Some("Cmd+O"), Some("folder-open")),
                Entry::Recent,
                item("file.new", tr("New Layer"), Some("Cmd+N"), Some("file-plus")),
                item("app.open_reference", tr("Open Reference Layer…"), Some("Cmd+Shift+O"), Some("map")),
                item("app.reference_address", tr("Open Reference Layer from an Address…"), None, Some("map")),
                item("layer.close", tr("Close Layer"), Some("Cmd+W"), None),
                Entry::Separator,
                item("app.download_area", tr("Download Area…"), Some("D"), Some("cloud-download")),
                item("app.download_view", tr("Download Visible Area"), Some("Alt+D"), Some("cloud-download")),
                item("app.query_download", tr("Download with a Query…"), None, Some("search")),
                item("app.download_object", tr("Download Objects…"), None, Some("cloud-download")),
                item("app.download_selected_polygon", tr("Download Inside Selected Polygon"), None, Some("cloud-download")),
                item("app.download_along_selected", tr("Download Along Selected Line"), None, Some("route")),
                Entry::Separator,
                item("osm.update_areas", tr("Update Data"), None, Some("refresh-cw")),
                item("osm.update", tr("Update Selection"), None, Some("refresh-cw")),
                item("osm.download_referrers", tr("Download Parent Ways and Relations"), None, Some("cloud-download")),
                Entry::Separator,
                item("app.review", tr("Review & Upload Changes…"), Some("Cmd+Shift+U"), Some("cloud-upload")),
                item("app.changesets", tr("Your Changesets"), None, Some("git-commit-horizontal")),
                item("app.export_changes", tr("Export Changes (.osc)…"), None, Some("file-down")),
                Entry::Separator,
                item("app.save", tr("Save"), Some("Cmd+S"), Some("save")),
                item("app.save_as", tr("Save As…"), Some("Cmd+Shift+S"), None),
                Entry::Separator,
                item("session.reset", tr("New Session"), None, Some("rotate-ccw")),
                item("app.open_session", tr("Open Session…"), None, Some("folder-open")),
                item("app.save_session", tr("Save Session…"), None, Some("archive")),
            ],
        },
        Menu {
            title: tr("Edit"),
            entries: vec![
                item("edit.undo", tr("Undo"), Some("Cmd+Z"), Some("undo-2")),
                item("edit.redo", tr("Redo"), Some("Cmd+Shift+Z"), Some("redo-2")),
                Entry::Separator,
                item("app.copy", &format!("{}  ({})", tr("Copy Objects"), crate::icons::shortcut("Cmd+C")), None, Some("copy")),
                item("app.paste", &format!("{}  ({})", tr("Paste Objects"), crate::icons::shortcut("Cmd+V")), None, Some("clipboard-paste")),
                item("app.paste_in_place", &format!("{}  ({})", tr("Paste at Original Position"), crate::icons::shortcut("Cmd+Alt+V")), None, Some("clipboard-paste")),
                item("app.copy_tags", tr("Copy Tags"), Some("Cmd+Shift+C"), Some("copy")),
                item("app.paste_tags", tr("Paste Tags"), Some("Cmd+Shift+V"), Some("clipboard-paste")),
                Entry::Separator,
                item("tool.delete", tr("Delete"), None, Some("trash-2")),
                item("ui.find", tr("Find…"), Some("Cmd+F"), Some("search")),
                item("app.replace_tags", tr("Find and Replace in Tags…"), Some("Cmd+Shift+F"), Some("replace")),
                item("selection.clear", tr("Deselect All"), None, Some("x")),
                item("selection.back", tr("Previous Selection"), Some("Cmd+Alt+Z"), Some("undo-dot")),
                item("selection.forward", tr("Next Selection"), Some("Cmd+Alt+Shift+Z"), Some("redo-dot")),
                item("selection.connected", tr("Select Connected Pieces"), Some("Shift+L"), Some("waypoints")),
                item("selection.pin", tr("Pin Selection"), None, Some("pin")),
                Entry::Separator,
                item("app.settings", tr("Settings…"), Some("Cmd+,"), Some("settings")),
            ],
        },
        Menu {
            title: tr("View"),
            entries: vec![
                item("ui.palette", tr("Command Palette…"), Some("Cmd+K"), Some("command")),
                Entry::Separator,
                item("view.zoom_data", tr("Zoom to All Data"), Some("Cmd+0"), Some("maximize")),
                item("view.zoom_selection", tr("Zoom to Selection"), Some("Cmd+E"), Some("scan")),
                item("view.zoom_in", tr("Zoom In"), Some("Plus"), Some("zoom-in")),
                item("view.zoom_out", tr("Zoom Out"), Some("Minus"), Some("zoom-out")),
                item("view.zoom_area", tr("Zoom to an Area…"), None, Some("zoom-in")),
                item("view.isolate", tr("Focus on the Selection"), None, Some("focus")),
                Entry::Separator,
                item("ui.toggle_download_bounds", tr("Shade Areas Not Downloaded"), None, Some("square-dashed")),
                item("ui.toggle_osm_map_veil", tr("Dim OSM Maps Under the Data"), None, Some("contrast")),
                item("ui.toggle_way_direction", tr("Direction of Selected Ways"), None, Some("move-right")),
                item("ui.toggle_right_angles", tr("Right Angles of the Selected Way"), None, Some("square-dashed-bottom")),
                item("ui.toggle_oneway_arrows", tr("One-Way Arrows"), None, Some("triangle")),
                item("ui.toggle_new_highlight", tr("Highlight New Objects"), None, Some("sparkles")),
                item("ui.toggle_wireframe", tr("Wireframe"), None, Some("scan")),
                Entry::Separator,
                item("ui.toggle_left", tr("Left Panel"), Some("Cmd+B"), Some("panel-left")),
                item("ui.toggle_right", tr("Right Panel"), Some("Cmd+Alt+B"), Some("panel-right")),
                item("ui.toggle_panels", tr("Show/Hide Both Panels"), Some("Cmd+\\"), Some("columns-3")),
            ],
        },
        Menu { title: tr("Tools"), entries: tools },
        Menu {
            title: tr("Automation"),
            entries: vec![
                item("app.agents", tr("AI Agents"), None, Some("bot")),
                Entry::Separator,
                item("app.export_journal", tr("Save Steps as Macro…"), None, Some("file-code")),
                item("app.run_script", tr("Run Macro…"), None, Some("play")),
                Entry::Separator,
                item("app.automation_guide", tr("Automation Guide"), None, Some("book-open")),
            ],
        },
    ]
}

pub fn egui_bar(ui: &mut egui::Ui, menus: &[Menu], recent: &[RecentFile], enabled: impl Fn(&str) -> bool, checked: impl Fn(&str) -> Option<bool>) -> Option<String> {
    let mut clicked = None;
    egui::MenuBar::new().ui(ui, |ui| {
        let room = ui.ctx().content_rect().bottom() - ui.max_rect().bottom();
        let bar = Bar { recent, enabled: &enabled, checked: &checked, room };
        for m in menus {
            ui.menu_button(m.title, |ui| bar.show(ui, &m.entries, &mut clicked));
        }
        ui.menu_button(tr("Help"), |ui| crate::ui::menu_scroll(ui, room, |ui| {
            for (id, label) in [("app.start_window", tr("Start Window")), ("app.user_guide", tr("User Guide")), ("app.query_help", tr("Tag Query Reference")), ("app.report_problem", tr("Report a Problem")), ("app.translate", tr("Translate Mapache…"))] {
                if ui.button(label).clicked() {
                    clicked = Some(id.into());
                }
            }
            ui.separator();
            let tips = if checked("ui.toggle_shortcut_tips") == Some(true) { "check" } else { "" };
            if ui.button(crate::icons::with(tips, tr("Shortcut Tips"))).clicked() {
                clicked = Some("ui.toggle_shortcut_tips".into());
            }
            ui.separator();
            if ui.button(tr("About Mapache")).clicked() {
                clicked = Some("app.about".into());
            }
            if ui.button(tr("Third-party licenses")).clicked() {
                clicked = Some("app.licenses".into());
            }
        }));
    });
    clicked
}

struct Bar<'a> {
    recent: &'a [RecentFile],
    enabled: &'a dyn Fn(&str) -> bool,
    checked: &'a dyn Fn(&str) -> Option<bool>,
    room: f32,
}

impl Bar<'_> {
    fn show(&self, ui: &mut egui::Ui, entries: &[Entry], clicked: &mut Option<String>) {
        crate::ui::menu_scroll(ui, self.room, |ui| {
            for e in entries {
                match e {
                    Entry::Separator => {
                        ui.separator();
                    }
                    Entry::Section { title, entries } => {
                        ui.menu_button(title, |ui| self.show(ui, entries, clicked));
                    }
                    Entry::Recent => {
                        ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                            ui.menu_button(crate::icons::with(RECENT_ICON, tr("Open Recent")), |ui| {
                                *clicked = crate::ui::menu_scroll(ui, self.room, |ui| recent_items(ui, self.recent)).or(clicked.take());
                            });
                        });
                    }
                    Entry::Item { id, label, shortcut, icon, toggle } => {
                        let icon = match (toggle, (self.checked)(id)) {
                            (true, Some(true)) => "check",
                            (true, _) => "",
                            _ => icon.as_deref().unwrap_or(""),
                        };
                        let text = crate::icons::with(icon, label);
                        let mut b = egui::Button::new(text);
                        if let Some(s) = shortcut {
                            b = b.shortcut_text(crate::icons::shortcut(s));
                        }
                        let resp = ui.add_enabled((self.enabled)(id), b);
                        if resp.gained_focus() {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() {
                            *clicked = Some(id.clone());
                        }
                    }
                }
            }
        });
    }
}

fn recent_items(ui: &mut egui::Ui, recent: &[RecentFile]) -> Option<String> {
    let mut clicked = None;
    for (i, f) in recent.iter().enumerate() {
        let button = egui::Button::new(crate::icons::with(crate::start_ui::file_icon(&f.path), &f.label));
        let path = f.path.display().to_string();
        let gone = crate::i18n::trf("{path} isn't there any more", &[("path", &path)]);
        if ui.add_enabled(f.there, button).on_hover_text(&path).on_disabled_hover_text(gone).clicked() {
            clicked = Some(format!("{OPEN_RECENT}{i}"));
        }
    }
    ui.separator();
    if ui.button(tr("Clear Recent Files")).on_hover_text(tr("Empty the list (the files stay)")).clicked() {
        clicked = Some(CLEAR_RECENT.into());
    }
    clicked
}

#[cfg(target_os = "macos")]
pub mod native {
    use std::collections::HashMap;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Mutex, OnceLock};

    use eframe::egui;
    use muda::{AboutMetadata, CheckMenuItem, IconMenuItem, Menu as NsMenu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    enum Item {
        Plain(IconMenuItem),
        Check(CheckMenuItem),
    }

    impl Item {
        fn set_enabled(&self, on: bool) {
            match self {
                Item::Plain(i) => i.set_enabled(on),
                Item::Check(i) => i.set_enabled(on),
            }
        }
    }

    use super::{Entry, Menu, RecentFile, CLEAR_RECENT, OPEN_RECENT};
    use crate::i18n::tr;

    static EVENTS: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();

    fn events(ctx: &egui::Context) -> &'static Mutex<Receiver<String>> {
        EVENTS.get_or_init(|| {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            let ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                if crate::debug::menu_log() {
                    eprintln!("menu: macOS sent {}", e.id.0);
                }
                let _ = tx.lock().unwrap().send(e.id.0);
                ctx.request_repaint();
            }));
            Mutex::new(rx)
        })
    }

    type Icons<'a> = HashMap<&'a str, muda::Icon>;

    fn icons<'a>(names: impl IntoIterator<Item = &'a str>) -> Icons<'a> {
        let side = crate::icons::MENU_IMAGE_PX;
        crate::icons::menu_images(names).into_iter().filter_map(|(name, px)| Some((name, muda::Icon::from_rgba(px, side, side).ok()?))).collect()
    }

    fn plain(label: &str) -> String {
        label.replace('&', "&&")
    }

    fn icon_item(id: &str, label: &str, on: bool, icon: Option<&muda::Icon>, accel: Option<muda::accelerator::Accelerator>) -> IconMenuItem {
        let item = IconMenuItem::with_id(id, plain(label), on, None, accel);
        item.set_icon_templated(icon.cloned());
        item
    }

    fn fill(sub: &Submenu, entries: &[&Entry], recent: &Submenu, icons: &Icons, items: &mut Vec<(String, Item)>) {
        for e in entries {
            match e {
                Entry::Separator => {
                    let _ = sub.append(&PredefinedMenuItem::separator());
                }
                Entry::Section { title, entries } => {
                    let section = Submenu::new(plain(title), true);
                    fill(&section, &entries.iter().collect::<Vec<_>>(), recent, icons, items);
                    let _ = sub.append(&section);
                }
                Entry::Recent => {
                    let _ = sub.append(recent);
                }
                Entry::Item { id, label, shortcut, icon, toggle } => {
                    let accel = shortcut.as_deref().filter(|s| s.contains("Cmd")).and_then(|s| s.parse().ok());
                    if *toggle {
                        let it = CheckMenuItem::with_id(id.as_str(), plain(label), true, false, accel);
                        let _ = sub.append(&it);
                        items.push((id.clone(), Item::Check(it)));
                    } else {
                        let it = icon_item(id, label, true, icon.as_deref().and_then(|i| icons.get(i)), accel);
                        let _ = sub.append(&it);
                        items.push((id.clone(), Item::Plain(it)));
                    }
                }
            }
        }
    }

    pub struct NativeMenu {
        _menu: NsMenu,
        items: Vec<(String, Item)>,
        enabled: HashMap<String, bool>,
        recent: Submenu,
        recent_shown: Vec<RecentFile>,
        rx: &'static Mutex<Receiver<String>>,
    }

    impl NativeMenu {
        pub fn install(menus: &[Menu], ctx: egui::Context) -> Self {
            let bar = NsMenu::new();
            let about = AboutMetadata {
                name: Some("Mapache".into()),
                version: Some(crate::version_label()),
                comments: Some(tr("An accessible desktop OpenStreetMap editor, focused on data quality and ease of use.").into()),
                credits: Some("Fonts: Inter, JetBrains Mono (SIL OFL 1.1). Icons: Lucide (ISC).".into()),
                icon: {
                    let (rgba, w, h) = crate::icons::app_icon();
                    muda::Icon::from_rgba(rgba, w, h).ok()
                },
                ..Default::default()
            };
            let app = Submenu::new("Mapache", true);
            let named = menus.iter().flat_map(|m| super::items(&m.entries)).filter_map(|e| if let Entry::Item { icon, .. } = e { icon.as_deref() } else { None });
            let icons = icons(named.chain([super::RECENT_ICON]));
            let (settings_accel, settings_icon) = menus
                .iter()
                .flat_map(|m| &m.entries)
                .find_map(|e| match e {
                    Entry::Item { id, shortcut, icon, .. } if id == "app.settings" => Some((shortcut.as_deref().and_then(|s| s.parse().ok()), icon.as_deref().and_then(|i| icons.get(i)))),
                    _ => None,
                })
                .unwrap_or_default();
            let settings = icon_item("app.settings", tr("Settings…"), true, settings_icon, settings_accel);
            let licenses = MenuItem::with_id("app.licenses", tr("Third-party licenses"), true, None);
            let quit = MenuItem::with_id("app.quit", tr("Quit Mapache"), true, "Cmd+Q".parse().ok());
            let _ = app.append_items(&[
                &PredefinedMenuItem::about(Some(tr("About Mapache")), Some(about)),
                &licenses,
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(Some(tr("Services"))),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some(tr("Hide Mapache"))),
                &PredefinedMenuItem::hide_others(Some(tr("Hide Others"))),
                &PredefinedMenuItem::show_all(Some(tr("Show All"))),
                &PredefinedMenuItem::separator(),
                &quit,
            ]);
            let _ = bar.append(&app);
            let mut items = Vec::new();
            let recent = Submenu::new(tr("Open Recent"), false);
            recent.set_icon_templated(icons.get(super::RECENT_ICON).cloned());
            for m in menus {
                let sub = Submenu::new(m.title, true);
                let entries: Vec<&Entry> = m
                    .entries
                    .iter()
                    .filter(|e| !matches!(e, Entry::Item { id, .. } if id == "app.settings"))
                    .collect();
                let entries: Vec<&Entry> = match entries.last() {
                    Some(Entry::Separator) => entries[..entries.len() - 1].to_vec(),
                    _ => entries,
                };
                fill(&sub, &entries, &recent, &icons, &mut items);
                let _ = bar.append(&sub);
            }
            let window = Submenu::new(tr("Window"), true);
            let _ = window.append_items(&[&PredefinedMenuItem::minimize(Some(tr("Minimize"))), &PredefinedMenuItem::fullscreen(Some(tr("Enter Full Screen")))]);
            let _ = bar.append(&window);
            let help = Submenu::new(tr("Help"), true);
            let _ = help.append_items(&[
                &MenuItem::with_id("app.start_window", tr("Start Window"), true, None),
                &MenuItem::with_id("app.user_guide", tr("User Guide"), true, None),
                &MenuItem::with_id("app.query_help", tr("Tag Query Reference"), true, None),
                &MenuItem::with_id("app.report_problem", tr("Report a Problem"), true, None),
                &MenuItem::with_id("app.translate", tr("Translate Mapache…"), true, None),
                &PredefinedMenuItem::separator(),
            ]);
            let tips = CheckMenuItem::with_id("ui.toggle_shortcut_tips", tr("Shortcut Tips"), true, false, None);
            let _ = help.append(&tips);
            items.push(("ui.toggle_shortcut_tips".into(), Item::Check(tips)));
            let _ = bar.append(&help);
            bar.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();

            NativeMenu { _menu: bar, items, enabled: HashMap::new(), recent, recent_shown: Vec::new(), rx: events(&ctx) }
        }

        pub fn poll(&self) -> Vec<String> {
            self.rx.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default()
        }

        pub fn sync_checked(&self, checked: impl Fn(&str) -> Option<bool>) {
            for (id, it) in &self.items {
                if let (Item::Check(c), Some(on)) = (it, checked(id))
                    && c.is_checked() != on
                {
                    c.set_checked(on);
                }
            }
        }

        pub fn sync_recent(&mut self, files: &[RecentFile]) {
            if self.recent_shown == files {
                return;
            }
            while self.recent.remove_at(0).is_some() {}
            let kind = |f: &RecentFile| crate::start_ui::file_icon(&f.path);
            let icons = icons(files.iter().map(kind));
            for (i, f) in files.iter().enumerate() {
                let _ = self.recent.append(&icon_item(&format!("{OPEN_RECENT}{i}"), &f.label, f.there, icons.get(kind(f)), None));
            }
            if !files.is_empty() {
                let _ = self.recent.append_items(&[&PredefinedMenuItem::separator(), &MenuItem::with_id(CLEAR_RECENT, tr("Clear Recent Files"), true, None)]);
            }
            self.recent.set_enabled(!files.is_empty());
            self.recent_shown = files.to_vec();
        }

        pub fn sync_enabled(&mut self, enabled: impl Fn(&str) -> bool) {
            for (id, it) in &self.items {
                let on = enabled(id);
                if self.enabled.get(id) != Some(&on) {
                    if crate::debug::menu_log() {
                        eprintln!("menu: {id} {}", if on { "enabled" } else { "greyed out" });
                    }
                    it.set_enabled(on);
                    self.enabled.insert(id.clone(), on);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn a_key_the_menu_cant_show_follows_the_keymap() {
        let ed = Editor::new();
        let mut keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let label = |keys: &crate::keymap::Keymap, id: &str| {
            spec(&ed, keys).iter().flat_map(|m| items(&m.entries)).find_map(|e| match e {
                Entry::Item { id: i, label, shortcut, .. } if i == id => Some((label.clone(), shortcut.clone())),
                _ => None,
            })
        };
        let (l, s) = label(&keys, "view.zoom_selection").unwrap();
        assert_eq!((l.as_str(), s.as_deref()), (format!("{}  (F)", tr("Zoom to Selection")).as_str(), Some("Cmd+E")), "Cmd+E shown, F written");
        keys.set("view.zoom_selection", Some("Shift+Q".into()));
        let (l, s) = label(&keys, "view.zoom_selection").unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!((l, s), (format!("{}  ({})", tr("Zoom to Selection"), crate::icons::shortcut("Shift+Q")), None), "no Cmd: written, the new key");
        } else {
            assert_eq!((l.as_str(), s.as_deref()), (tr("Zoom to Selection"), Some("Shift+Q")), "shown beside it: not written");
        }
        for e in spec(&ed, &keys).iter().flat_map(|m| items(&m.entries)) {
            if let Entry::Item { label, shortcut: Some(s), .. } = e {
                assert!(!label.ends_with(&format!("({})", crate::icons::shortcut(s))), "{label}: shown twice");
            }
        }
    }

    #[test]
    fn three_d_only_with_a_module_that_draws_it() {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, false);
        }
        assert!(!ed.has_3d());
        for id in ["view3d", "buildings"] {
            ed.set_module_enabled(id, true).unwrap();
            assert!(ed.has_3d(), "{id}");
            ed.set_module_enabled(id, false).unwrap();
            assert!(!ed.has_3d(), "{id} off");
        }
    }

    #[test]
    fn tools_in_a_submenu_by_section() {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, true);
        }
        let keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let menus = spec(&ed, &keys);
        let tools = menus.iter().find(|m| m.title == tr("Tools")).unwrap();
        let sections: Vec<&str> = tools
            .entries
            .iter()
            .map(|e| match e {
                Entry::Section { title, entries } if !entries.is_empty() => title.as_str(),
                _ => panic!("only submenus with something in them"),
            })
            .collect();
        for s in ["Edit", "Transform", "Geometry", "Topology", "Relations", "Buildings", "Public transport", "Sidewalks"] {
            assert!(sections.contains(&menu_case(s).as_str()), "{s} in {sections:?}");
        }
        let mut ids = tools.ids();
        let shown = ed.tools().iter().filter(|t| t.info().category != mapache_tools::Category::Panel).count();
        assert_eq!(ids.len(), shown);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), shown, "each tool once");
        assert!(ids.iter().all(|id| crate::menu_ids(&menus).iter().any(|i| i == id)));
    }

    #[test]
    fn a_menu_taller_than_the_window_scrolls() {
        let ed = Editor::new();
        let keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let menus = spec(&ed, &keys);
        let ctx = egui::Context::default();
        crate::ui::apply(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 490.0));
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.1;
            let raw = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
            let mut clicked = None;
            ctx.run_ui(raw, |ui| clicked = egui_bar(ui, &menus, &[], |_| true, |_| None)).textures_delta.clear();
            clicked
        };
        let press = |at: egui::Pos2, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let file = egui::pos2(16.0, 12.0);
        for events in [vec![egui::Event::PointerMoved(file)], vec![press(file, true)], vec![press(file, false)], vec![], vec![]] {
            frame(events);
        }
        let menu = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Foreground).find_map(|l| m.area_rect(l.id))).expect("the menu is open");
        assert!(screen.contains_rect(menu), "{menu:?}");
        assert!(menu.height() > 440.0 && menu.top() > 12.0, "as tall as there is room for, under the bar: {menu:?}");
        let last = egui::pos2(menu.center().x, menu.bottom() - 20.0);
        frame(vec![egui::Event::PointerMoved(last)]);
        for _ in 0..10 {
            frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -200.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() }]);
        }
        for _ in 0..5 {
            frame(vec![]);
        }
        frame(vec![press(last, true)]);
        assert_eq!(frame(vec![press(last, false)]).as_deref(), Some("app.save_session"));
    }

    #[test]
    fn open_recent_in_file_without_shortcuts() {
        let ed = Editor::new();
        let keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let menus = spec(&ed, &keys);
        let file = &menus.iter().find(|m| m.title == tr("File")).unwrap().entries;
        assert!(matches!(&file[0], Entry::Item { id, .. } if id == "app.open_dialog"));
        assert!(matches!(file[1], Entry::Recent));
        assert!(!crate::menu_ids(&menus).iter().any(|id| id.starts_with(OPEN_RECENT) || id == CLEAR_RECENT));
    }

    #[test]
    fn recent_files_by_name_with_the_folder_when_repeated() {
        let dir = std::env::temp_dir().join(format!("mapache-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (here, gone, other) = (dir.join("a.osm"), dir.join("sub").join("a.osm"), dir.join("b & c.gpx"));
        std::fs::write(&here, "").unwrap();
        let files = recent_files(&[&here, &gone, &other]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(files.iter().map(|f| f.there).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!(files[0].label, format!("a.osm ({})", dir.display()));
        assert_eq!(files[1].label, format!("a.osm ({})", dir.join("sub").display()));
        assert_eq!(files[2].label, "b & c.gpx");
        assert!(recent_files(&[]).is_empty());
    }

    #[test]
    fn every_items_icon_has_its_image() {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, true);
        }
        let menus = spec(&ed, &crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache"));
        let names: Vec<&str> = menus.iter().flat_map(|m| items(&m.entries)).filter_map(|e| if let Entry::Item { icon, .. } = e { icon.as_deref() } else { None }).collect();
        let images = crate::icons::menu_images(names.iter().copied().chain(["no such icon"]));
        assert!(!images.contains_key("no such icon"));
        let side = crate::icons::MENU_IMAGE_PX as usize;
        for name in names {
            let px = images.get(name).unwrap_or_else(|| panic!("{name}: no image"));
            assert_eq!(px.len(), side * side * 4);
            let inked: Vec<(usize, usize)> = (0..side * side).filter(|i| px[i * 4 + 3] > 0).map(|i| (i % side, i / side)).collect();
            assert!(inked.len() > 20, "{name}: blank");
            let edge = |v: usize| v == 0 || v == side - 1;
            assert!(!inked.iter().any(|&(x, y)| edge(x) || edge(y)), "{name}: cut off");
            let middle = |of: fn(&(usize, usize)) -> usize| (inked.iter().map(of).min().unwrap() + inked.iter().map(of).max().unwrap()) as f32 / 2.0;
            let half = (side - 1) as f32 / 2.0;
            assert!((middle(|p| p.0) - half).abs() <= 5.0 && (middle(|p| p.1) - half).abs() <= 5.0, "{name}: off the middle");
        }
    }

    #[test]
    fn tool_names_in_title_case() {
        assert_eq!(title_case("Split into parts along a line"), "Split into Parts Along a Line");
        assert_eq!(title_case("Join at crossings"), "Join at Crossings");
        assert_eq!(title_case("Extend to next way"), "Extend to Next Way");
        assert_eq!(title_case("Orthogonalize"), "Orthogonalize");
    }
}

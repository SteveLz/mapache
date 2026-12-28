use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use mapache_editor::module::Module;
use mapache_editor::{ActionSpec, Editor};
use mapache_io::atomic::{write_bytes, Keep};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::address::{Address, Get};
use crate::{messages, net, Manifest, Plugin};

const FORMAT: &str = "mapache-plugins/1";
const LIST: &str = "accepted.json";
const LOCK: &str = ".lock";
const LOOK: Duration = Duration::from_secs(1);

pub fn folder() -> Option<PathBuf> {
    mapache_editor::config::dir().map(|d| d.join("plugins"))
}

#[derive(Serialize, Deserialize)]
struct List {
    format: String,
    plugins: Vec<Accepted>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Source {
    Address(Address),
    Folder(PathBuf),
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Source::Address(a) => a.fmt(f),
            Source::Folder(d) => d.display().fmt(f),
        }
    }
}

impl Source {
    fn folder(&self) -> Option<&Path> {
        if let Source::Folder(d) = self { Some(d) } else { None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Accepted {
    pub id: String,
    pub hash: String,
    pub source: Source,
    pub on: bool,
    #[serde(default)]
    pub follow: bool,
}

pub(crate) struct Files {
    text: String,
    pub(crate) manifest: Manifest,
    pub(crate) code: Vec<u8>,
}

impl Files {
    pub(crate) fn read(folder: &Path) -> Result<Files, String> {
        let text = Manifest::text(folder)?;
        let manifest = Manifest::parse(&text)?;
        let code = manifest.code(folder)?;
        Ok(Files { text, manifest, code })
    }

    fn download(address: &Address, get: Get) -> Result<Files, String> {
        let text = address.manifest(get)?;
        let manifest = Manifest::parse(&text)?;
        let code = address.code(&manifest.file, get)?;
        Ok(Files { text, manifest, code })
    }

    fn hash(&self) -> String {
        let mut h = Sha256::new();
        h.update((self.text.len() as u64).to_le_bytes());
        h.update(self.text.as_bytes());
        h.update(&self.code);
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn store(&self, root: &Path) -> Result<(), String> {
        let id = &self.manifest.id;
        let (new, to) = (root.join(format!(".{id}.new")), root.join(id));
        let gone = |p: &Path| if p.exists() { std::fs::remove_dir_all(p).map_err(|e| format!("{}: {e}", p.display())) } else { Ok(()) };
        gone(&new)?;
        let code = new.join(&self.manifest.file);
        std::fs::create_dir_all(code.parent().unwrap_or(&new)).map_err(|e| format!("{}: {e}", new.display()))?;
        write_bytes(&code, Keep::Durable, &self.code)?;
        write_bytes(&new.join(crate::manifest::FILE), Keep::Durable, self.text.as_bytes())?;
        gone(&to)?;
        std::fs::rename(&new, &to).map_err(|e| format!("{}: {e}", to.display()))
    }
}

pub struct Candidate {
    source: Source,
    files: Files,
    plugin: Plugin,
}

impl Candidate {
    pub fn read(source: &Path, lang: &str) -> Result<Candidate, String> {
        let files = Files::read(source)?;
        let source = source.canonicalize().map_err(|e| e.to_string())?;
        Candidate::of(Source::Folder(source), files, lang)
    }

    pub fn download(address: Address, lang: &str) -> Result<Candidate, String> {
        Candidate::download_by(address, lang, &net::download)
    }

    fn download_by(address: Address, lang: &str, get: Get) -> Result<Candidate, String> {
        let files = Files::download(&address, get)?;
        Candidate::of(Source::Address(address), files, lang)
    }

    fn of(source: Source, files: Files, lang: &str) -> Result<Candidate, String> {
        let plugin = Plugin::new(&files, lang)?;
        Ok(Candidate { source, files, plugin })
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn manifest(&self) -> &Manifest {
        &self.files.manifest
    }
}

pub enum State {
    Off,
    On(Plugin),
    Broken(String),
}

pub struct Entry {
    pub accepted: Accepted,
    pub manifest: Option<Manifest>,
    pub state: State,
    pub reload_error: Option<String>,
    pub trying: bool,
    seen: Option<(SystemTime, SystemTime)>,
}

impl Entry {
    fn module(&self) -> String {
        crate::module_id(&self.accepted.id)
    }

    fn modified(&self) -> Option<(SystemTime, SystemTime)> {
        let folder = self.accepted.source.folder()?;
        let at = |f: &str| folder.join(f).metadata().and_then(|m| m.modified()).ok();
        let manifest = at(crate::manifest::FILE)?;
        Some((manifest, self.manifest.as_ref().map_or(Some(manifest), |m| at(&m.file))?))
    }
}

pub struct Plugins {
    root: Option<PathBuf>,
    entries: Vec<Entry>,
    problem: Option<String>,
    looked: Option<Instant>,
}

fn lang(editor: &Editor) -> String {
    if editor.presets.lang.is_empty() { "en".into() } else { editor.presets.lang.clone() }
}

impl Plugins {
    pub fn start(editor: &mut Editor, root: Option<PathBuf>, trying: Option<&Path>) -> Plugins {
        let mut all = Plugins { root, entries: Vec::new(), problem: None, looked: None };
        let lang = lang(editor);
        let mut tried = None;
        if let Some(source) = trying {
            let (manifest, read) = match Files::read(source) {
                Ok(f) => {
                    let plugin = Plugin::tried(&f, &lang);
                    (Some(f.manifest), plugin)
                }
                Err(e) => (Manifest::text(source).and_then(|t| Manifest::parse(&t)).ok(), Err(e)),
            };
            let id = manifest.as_ref().map_or_else(|| "plugin".to_string(), |m| m.id.clone());
            let state = read.map_or_else(
                |why| {
                    eprintln!("the plugin in {} can't be loaded: {why}", source.display());
                    State::Broken(why)
                },
                State::On,
            );
            let accepted = Accepted { id, hash: String::new(), source: Source::Folder(source.to_path_buf()), on: true, follow: true };
            let mut e = Entry { accepted, manifest, state, reload_error: None, trying: true, seen: None };
            e.seen = e.modified();
            tried = Some(e.accepted.id.clone());
            all.entries.push(e);
        }
        match all.read_list() {
            Ok(list) => {
                for a in list {
                    let mut e = all.open(a, &lang);
                    if tried.as_ref() == Some(&e.accepted.id) {
                        e.state = State::Broken(messages::being_tried());
                    }
                    all.entries.push(e);
                }
            }
            Err(e) => all.problem = Some(messages::list_unreadable(&e)),
        }
        let on = all.entries.iter().filter_map(|e| if let State::On(p) = &e.state { Some(p.clone()) } else { None }).collect::<Vec<Plugin>>();
        if on.iter().any(|p| crate::runtime::is_javascript(&p.manifest().file)) {
            crate::runtime::warm_javascript();
        }
        for p in on {
            editor.add_module(Box::new(p), true);
        }
        all
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn actions(&self) -> Vec<(ActionSpec, String)> {
        let on = self.entries.iter().filter_map(|e| if let State::On(p) = &e.state { Some(p) } else { None });
        on.flat_map(|p| p.actions().into_iter().map(|a| (a, p.info().name.to_string()))).collect()
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    fn read_list(&self) -> Result<Vec<Accepted>, String> {
        let Some(file) = self.root.as_ref().map(|r| r.join(LIST)) else { return Ok(Vec::new()) };
        let text = match std::fs::read_to_string(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            r => r.map_err(|e| e.to_string())?,
        };
        let list: List = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if list.format != FORMAT {
            return Err(format!("\"format\" is \"{}\"", list.format));
        }
        for a in &list.plugins {
            crate::manifest::check_id("a plugin's id", &a.id)?;
        }
        Ok(list.plugins)
    }

    fn hold(&mut self, editor: &mut Editor) -> Result<File, String> {
        let root = self.root()?;
        std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let lock = File::options().read(true).write(true).create(true).truncate(false).open(root.join(LOCK)).and_then(|f| f.lock().map(|()| f)).map_err(|e| format!("{}: {e}", root.join(LOCK).display()))?;
        if self.problem.is_some() {
            return Ok(lock);
        }
        let list = self.read_list().map_err(|e| messages::list_unreadable(&e))?;
        let gone: Vec<String> = self.entries.iter().filter(|e| !e.trying && list.iter().all(|a| a.id != e.accepted.id)).map(|e| e.accepted.id.clone()).collect();
        for id in gone {
            self.forget(editor, &id);
        }
        let lang = lang(editor);
        for a in list {
            let at = self.position(&a.id).ok();
            if at.is_some_and(|i| self.entries[i].accepted == a) {
                continue;
            }
            if let Some(i) = at.filter(|&i| Accepted { follow: a.follow, ..self.entries[i].accepted.clone() } == a) {
                self.entries[i].accepted = a;
                continue;
            }
            let mut entry = self.open(a, &lang);
            if self.tried(&entry.accepted.id) {
                entry.state = State::Broken(messages::being_tried());
            }
            let i = match at {
                Some(i) => {
                    self.entries[i] = entry;
                    i
                }
                None => {
                    self.entries.push(entry);
                    self.entries.len() - 1
                }
            };
            if !self.tried(&self.entries[i].accepted.id) {
                self.register(editor, i);
            }
        }
        Ok(lock)
    }

    fn forget(&mut self, editor: &mut Editor, id: &str) {
        self.entries.retain(|e| e.trying || e.accepted.id != id);
        if !self.tried(id) {
            editor.remove_module(&crate::module_id(id));
        }
    }

    fn save(&self, _held: &File) -> Result<(), String> {
        let root = self.root()?;
        let list = List { format: FORMAT.into(), plugins: self.entries.iter().filter(|e| !e.trying).map(|e| e.accepted.clone()).collect() };
        write_bytes(&root.join(LIST), Keep::Durable, serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?.as_bytes())
    }

    fn root(&self) -> Result<&Path, String> {
        self.root.as_deref().ok_or_else(|| "there is no settings folder to keep plugins in".into())
    }

    fn open(&self, accepted: Accepted, lang: &str) -> Entry {
        let files = self.root().and_then(|r| Files::read(&r.join(&accepted.id)));
        let state = match &files {
            Err(e) => State::Broken(e.clone()),
            Ok(f) if f.hash() != accepted.hash || f.manifest.id != accepted.id => State::Broken(messages::changed()),
            Ok(_) if !accepted.on => State::Off,
            Ok(f) => Plugin::new(f, lang).map_or_else(State::Broken, State::On),
        };
        Entry { accepted, manifest: files.ok().map(|f| f.manifest), state, reload_error: None, trying: false, seen: None }
    }

    fn register(&self, editor: &mut Editor, i: usize) {
        let e = &self.entries[i];
        editor.remove_module(&e.module());
        if let State::On(p) = &e.state {
            editor.add_module(Box::new(p.clone()), true);
        }
    }

    fn tried(&self, id: &str) -> bool {
        self.entries.iter().any(|e| e.trying && e.accepted.id == id)
    }

    fn position(&self, id: &str) -> Result<usize, String> {
        self.entries.iter().position(|e| e.accepted.id == id && !e.trying).ok_or_else(|| format!("there is no plugin {id}"))
    }

    pub fn differs(&self, id: &str, now: &Candidate) -> Result<bool, String> {
        if now.files.manifest.id != id {
            return Err(messages::another_there(&now.files.manifest.id));
        }
        let hash = now.files.hash();
        let kept = self.root().and_then(|r| Files::read(&r.join(id))).is_ok_and(|f| f.hash() == hash);
        Ok(!kept || self.position(id).is_ok_and(|i| self.entries[i].accepted.hash != hash))
    }

    pub fn add(&mut self, editor: &mut Editor, candidate: Candidate) -> Result<(), String> {
        let Candidate { source, files, plugin } = candidate;
        plugin.try_out()?;
        let id = files.manifest.id.clone();
        let held = self.hold(editor)?;
        files.store(self.root()?)?;
        let at = self.position(&id).ok();
        let follow = at.is_some_and(|i| self.entries[i].accepted.follow && self.entries[i].accepted.source == source);
        let accepted = Accepted { id, hash: files.hash(), source, on: true, follow };
        let mut entry = Entry { accepted, manifest: Some(files.manifest), state: State::On(plugin), reload_error: None, trying: false, seen: None };
        entry.seen = entry.modified();
        if self.tried(&entry.accepted.id) {
            entry.state = State::Broken(messages::being_tried());
        }
        let i = match at {
            Some(i) => {
                self.entries[i] = entry;
                i
            }
            None => {
                self.entries.push(entry);
                self.entries.len() - 1
            }
        };
        if !matches!(self.entries[i].state, State::Broken(_)) {
            self.register(editor, i);
        }
        self.save(&held)?;
        self.problem = None;
        Ok(())
    }

    pub fn set_on(&mut self, editor: &mut Editor, id: &str, on: bool) -> Result<(), String> {
        let held = self.hold(editor)?;
        let i = self.position(id)?;
        if self.tried(id) {
            return Err(messages::being_tried());
        }
        let accepted = Accepted { on, ..self.entries[i].accepted.clone() };
        let entry = self.open(accepted, &lang(editor));
        let (seen, reload_error) = (self.entries[i].seen, self.entries[i].reload_error.take());
        self.entries[i] = Entry { seen, reload_error, ..entry };
        self.register(editor, i);
        self.save(&held)
    }

    pub fn set_follow(&mut self, editor: &mut Editor, id: &str, follow: bool) -> Result<(), String> {
        let held = self.hold(editor)?;
        let i = self.position(id)?;
        self.entries[i].accepted.follow = follow;
        self.entries[i].reload_error = None;
        self.save(&held)
    }

    pub fn remove(&mut self, editor: &mut Editor, id: &str) -> Result<(), String> {
        let held = self.hold(editor)?;
        self.position(id)?;
        self.forget(editor, id);
        self.save(&held)?;
        let dir = self.root()?.join(id);
        if dir.exists() { std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display())) } else { Ok(()) }
    }

    pub fn following(&self) -> bool {
        self.entries.iter().any(|e| e.accepted.follow)
    }

    pub fn follow(&mut self, editor: &mut Editor) -> Vec<String> {
        if self.looked.is_some_and(|t| t.elapsed() < LOOK) {
            return Vec::new();
        }
        self.looked = Some(Instant::now());
        let lang = lang(editor);
        let mut loaded = Vec::new();
        let changed = |all: &Plugins, e: &Entry| {
            let now = e.modified();
            e.accepted.follow && now.is_some() && now != e.seen && (e.trying || !all.tried(&e.accepted.id))
        };
        let these: Vec<(String, bool)> = self.entries.iter().filter(|e| changed(self, e)).map(|e| (e.accepted.id.clone(), e.trying)).collect();
        for (id, trying) in these {
            let find = |all: &Plugins, id: &str| all.entries.iter().position(|e| e.trying == trying && e.accepted.id == id);
            let Some(i) = find(self, &id).filter(|&i| changed(self, &self.entries[i])) else { continue };
            let now = self.entries[i].modified();
            self.entries[i].seen = now;
            let held = if trying { Ok(None) } else { self.hold(editor).map(Some) };
            let Some(i) = find(self, &id) else { continue };
            self.entries[i].seen = now;
            match held.and_then(|held| self.reload(i, &lang, held.as_ref())) {
                Ok(false) => {}
                Ok(true) => {
                    self.register(editor, i);
                    let e = &self.entries[i];
                    loaded.push(e.manifest.as_ref().and_then(|m| m.name.get(&lang)).unwrap_or(&e.accepted.id).to_string());
                }
                Err(why) => {
                    let e = &mut self.entries[i];
                    match &mut e.state {
                        State::Broken(was) => *was = why,
                        _ => e.reload_error = Some(why),
                    }
                }
            }
        }
        loaded
    }

    fn reload(&mut self, i: usize, lang: &str, held: Option<&File>) -> Result<bool, String> {
        let e = &self.entries[i];
        let folder = e.accepted.source.folder().ok_or("it was added from an address")?;
        let files = Files::read(folder)?;
        let hash = files.hash();
        let unknown = e.trying && e.manifest.is_none();
        if files.manifest.id != e.accepted.id && !unknown {
            return Err(messages::other_plugin(&files.manifest.id));
        }
        if hash == e.accepted.hash {
            self.entries[i].reload_error = None;
            return Ok(false);
        }
        let agreed = e.manifest.as_ref().map(Manifest::hosts).unwrap_or_default();
        let more: Vec<String> = files.manifest.hosts().into_iter().filter(|h| !agreed.contains(h)).collect();
        if !e.trying && !more.is_empty() {
            return Err(messages::more_sites(&more.join(", ")));
        }
        let plugin = Plugin::tried(&files, lang)?;
        if !e.trying {
            files.store(self.root()?)?;
        }
        if unknown {
            self.entries[i].accepted.id = files.manifest.id.clone();
            for other in self.entries.iter_mut().filter(|o| !o.trying && o.accepted.id == files.manifest.id) {
                other.state = State::Broken(messages::being_tried());
            }
        }
        let e = &mut self.entries[i];
        e.accepted.hash = hash;
        if e.accepted.on {
            e.state = State::On(plugin);
        }
        e.manifest = Some(files.manifest);
        e.reload_error = None;
        if let Some(held) = held {
            self.save(held)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{manifest, trees, Folder};
    use mapache_editor::{ActionCall, Grants};
    use serde_json::{json, Value};

    const MODULE: &str = "plugin.hand-made";

    fn folders(name: &str) -> (Folder, Folder) {
        let (source, root) = (Folder::new(&format!("{name}-source")), Folder::new(&format!("{name}-root")));
        write(&source.0, &manifest());
        std::fs::write(source.0.join("code.wasm"), trees()).unwrap();
        (source, root)
    }

    fn write(folder: &Path, manifest: &Value) {
        std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    }

    fn version(v: &str) -> Value {
        let mut m = manifest();
        m["version"] = json!(v);
        m
    }

    fn start(root: &Folder) -> (Editor, Plugins) {
        let mut e = Editor::new();
        let p = Plugins::start(&mut e, Some(root.0.clone()), None);
        (e, p)
    }

    fn add(e: &mut Editor, p: &mut Plugins, source: &Folder) {
        p.add(e, Candidate::read(&source.0, "en").unwrap()).unwrap();
    }

    fn has_tool(e: &Editor) -> bool {
        e.tool("hand-made.trees").is_some()
    }

    fn why(p: &Plugins) -> String {
        match &p.entries()[0].state {
            State::Broken(why) => why.clone(),
            State::On(_) => panic!("on"),
            State::Off => panic!("off"),
        }
    }

    const ADDRESS: &str = "https://example.org/trees/plugin.json";

    fn site(source: &Folder) -> impl Fn(&str, u64) -> Result<Option<Vec<u8>>, String> + '_ {
        |url, _| Ok(url.strip_prefix("https://example.org/trees/").and_then(|file| std::fs::read(source.0.join(file)).ok()))
    }

    fn download(source: &Folder) -> Result<Candidate, String> {
        Candidate::download_by(Address::parse(ADDRESS).unwrap(), "en", &site(source))
    }

    #[test]
    fn one_from_an_address_is_kept_as_one_from_a_folder() {
        let (source, root) = folders("address");
        let (mut e, mut p) = start(&root);
        let c = download(&source).unwrap();
        assert_eq!((c.source().to_string(), c.manifest().id.as_str()), (ADDRESS.to_string(), "hand-made"));
        assert!(!has_tool(&e), "read, not accepted");
        p.add(&mut e, c).unwrap();
        assert!(has_tool(&e));
        let (mut e, mut p) = start(&root);
        assert!(has_tool(&e), "the next time too, without the site");
        assert_eq!(p.entries()[0].accepted.source, Source::Address(Address::parse(ADDRESS).unwrap()));
        add(&mut e, &mut p, &source);
        p.set_follow(&mut e, "hand-made", true).unwrap();
        assert!(matches!(p.entries()[0].accepted.source, Source::Folder(_)) && p.following());
        p.add(&mut e, download(&source).unwrap()).unwrap();
        assert!(p.entries().len() == 1 && !p.following());
    }

    #[test]
    fn a_new_version_at_its_address_waits_for_the_user() {
        let (source, root) = folders("new-version");
        let (mut e, mut p) = start(&root);
        let differs = |p: &Plugins| p.differs("hand-made", &download(&source).unwrap()).unwrap();
        let version_of = |p: &Plugins| p.entries()[0].manifest.as_ref().unwrap().version.clone();
        p.add(&mut e, download(&source).unwrap()).unwrap();
        assert!(!differs(&p));
        write(&source.0, &version("2.0.0"));
        assert!(differs(&p) && has_tool(&e));
        assert_ne!(version_of(&p), "2.0.0", "the one before goes on until it is accepted");
        p.add(&mut e, download(&source).unwrap()).unwrap();
        assert!(version_of(&p) == "2.0.0" && !differs(&p) && p.entries().len() == 1);
        std::fs::write(root.0.join("hand-made/code.wasm"), b"other").unwrap();
        assert!(differs(&p));
        assert_eq!(p.differs("trees", &download(&source).unwrap()), Err(messages::another_there("hand-made")));
    }

    #[test]
    fn what_is_at_an_address_may_not_be_a_plugin() {
        let (source, _root) = folders("not-one");
        let said = |source: &Folder| download(source).err().unwrap();
        std::fs::remove_file(source.0.join("code.wasm")).unwrap();
        assert_eq!(said(&source), messages::no_code("code.wasm"));
        std::fs::write(source.0.join("plugin.json"), "<!DOCTYPE html>").unwrap();
        assert_eq!(said(&source), messages::not_a_plugin());
        std::fs::write(source.0.join("plugin.json"), "{}").unwrap();
        assert!(said(&source).starts_with("plugin.json: "));
        std::fs::remove_file(source.0.join("plugin.json")).unwrap();
        assert_eq!(said(&source), messages::not_there());
    }

    #[test]
    fn a_list_from_before_addresses_is_read() {
        let of = |source: &str| serde_json::from_value::<Accepted>(json!({ "id": "a", "hash": "0", "source": source, "on": true })).unwrap().source;
        for folder in ["/home/ana/trees", "C:\\plugins\\trees", "\\\\server\\trees"] {
            assert_eq!(of(folder), Source::Folder(folder.into()));
        }
        assert_eq!(of(ADDRESS), Source::Address(Address::parse(ADDRESS).unwrap()));
    }

    #[test]
    fn an_accepted_plugin_stays_until_removed() {
        let (source, root) = folders("stays");
        let (mut e, mut p) = start(&root);
        assert!(p.entries().is_empty() && p.problem().is_none());
        let c = Candidate::read(&source.0, "en").unwrap();
        assert!(!has_tool(&e), "read, not accepted");
        p.add(&mut e, c).unwrap();
        assert!(has_tool(&e));
        drop(source);
        let (mut e, mut p) = start(&root);
        assert!(has_tool(&e), "the next time too");
        p.set_on(&mut e, "hand-made", false).unwrap();
        assert!(!has_tool(&e));
        let (mut e, mut p) = start(&root);
        assert!(!has_tool(&e) && matches!(p.entries()[0].state, State::Off));
        p.set_on(&mut e, "hand-made", true).unwrap();
        assert!(has_tool(&e));
        p.remove(&mut e, "hand-made").unwrap();
        assert!(!has_tool(&e) && !root.0.join("hand-made").exists());
        assert!(start(&root).1.entries().is_empty());
    }

    #[test]
    fn only_what_was_accepted_is_run() {
        let (source, root) = folders("accepted");
        Files::read(&source.0).unwrap().store(&root.0).unwrap();
        let (mut e, mut p) = start(&root);
        assert!(p.entries().is_empty() && !has_tool(&e), "in the folder, not on the list");
        add(&mut e, &mut p, &source);
        write(&root.0.join("hand-made"), &version("2"));
        let (mut e, mut p) = start(&root);
        assert!(!has_tool(&e) && why(&p).contains("changed since"), "{}", why(&p));
        p.set_on(&mut e, "hand-made", true).unwrap();
        assert!(!has_tool(&e), "turning it on isn't accepting it");
        add(&mut e, &mut p, &source);
        assert!(has_tool(&e));
        std::fs::write(root.0.join("hand-made/code.wasm"), b"other").unwrap();
        let (e, p) = start(&root);
        assert!(!has_tool(&e) && matches!(p.entries()[0].state, State::Broken(_)));
    }

    #[test]
    fn it_isnt_started_before_it_is_accepted() {
        let (source, root) = folders("asked");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        let mut m = asking(&[]);
        m["network"] = json!([{ "host": "example.org", "reason": { "en": "to look" } }]);
        write(&source.0, &m);
        std::fs::write(source.0.join("plugin.js"), "throw new Error('started');").unwrap();
        let c = Candidate::read(&source.0, "en").unwrap();
        assert_eq!(c.manifest().version, "2");
        let why = p.add(&mut e, c).unwrap_err();
        assert!(why.starts_with("plugin.js: ") && why.contains("started"), "{why}");
        assert!(has_tool(&e) && start(&root).1.entries()[0].manifest.as_ref().unwrap().version != "2", "the one before stays");
    }

    #[test]
    fn one_tried_is_loaded_once_it_is_built() {
        let (source, _root) = folders("built-later");
        let code = source.0.join("code.wasm");
        std::fs::remove_file(&code).unwrap();
        let mut e = Editor::new();
        let mut p = Plugins::start(&mut e, None, Some(&source.0));
        assert!(!has_tool(&e) && why(&p).contains("isn't there"), "{}", why(&p));
        assert!(p.follow(&mut e).is_empty());
        std::fs::write(&code, trees()).unwrap();
        p.looked = None;
        assert_eq!(p.follow(&mut e).len(), 1);
        assert!(has_tool(&e));
    }

    fn asking(hosts: &[&str]) -> Value {
        let mut m = version("2");
        m["file"] = json!("plugin.js");
        m["tools"] = json!([]);
        m["actions"] = json!([{ "id": "look", "name": { "en": "Look" }, "description": { "en": "Looks" } }]);
        m["network"] = hosts.iter().map(|h| json!({ "host": h, "reason": { "en": "to look" } })).collect();
        m
    }

    #[test]
    fn a_followed_one_reaches_no_new_site_unasked() {
        let (source, root) = folders("sites");
        std::fs::write(source.0.join("plugin.js"), "function act() { return []; }").unwrap();
        write(&source.0, &asking(&["example.org"]));
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        p.set_follow(&mut e, "hand-made", true).unwrap();
        assert_eq!(p.actions()[0].0.access, ["network"]);
        let sites = |p: &Plugins| p.entries()[0].manifest.as_ref().unwrap().hosts();
        write(&source.0, &asking(&["example.org", "evil.example.com"]));
        let again = |e: &mut Editor, p: &mut Plugins| {
            let held = p.hold(e).unwrap();
            p.reload(0, "en", Some(&held))
        };
        let why = again(&mut e, &mut p).unwrap_err();
        assert!(why.contains("evil.example.com") && !why.contains("example.org,"), "{why}");
        assert_eq!(sites(&p), ["example.org"]);
        assert_eq!(start(&root).1.entries()[0].manifest.as_ref().unwrap().hosts(), ["example.org"], "nor the next time");
        add(&mut e, &mut p, &source);
        assert_eq!(sites(&p).len(), 2);
        write(&source.0, &asking(&["evil.example.com"]));
        assert!(again(&mut e, &mut p).unwrap());
        assert_eq!(sites(&p), ["evil.example.com"]);
    }

    #[test]
    fn one_without_its_code_says_so() {
        let (source, root) = folders("not-built");
        std::fs::remove_file(source.0.join("code.wasm")).unwrap();
        let why = Candidate::read(&source.0, "en").err().unwrap();
        assert!(why.contains("Its file code.wasm isn't there") && !why.contains("os error"), "{why}");
        assert!(start(&root).1.entries().is_empty());
    }

    #[test]
    fn no_action_turns_a_plugin_on_or_off() {
        let (source, root) = folders("actions");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        let set = |on: bool| ActionCall::new("module.set", json!({ "id": MODULE, "enabled": on }));
        let all = Grants { files: true, network: true };
        assert!(e.run(&set(false)).unwrap_err().contains("Only you"));
        assert!(e.run_as(&set(false), &all, "bot").unwrap_err().contains("Only you"));
        assert!(e.run_id("edit.batch", json!({ "calls": [{ "action": "module.set", "params": { "id": MODULE, "enabled": false } }] })).is_err());
        assert!(has_tool(&e));
        p.set_on(&mut e, "hand-made", false).unwrap();
        assert!(e.run(&set(true)).is_err() && !has_tool(&e));
        assert!(e.actions().iter().all(|a| !a.id.starts_with("plugin.")), "nothing to install or turn on with");
    }

    #[test]
    fn a_followed_one_is_loaded_again_when_saved() {
        let (source, root) = folders("follow");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        let look = |e: &mut Editor, p: &mut Plugins| {
            p.looked = None;
            p.entries[0].seen = None;
            p.follow(e)
        };
        let now = |p: &Plugins| p.entries()[0].manifest.as_ref().unwrap().version.clone();
        write(&source.0, &version("2"));
        assert!(!p.following() && look(&mut e, &mut p).is_empty());
        assert_eq!(now(&p), "1", "not followed: as accepted");
        p.set_follow(&mut e, "hand-made", true).unwrap();
        assert_eq!(look(&mut e, &mut p), ["Hand made"]);
        assert_eq!(now(&p), "2");
        assert!(look(&mut e, &mut p).is_empty(), "once");
        std::fs::write(source.0.join("plugin.json"), "{").unwrap();
        assert!(look(&mut e, &mut p).is_empty());
        assert!(has_tool(&e) && p.entries()[0].reload_error.is_some());
        let mut other = version("3");
        other["id"] = json!("another");
        write(&source.0, &other);
        look(&mut e, &mut p);
        assert!(p.entries()[0].reload_error.as_ref().unwrap().contains("another"));
        write(&source.0, &version("3"));
        assert_eq!(look(&mut e, &mut p).len(), 1);
        assert!(p.entries()[0].reload_error.is_none());
        p.set_on(&mut e, "hand-made", false).unwrap();
        write(&source.0, &version("4"));
        look(&mut e, &mut p);
        assert!(now(&p) == "4" && !has_tool(&e));
        let (e, p) = start(&root);
        assert!(!has_tool(&e) && now(&p) == "4" && matches!(p.entries()[0].state, State::Off));
    }

    #[test]
    fn a_list_that_cant_be_read_runs_nothing() {
        let (source, root) = folders("list");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        for bad in ["{", "[]", r#"{"format":"mapache-plugins/9","plugins":[]}"#, r#"{"type":"FeatureCollection","features":[]}"#] {
            std::fs::write(root.0.join("accepted.json"), bad).unwrap();
            let (mut e, mut p) = start(&root);
            assert!(!has_tool(&e) && p.problem().is_some(), "{bad}");
            add(&mut e, &mut p, &source);
            assert!(has_tool(&e) && p.problem().is_none(), "added again");
        }
    }

    #[test]
    fn the_one_being_tried_stands_in_for_the_users() {
        let (source, root) = folders("trying");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        write(&source.0, &version("2"));
        let mut e = Editor::new();
        let mut p = Plugins::start(&mut e, Some(root.0.clone()), Some(&source.0));
        assert!(has_tool(&e) && p.entries().len() == 2 && p.entries()[0].trying);
        assert_eq!(e.modules().filter(|(m, _)| m.id == MODULE).count(), 1);
        assert!(p.set_on(&mut e, "hand-made", false).is_err());
        p.remove(&mut e, "hand-made").unwrap();
        assert!(has_tool(&e), "the user's went, the one tried stays");
        assert!(start(&root).1.entries().is_empty(), "nothing of it is kept");
    }

    #[test]
    fn the_one_being_tried_is_loaded_again_once_mended() {
        let (source, root) = folders("mended");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        p.set_follow(&mut e, "hand-made", true).unwrap();
        std::fs::write(source.0.join("plugin.json"), "{").unwrap();
        let mut e = Editor::new();
        let mut p = Plugins::start(&mut e, Some(root.0.clone()), Some(&source.0));
        assert!(matches!(p.entries()[0].state, State::Broken(_)) && p.entries()[0].manifest.is_none());
        write(&source.0, &version("2"));
        p.looked = None;
        p.entries[0].seen = None;
        assert_eq!(p.follow(&mut e), ["Hand made"]);
        let versions: Vec<_> = p.entries().iter().map(|e| (e.trying, e.manifest.as_ref().unwrap().version.as_str(), matches!(e.state, State::On(_)))).collect();
        assert_eq!(versions, [(true, "2", true), (false, "1", false)]);
        assert_eq!(e.modules().filter(|(m, _)| m.id == MODULE).count(), 1);
    }

    #[test]
    fn nothing_is_touched_outside_its_folder() {
        for file in ["../source/code.wasm", "/etc/hosts", "", "..", "a/../code.wasm", "a\\code.wasm", "C:code.wasm", "plugin.json"] {
            let mut m = manifest();
            m["file"] = json!(file);
            assert!(Manifest::parse(&m.to_string()).unwrap_err().contains("\"file\""), "{file}");
        }
        let (source, root) = folders("outside");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        let list = std::fs::read_to_string(root.0.join("accepted.json")).unwrap();
        std::fs::write(root.0.join("accepted.json"), list.replace("hand-made", "../hand-made")).unwrap();
        let (_, mut p) = start(&root);
        assert!(p.entries().is_empty() && p.problem().is_some());
        assert!(p.remove(&mut e, "../hand-made").is_err());
    }

    #[test]
    fn a_plugin_that_failed_can_be_turned_on_again() {
        let (source, root) = folders("again");
        std::fs::write(source.0.join("code.wasm"), crate::tests::module("(unreachable)", &[], "")).unwrap();
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.way", json!({ "nodes": [[0.0, 0.0], [0.0, 0.001]], "tags": { "highway": "path" } })).unwrap();
        e.run_id("selection.query", json!({ "query": "highway" })).unwrap();
        let failed = |p: &Plugins| matches!(&p.entries()[0].state, State::On(x) if x.failed());
        for _ in 0..3 {
            assert!(!failed(&p));
            e.run_id("tool.hand-made.trees", json!({})).unwrap_err();
        }
        assert!(failed(&p));
        p.set_on(&mut e, "hand-made", true).unwrap();
        assert!(!failed(&p));
    }

    #[test]
    fn two_windows_keep_what_each_changes() {
        let (source, root) = folders("windows");
        let (mut e, mut p) = start(&root);
        add(&mut e, &mut p, &source);
        let (mut e2, mut p2) = start(&root);
        assert!(has_tool(&e2));
        p.set_on(&mut e, "hand-made", false).unwrap();
        let mut other = manifest();
        other["id"] = json!("another");
        write(&source.0, &other);
        add(&mut e, &mut p, &source);
        p2.set_follow(&mut e2, "hand-made", true).unwrap();
        assert!(!has_tool(&e2), "off there too from then on");
        let ids = |p: &Plugins| p.entries().iter().map(|e| (e.accepted.id.clone(), e.accepted.on, e.accepted.follow)).collect::<Vec<_>>();
        let all = vec![("hand-made".to_string(), false, true), ("another".to_string(), true, false)];
        assert_eq!(ids(&p2), all);
        assert_eq!(ids(&start(&root).1), all);
        write(&source.0, &version("2"));
        p2.looked = None;
        p2.entries[0].seen = None;
        p2.follow(&mut e2);
        p.set_on(&mut e, "another", false).unwrap();
        let (_, p3) = start(&root);
        assert!(p3.entries().iter().all(|e| matches!(e.state, State::Off)), "none \"changed since you added it\"");
        assert_eq!(p3.entries()[0].manifest.as_ref().unwrap().version, "2");
        p.remove(&mut e, "another").unwrap();
        p2.set_on(&mut e2, "hand-made", true).unwrap();
        assert!(p2.set_on(&mut e2, "another", true).is_err());
        assert_eq!(ids(&start(&root).1), [("hand-made".to_string(), true, true)]);
    }

    #[test]
    fn changes_wait_for_one_another() {
        let (source, root) = folders("at-once");
        let folders: Vec<Folder> = (0..6)
            .map(|i| {
                let f = Folder::new(&format!("at-once-{i}"));
                let mut m = manifest();
                m["id"] = json!(format!("p{i}"));
                write(&f.0, &m);
                std::fs::copy(source.0.join("code.wasm"), f.0.join("code.wasm")).unwrap();
                f
            })
            .collect();
        std::thread::scope(|s| {
            for f in &folders {
                s.spawn(|| {
                    let (mut e, mut p) = start(&root);
                    add(&mut e, &mut p, f);
                });
            }
        });
        assert_eq!(start(&root).1.entries().len(), 6);
    }
}

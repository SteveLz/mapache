use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::{Component, Path};
use std::sync::{Mutex, OnceLock, PoisonError};

use mapache_core::query::Query;
use mapache_editor::module::ModuleInfo;
use mapache_editor::ActionSpec;
use mapache_packs::pack::Text;
use mapache_tools::{Category, ParamKind, ParamSpec, ToolInfo};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::runtime::FARTHEST;

pub const FORMAT: &str = "mapache-plugin/1";
pub const API: &str = "0.2";
pub(crate) const FILE: &str = "plugin.json";
const MOST_SITES: usize = 5;
pub(crate) const MOST_CODE: u64 = 8 << 20;
pub(crate) const MOST_MANIFEST: u64 = 256 << 10;
const MOST_ENTRIES: usize = 50;
const MOST_PARAMS: usize = 20;
const MOST_OPTIONS: usize = 200;
const MOST_LANGUAGES: usize = 60;
const MOST_TEXT: usize = 1000;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub api: String,
    pub id: String,
    pub name: Text,
    pub description: Text,
    pub version: String,
    pub author: String,
    pub licence: String,
    #[serde(default)]
    pub homepage: Option<String>,
    pub file: String,
    #[serde(default)]
    pub tools: Vec<ToolEntry>,
    #[serde(default)]
    pub checks: Vec<CheckEntry>,
    #[serde(default)]
    pub actions: Vec<ActionEntry>,
    #[serde(default)]
    pub network: Vec<Site>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionEntry {
    pub id: String,
    pub name: Text,
    pub description: Text,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub review: Option<Review>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    #[serde(default)]
    pub around: Option<Around>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub host: String,
    pub reason: Text,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckEntry {
    pub id: String,
    pub title: Text,
    pub objects: String,
    #[serde(default)]
    pub around: Option<Around>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Around {
    pub query: String,
    pub metres: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolEntry {
    pub id: String,
    pub name: Text,
    pub description: Text,
    #[serde(default)]
    pub icon: Option<String>,
    pub applies: Applies,
    #[serde(default)]
    pub params: Vec<Param>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Applies {
    pub types: Vec<Type>,
    #[serde(default = "one")]
    pub min: usize,
    #[serde(default)]
    pub max: Option<usize>,
    #[serde(default)]
    pub query: Option<String>,
    pub hint: Text,
}

const ICONS: &str = include_str!("../../app/assets/fonts/lucide-codepoints.txt");

fn is_icon(name: &str) -> bool {
    ICONS.lines().filter(|l| !l.starts_with('#')).any(|l| l.split_once(' ').is_some_and(|(n, _)| n == name))
}

fn icon(named: Option<&str>) -> &str {
    named.filter(|i| is_icon(i)).unwrap_or("puzzle")
}

fn one() -> usize {
    1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Type {
    Node,
    Way,
    Relation,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "Map<String, Value>")]
pub struct Param {
    pub name: String,
    pub label: Text,
    pub kind: Kind,
}

impl TryFrom<Map<String, Value>> for Param {
    type Error = String;

    fn try_from(mut fields: Map<String, Value>) -> Result<Param, String> {
        let mut take = |field: &str| fields.remove(field).ok_or_else(|| format!("a parameter has no \"{field}\""));
        let name = take("name")?.as_str().ok_or("a parameter's \"name\" must be a text")?.to_string();
        let label = take("label")?;
        let wrong = |e: serde_json::Error| format!("the parameter \"{name}\": {e}");
        let label = serde_json::from_value(label).map_err(wrong)?;
        let kind = serde_json::from_value(Value::Object(fields)).map_err(wrong)?;
        Ok(Param { name, label, kind })
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Kind {
    Number {
        default: f64,
        min: f64,
        max: f64,
        #[serde(default)]
        unit: String,
    },
    Count { min: u32, max: u32 },
    Bool { default: bool },
    Text {
        #[serde(default)]
        default: String,
    },
    Choice { default: String, options: Vec<Choice> },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub label: Text,
}

pub(crate) fn check_id(what: &str, id: &str) -> Result<(), String> {
    let fine = !id.is_empty() && id.len() <= 64 && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if fine { Ok(()) } else { Err(format!("{what} \"{id}\" must start with a lower-case letter and have only those, digits and hyphens")) }
}

fn keep(s: &str) -> &'static str {
    static KEPT: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = kept.get(s) {
        return k;
    }
    let k: &'static str = Box::leak(s.to_string().into_boxed_str());
    kept.insert(k);
    k
}

fn keep_options(options: Vec<(&'static str, &'static str)>) -> &'static [(&'static str, &'static str)] {
    type Options = &'static [(&'static str, &'static str)];
    static KEPT: OnceLock<Mutex<HashSet<Options>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = kept.get(options.as_slice()) {
        return k;
    }
    let k: Options = Box::leak(options.into_boxed_slice());
    kept.insert(k);
    k
}

fn read_inside(folder: &Path, name: &str, most: u64) -> Result<Vec<u8>, String> {
    let say = |e: std::io::Error| if e.kind() == std::io::ErrorKind::NotFound && name != FILE { crate::messages::no_code(name) } else { format!("{name}: {e}") };
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    let path = folder.join(name).canonicalize().map_err(say)?;
    if !path.starts_with(&root) {
        return Err(format!("{name} is a link out of the plugin's folder"));
    }
    if !path.metadata().map_err(say)?.is_file() {
        return Err(format!("{name} isn't a file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path).and_then(|f| f.take(most + 1).read_to_end(&mut bytes)).map_err(say)?;
    if bytes.len() as u64 > most {
        return Err(format!("{name} is too large (over {} KB)", most >> 10));
    }
    Ok(bytes)
}

impl Manifest {
    pub(crate) fn text(folder: &Path) -> Result<String, String> {
        String::from_utf8(read_inside(folder, FILE, MOST_MANIFEST)?).map_err(|_| format!("{FILE}: it isn't UTF-8 text"))
    }

    pub fn parse(text: &str) -> Result<Manifest, String> {
        Manifest::parse_text(text).map_err(|e| format!("{FILE}: {e}"))
    }

    fn parse_text(text: &str) -> Result<Manifest, String> {
        #[derive(Deserialize)]
        struct Head {
            format: String,
            api: String,
        }
        let head: Head = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if head.format != FORMAT {
            return Err(format!("\"format\" is \"{}\", and this Mapache reads \"{FORMAT}\"", head.format));
        }
        if head.api != API {
            return Err(format!("made for version {} of the plugin interface, and this Mapache has {API}", head.api));
        }
        let m: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> Result<(), String> {
        check_id("the plugin's id", &self.id)?;
        let plain = Path::new(&self.file).components().all(|c| matches!(c, std::path::Component::Normal(_)));
        if !plain || self.file.is_empty() || self.file.contains(['\\', ':']) || self.file.eq_ignore_ascii_case(FILE) {
            return Err(format!("\"file\" is \"{}\", which isn't a file of its folder", self.file));
        }
        if self.tools.is_empty() && self.checks.is_empty() && self.actions.is_empty() {
            return Err("it lists no tools, no checks and no actions".into());
        }
        if self.actions.is_empty() != self.network.is_empty() {
            return Err("\"actions\" and \"network\" go together: the sites its actions connect to".into());
        }
        if self.network.len() > MOST_SITES {
            return Err(format!("\"network\" has more than {MOST_SITES} sites"));
        }
        for s in &self.network {
            crate::net::check_host(&s.host).map_err(|e| format!("\"network\": {e}"))?;
        }
        self.check_sizes()?;
        if self.homepage.as_ref().is_some_and(|h| !h.starts_with("https://")) {
            return Err("\"homepage\" isn't an https:// address".into());
        }
        for (what, t) in self.texts() {
            if t.0.get("en").is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("{what} has no English text (\"en\")"));
            }
        }
        let mut ids = BTreeSet::new();
        for t in &self.tools {
            check_id("a tool's id", &t.id)?;
            if !ids.insert(&t.id) {
                return Err(format!("two tools are called \"{}\"", t.id));
            }
            t.check().map_err(|e| format!("tool \"{}\": {e}", t.id))?;
        }
        let mut ids = BTreeSet::new();
        for c in &self.checks {
            check_id("a check's id", &c.id)?;
            if !ids.insert(&c.id) {
                return Err(format!("two checks are called \"{}\"", c.id));
            }
            c.check().map_err(|e| format!("check \"{}\": {e}", c.id))?;
        }
        let mut ids = BTreeSet::new();
        for a in &self.actions {
            check_id("an action's id", &a.id)?;
            if !ids.insert(&a.id) {
                return Err(format!("two actions are called \"{}\"", a.id));
            }
            if let Some(around) = a.review.as_ref().and_then(|r| r.around.as_ref()) {
                around.check().map_err(|e| format!("action \"{}\": \"review\": {e}", a.id))?;
            }
        }
        Ok(())
    }

    fn check_sizes(&self) -> Result<(), String> {
        let few = |what: &str, n: usize, most: usize| if n > most { Err(format!("{what}: {n}, over {most}")) } else { Ok(()) };
        few("\"tools\"", self.tools.len(), MOST_ENTRIES)?;
        few("\"checks\"", self.checks.len(), MOST_ENTRIES)?;
        few("\"actions\"", self.actions.len(), MOST_ENTRIES)?;
        for t in &self.tools {
            few(&format!("tool \"{}\": \"params\"", t.id), t.params.len(), MOST_PARAMS)?;
            for p in &t.params {
                if let Kind::Choice { options, .. } = &p.kind {
                    few(&format!("tool \"{}\": the options of \"{}\"", t.id, p.name), options.len(), MOST_OPTIONS)?;
                }
            }
        }
        few("languages", self.languages().len(), MOST_LANGUAGES)?;
        let fine = |what: &str, s: &str| {
            if s.chars().any(crate::messages::is_odd) {
                return Err(format!("{what} has a character that isn't shown, or a line break"));
            }
            few(&format!("characters of {what}"), s.chars().count(), MOST_TEXT)
        };
        for (what, t) in self.texts() {
            for (lang, s) in &t.0 {
                fine(&what, lang)?;
                fine(&what, s)?;
            }
        }
        let icons = self.tools.iter().filter_map(|t| t.icon.as_ref()).chain(self.actions.iter().filter_map(|a| a.icon.as_ref())).map(|i| ("\"icon\"", i));
        let own = [("\"version\"", &self.version), ("\"author\"", &self.author), ("\"licence\"", &self.licence), ("\"file\"", &self.file)];
        for (what, s) in own.into_iter().chain(self.homepage.as_ref().map(|h| ("\"homepage\"", h))).chain(icons) {
            fine(what, s)?;
        }
        for p in self.tools.iter().flat_map(|t| &t.params) {
            fine("a parameter's name", &p.name)?;
            match &p.kind {
                Kind::Number { unit, .. } => fine("a parameter's unit", unit)?,
                Kind::Text { default } => fine("a parameter's default", default)?,
                Kind::Choice { default, options } => {
                    fine("a parameter's default", default)?;
                    options.iter().try_for_each(|o| fine("an option's value", &o.value))?;
                }
                Kind::Count { .. } | Kind::Bool { .. } => {}
            }
        }
        Ok(())
    }

    fn texts(&self) -> Vec<(String, &Text)> {
        let mut out = vec![("\"name\"".to_string(), &self.name), ("\"description\"".to_string(), &self.description)];
        out.extend(self.checks.iter().map(|c| (format!("check \"{}\": \"title\"", c.id), &c.title)));
        out.extend(self.network.iter().map(|s| (format!("the \"reason\" of \"{}\"", s.host), &s.reason)));
        out.extend(self.actions.iter().flat_map(|a| [(format!("action \"{}\": \"name\"", a.id), &a.name), (format!("action \"{}\": \"description\"", a.id), &a.description)]));
        for t in &self.tools {
            let of = |what: &str| format!("tool \"{}\": {what}", t.id);
            out.extend([(of("\"name\""), &t.name), (of("\"description\""), &t.description), (of("\"hint\""), &t.applies.hint)]);
            for p in &t.params {
                out.push((of(&format!("the label of \"{}\"", p.name)), &p.label));
                if let Kind::Choice { options, .. } = &p.kind {
                    out.extend(options.iter().map(|o| (of(&format!("the label of \"{}\"", o.value)), &o.label)));
                }
            }
        }
        out
    }

    pub fn languages(&self) -> BTreeSet<String> {
        self.texts().into_iter().flat_map(|(_, t)| t.0.keys().cloned()).collect()
    }

    pub fn code(&self, folder: &Path) -> Result<Vec<u8>, String> {
        let file = Path::new(&self.file);
        if self.file.is_empty() || !file.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("\"file\" must be a path inside the plugin's folder, not \"{}\"", self.file));
        }
        read_inside(folder, &self.file, MOST_CODE)
    }

    pub(crate) fn module_info(&self, lang: &str) -> ModuleInfo {
        ModuleInfo { id: keep(&crate::module_id(&self.id)), name: keep(self.name.get(lang).unwrap_or_default()), description: keep(self.description.get(lang).unwrap_or_default()), opt_in: true, early: true }
    }

    pub fn hosts(&self) -> Vec<String> {
        self.network.iter().map(|s| s.host.clone()).collect()
    }

    pub(crate) fn action_specs(&self, lang: &str) -> Vec<ActionSpec> {
        let text = |t: &Text| t.get(lang).unwrap_or_default().to_string();
        self.actions
            .iter()
            .map(|a| {
                let area = [("bbox", "the area: min_lat, min_lon, max_lat, max_lon (in the app: what the map shows, if left out)", false)];
                let spec = ActionSpec::new(&crate::action_id(&self.id, &a.id), &text(&a.name), "Plugins", icon(a.icon.as_deref()), &text(&a.description), &area);
                ActionSpec { access: vec!["network".into()], plugin: Some(self.id.clone()), ..spec }
            })
            .collect()
    }

    pub(crate) fn unknown_icons(&self) -> Vec<&str> {
        let named = self.tools.iter().filter_map(|t| t.icon.as_deref()).chain(self.actions.iter().filter_map(|a| a.icon.as_deref()));
        named.filter(|i| !is_icon(i)).collect()
    }

    pub(crate) fn check_codes(&self) -> Vec<&'static str> {
        self.checks.iter().map(|c| keep(&format!("{}/{}", self.id, c.id))).collect()
    }

    pub(crate) fn check_titles(&self, lang: &str) -> Vec<&'static str> {
        self.checks.iter().map(|c| keep(c.title.get(lang).unwrap_or_default())).collect()
    }

    pub(crate) fn tool_infos(&self, lang: &str) -> Vec<ToolInfo> {
        let text = |t: &Text| keep(t.get(lang).unwrap_or_default());
        self.tools
            .iter()
            .map(|t| ToolInfo {
                id: keep(&format!("{}.{}", self.id, t.id)),
                icon: keep(icon(t.icon.as_deref())),
                name: text(&t.name),
                description: text(&t.description),
                category: Category::Geometry,
                shortcut: None,
                params: t
                    .params
                    .iter()
                    .map(|p| ParamSpec {
                        name: keep(&p.name),
                        label: text(&p.label),
                        kind: match &p.kind {
                            Kind::Number { default, min, max, unit } => ParamKind::Number { default: *default, min: *min, max: *max, unit: keep(unit) },
                            Kind::Count { min, max } => ParamKind::Count { min: *min, max: *max, step: 1 },
                            Kind::Bool { default } => ParamKind::Bool { default: *default },
                            Kind::Text { default } => ParamKind::Text { default: keep(default) },
                            Kind::Choice { default, options } => ParamKind::Choice { default: keep(default), options: keep_options(options.iter().map(|o| (keep(&o.value), text(&o.label))).collect()) },
                        },
                    })
                    .collect(),
            })
            .collect()
    }
}

impl CheckEntry {
    fn check(&self) -> Result<(), String> {
        check_search("objects", &self.objects)?;
        self.around.as_ref().map_or(Ok(()), Around::check)
    }
}

impl Around {
    fn check(&self) -> Result<(), String> {
        check_search("query", &self.query)?;
        if (1.0..=FARTHEST).contains(&self.metres) { Ok(()) } else { Err(format!("\"metres\" goes from 1 to {FARTHEST}")) }
    }

    pub(crate) fn search(&self) -> Result<(Query, f64), String> {
        Ok((Query::parse_foreign(&self.query)?, self.metres))
    }
}

fn check_search(what: &str, query: &str) -> Result<(), String> {
    if query.trim().is_empty() {
        return Err(format!("\"{what}\" is empty"));
    }
    Query::parse_foreign(query).map(|_| ()).map_err(|e| format!("\"{what}\": {e}"))
}

impl ToolEntry {
    fn check(&self) -> Result<(), String> {
        let a = &self.applies;
        if a.types.is_empty() {
            return Err("\"types\" is empty: it would never apply".into());
        }
        if a.min == 0 || a.max.is_some_and(|m| m < a.min) {
            return Err("\"min\" must be at least 1, and \"max\" not under it".into());
        }
        if let Some(q) = &a.query {
            Query::parse_foreign(q).map_err(|e| format!("\"query\": {e}"))?;
        }
        let mut names = BTreeSet::new();
        for p in &self.params {
            if p.name.is_empty() || !names.insert(&p.name) {
                return Err(format!("the parameter name \"{}\" is empty or there twice", p.name));
            }
            let fine = match &p.kind {
                Kind::Number { default, min, max, .. } => min <= default && default <= max,
                Kind::Count { min, max } => min <= max,
                Kind::Choice { default, options } => options.iter().any(|o| o.value == *default),
                Kind::Bool { .. } | Kind::Text { .. } => true,
            };
            if !fine {
                return Err(format!("the parameter \"{}\" has a default out of its values, or no values", p.name));
            }
        }
        Ok(())
    }
}

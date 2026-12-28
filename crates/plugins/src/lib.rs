mod adapter;
mod address;
#[cfg(test)]
mod dts;
mod geometry;
mod kept;
pub mod manifest;
mod messages;
mod net;
mod runtime;
mod store;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use mapache_core::query::Query;
use mapache_core::DataSet;
use mapache_editor::module::{Module, ModuleInfo};
use mapache_editor::{ActionSpec, CheckJob, Detached, ReviewJob, Validated};
use serde_json::Value;
use mapache_tools::{Tool, ToolInfo};

pub use address::Address;
pub use manifest::{Manifest, API};
pub use runtime::{Level, Line};
pub use store::{folder, Accepted, Candidate, Entry, Plugins, Source, State};

const FRAME: u64 = 16;

pub const FOLDER_VAR: &str = "MAPACHE_PLUGIN";

struct Names {
    module: ModuleInfo,
    tools: Vec<ToolInfo>,
    checks: Vec<&'static str>,
    actions: Vec<ActionSpec>,
}

type Searches = (Query, Option<(Query, f64)>);

struct Loaded {
    manifest: Manifest,
    names: BTreeMap<String, Names>,
    codes: Vec<&'static str>,
    searches: Vec<Searches>,
    reviews: Vec<Option<Option<(Query, f64)>>>,
    lang: RwLock<String>,
    slow: Vec<AtomicBool>,
    held: AtomicU64,
    code: runtime::Code,
}

impl Loaded {
    fn lang(&self) -> String {
        self.lang.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn copied_in(&self, took: Duration, whose: &str, less: &str) {
        let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        if ms > self.held.fetch_max(ms, Ordering::Relaxed) {
            self.code.note(Level::Warning, &format!("copying what its {whose} ask for held the interface for {ms} ms: {less}"));
        }
    }

    fn names(&self) -> &Names {
        self.names.get(&self.lang()).unwrap_or_else(|| &self.names["en"])
    }
}

fn module_id(plugin: &str) -> String {
    format!("plugin.{plugin}")
}

#[derive(Clone)]
pub struct Plugin(Arc<Loaded>);

impl Plugin {
    pub fn load(folder: &Path, lang: &str) -> Result<Plugin, String> {
        Plugin::tried(&store::Files::read(folder)?, lang)
    }

    fn tried(files: &store::Files, lang: &str) -> Result<Plugin, String> {
        let plugin = Plugin::new(files, lang)?;
        plugin.try_out()?;
        Ok(plugin)
    }

    fn try_out(&self) -> Result<(), String> {
        self.0.code.try_out().map_err(|e| format!("{}: {e}", self.manifest().file))
    }

    fn new(files: &store::Files, lang: &str) -> Result<Plugin, String> {
        let manifest = files.manifest.clone();
        let code = runtime::Code::load(&manifest.id, &manifest.file, &files.code, runtime::Brings { tools: !manifest.tools.is_empty(), checks: !manifest.checks.is_empty(), actions: !manifest.actions.is_empty(), reviews: manifest.actions.iter().any(|a| a.review.is_some()) }).map_err(|e| format!("{}: {e}", manifest.file))?;
        let names = manifest.languages().into_iter().map(|l| (l.clone(), Names { module: manifest.module_info(&l), tools: manifest.tool_infos(&l), checks: manifest.check_titles(&l), actions: manifest.action_specs(&l) })).collect();
        let searches = manifest.checks.iter().map(|c| Ok((Query::parse_foreign(&c.objects)?, c.around.as_ref().map(manifest::Around::search).transpose()?))).collect::<Result<_, String>>()?;
        let reviews = manifest.actions.iter().map(|a| a.review.as_ref().map(|r| r.around.as_ref().map(manifest::Around::search).transpose()).transpose()).collect::<Result<_, String>>()?;
        for icon in manifest.unknown_icons() {
            code.note(Level::Warning, &format!("there is no icon \"{icon}\", so a puzzle piece is shown: the names are at https://lucide.dev/icons"));
        }
        let plugin = Plugin(Arc::new(Loaded { held: AtomicU64::new(FRAME), slow: manifest.tools.iter().map(|_| AtomicBool::new(false)).collect(), codes: manifest.check_codes(), searches, reviews, manifest, names, lang: RwLock::new(lang.to_string()), code }));
        plugin.0.code.set_name(plugin.0.names().module.name);
        Ok(plugin)
    }

    pub fn manifest(&self) -> &Manifest {
        &self.0.manifest
    }

    pub fn answer_with(&self, answers: std::collections::HashMap<String, String>) {
        self.0.code.answer_with(answers);
    }

    pub fn log(&self) -> Vec<Line> {
        self.0.code.log()
    }

    pub fn stopped(&self) -> Vec<String> {
        use runtime::Kind::{Action, Check, Review, Tool};
        let (m, names, code) = (&self.0.manifest, self.0.names(), &self.0.code);
        let tools = m.tools.iter().zip(&names.tools).filter(|(t, _)| code.is_off(Tool, &t.id)).map(|(_, n)| n.name.to_string());
        let checks = m.checks.iter().zip(&names.checks).filter(|(c, _)| code.is_off(Check, &c.id)).map(|(_, n)| n.to_string());
        let actions = m.actions.iter().zip(&names.actions).filter(|(a, _)| code.is_off(Action, &a.id) || code.is_off(Review, &a.id)).map(|(_, n)| n.name.clone());
        tools.chain(checks).chain(actions).collect()
    }

    pub fn failed(&self) -> bool {
        let m = &self.0.manifest;
        self.stopped().len() == m.tools.len() + m.checks.len() + m.actions.len()
    }
}

pub fn action_id(plugin: &str, action: &str) -> String {
    format!("{}.{action}", module_id(plugin))
}

pub fn from_env() -> Option<PathBuf> {
    std::env::var_os(FOLDER_VAR).filter(|f| !f.is_empty()).map(PathBuf::from)
}

impl Module for Plugin {
    fn info(&self) -> ModuleInfo {
        self.0.names().module.clone()
    }

    fn tools(&self) -> Vec<Box<dyn Tool>> {
        (0..self.0.manifest.tools.len()).map(|i| Box::new(adapter::PluginTool::new(self.0.clone(), i)) as Box<dyn Tool>).collect()
    }

    fn actions(&self) -> Vec<ActionSpec> {
        self.0.names().actions.clone()
    }

    fn action_job(&self, id: &str, params: &Value) -> Option<Detached> {
        adapter::action_job(&self.0, id, params)
    }

    fn review_job(&self, id: &str, found: &Value, ds: &DataSet) -> Option<ReviewJob> {
        adapter::review_job(&self.0, id, found, ds)
    }

    fn check_job(&self, validated: &Validated) -> Option<CheckJob> {
        adapter::check_job(&self.0, validated)
    }

    fn has_check_jobs(&self) -> bool {
        !self.0.codes.is_empty()
    }

    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        self.0.codes.iter().copied().zip(self.0.names().checks.iter().copied()).collect()
    }

    fn only_by_user(&self) -> bool {
        true
    }

    fn set_language(&self, lang: &str) {
        *self.0.lang.write().unwrap_or_else(|e| e.into_inner()) = lang.to_string();
        self.0.code.set_name(self.0.names().module.name);
    }
}

mod adapter;
pub mod manifest;
mod messages;
mod net;
mod runtime;
mod store;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

use mapache_core::query::Query;
use mapache_editor::module::{Module, ModuleInfo};
use mapache_editor::{ActionSpec, CheckJob, Detached, Validated};
use serde_json::Value;
use mapache_tools::{Tool, ToolInfo};

pub use manifest::Manifest;
pub use runtime::{Level, Line};
pub use store::{folder, Accepted, Candidate, Entry, Plugins, State};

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
    lang: RwLock<String>,
    slow: Vec<AtomicBool>,
    code: runtime::Code,
}

impl Loaded {
    fn lang(&self) -> String {
        self.lang.read().unwrap_or_else(|e| e.into_inner()).clone()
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
        let code = runtime::Code::load(&manifest.id, &manifest.file, &files.code, runtime::Brings { tools: !manifest.tools.is_empty(), checks: !manifest.checks.is_empty(), actions: !manifest.actions.is_empty() }).map_err(|e| format!("{}: {e}", manifest.file))?;
        let names = manifest.languages().into_iter().map(|l| (l.clone(), Names { module: manifest.module_info(&l), tools: manifest.tool_infos(&l), checks: manifest.check_titles(&l), actions: manifest.action_specs(&l) })).collect();
        let searches = manifest.checks.iter().map(|c| Ok((Query::parse_foreign(&c.objects)?, c.around.as_ref().map(|a| Ok::<_, String>((Query::parse_foreign(&a.query)?, a.metres))).transpose()?))).collect::<Result<_, String>>()?;
        Ok(Plugin(Arc::new(Loaded { slow: manifest.tools.iter().map(|_| AtomicBool::new(false)).collect(), codes: manifest.check_codes(), searches, manifest, names, lang: RwLock::new(lang.to_string()), code })))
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

    pub fn failed(&self) -> bool {
        self.0.code.stopped().is_err()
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
    }
}

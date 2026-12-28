//! What a Mapache plugin written in Rust starts from.
//!
//! Write a type with [`Plugin`], for the tools, checks and actions
//! `plugin.json` lists, and hand it to [`plugin!`]:
//!
//! ```ignore
//! use mapache_plugin::{Edit, Outcome, Plugin};
//!
//! struct Benches;
//! mapache_plugin::plugin!(Benches);
//!
//! impl Plugin for Benches {
//!     fn run(_tool: &str, selection: &[String], _params: &str) -> Result<Outcome, String> {
//!         let edits = selection.iter().map(|id| Edit::SetTag((id.clone(), "backrest".into(), Some("yes".into()))));
//!         Ok(Outcome { edits: edits.collect(), ..Outcome::default() })
//!     }
//! }
//! ```
//!
//! What it can ask of Mapache is in [`host`], its measures and places in
//! [`geometry`], and the network, for an action, in [`net`]; all of it is
//! explained in `api/plugin.wit`.

/// Made from the interface, `api/plugin.wit`.
#[doc(hidden)]
#[allow(missing_docs)]
pub mod bindings {
    wit_bindgen::generate!({
        path: "../api",
        inline: "
            package mapache:sdk;
            world plugin {
                include mapache:plugin/tool-plugin@0.2.0;
                include mapache:plugin/check-plugin@0.2.0;
                include mapache:plugin/action-plugin@0.2.0;
                include mapache:plugin/review-plugin@0.2.0 with { area as reviewed-area, finding as reviewed-finding }
            }
        ",
        world: "mapache:sdk/plugin",
        generate_all,
        pub_export_macro: true,
        default_bindings_module: "mapache_plugin::bindings",
    });
}

pub use bindings::mapache::plugin::types::{Area, Edit, Finding, Fix, Issue, Member, Object, Outcome, Place, Reviewed, Severity, Tag};
pub use bindings::mapache::plugin::{geometry, host, net};

/// What a plugin does. Write the functions it needs: `run` for tools,
/// `check` for checks, `act` for actions. An error is a message for the user.
pub trait Plugin {
    /// Run a tool on the selected objects. `params` has a value for each
    /// parameter in `plugin.json`: read it with [`read_params`].
    fn run(tool: &str, _selection: &[String], _params: &str) -> Result<Outcome, String> {
        Err(format!("The plugin has no tool \"{tool}\""))
    }

    /// Look at some of the objects a check asks for. Mapache calls it until
    /// all were seen.
    fn check(check: &str, _objects: &[Object]) -> Result<Vec<Issue>, String> {
        Err(format!("The plugin has no check \"{check}\""))
    }

    /// Ask the plugin's sites about a part of the map ([`net::fetch`]). It
    /// has none of the open data. `params` is empty for now.
    fn act(action: &str, _area: Area, _params: &str) -> Result<Vec<Finding>, String> {
        Err(format!("The plugin has no action \"{action}\""))
    }

    /// Look at some of what an action found beside the open data: those that
    /// still stand, with a fix if there is one. It has no network. Mapache
    /// calls it for the actions that have a `review` in `plugin.json`.
    fn review(action: &str, _area: Area, _findings: &[Finding], _params: &str) -> Result<Vec<Reviewed>, String> {
        Err(format!("The plugin doesn't review what \"{action}\" finds"))
    }
}

/// Make a type with [`Plugin`] the plugin of this library.
#[macro_export]
macro_rules! plugin {
    ($plugin:ty) => {
        struct MapachePlugin;
        impl $crate::bindings::Guest for MapachePlugin {
            fn run(tool: String, selection: Vec<String>, params: String) -> Result<$crate::Outcome, String> {
                $crate::log_crashes();
                <$plugin as $crate::Plugin>::run(&tool, &selection, &params)
            }
            fn check(check: String, objects: Vec<$crate::Object>) -> Result<Vec<$crate::Issue>, String> {
                $crate::log_crashes();
                <$plugin as $crate::Plugin>::check(&check, &objects)
            }
            fn act(action: String, area: $crate::Area, params: String) -> Result<Vec<$crate::Finding>, String> {
                $crate::log_crashes();
                <$plugin as $crate::Plugin>::act(&action, area, &params)
            }
            fn review(action: String, area: $crate::Area, findings: Vec<$crate::Finding>, params: String) -> Result<Vec<$crate::Reviewed>, String> {
                $crate::log_crashes();
                <$plugin as $crate::Plugin>::review(&action, area, &findings, &params)
            }
        }
        $crate::bindings::export!(MapachePlugin with_types_in $crate::bindings);
    };
}

/// A crash says where it was, in the plugin's log.
#[doc(hidden)]
pub fn log_crashes() {
    std::panic::set_hook(Box::new(|crash| host::log(host::Level::Error, &crash.to_string())));
}

/// A tool's parameters, as a type of yours with `#[derive(Deserialize)]`.
/// A `count` left empty is `null`: an `Option`.
pub fn read_params<T: serde::de::DeserializeOwned>(params: &str) -> Result<T, String> {
    serde_json::from_str(params).map_err(|e| e.to_string())
}

/// No edits, the selection as it was and nothing said.
impl Default for Outcome {
    fn default() -> Outcome {
        Outcome { edits: Vec::new(), select: Vec::new(), message: None }
    }
}

impl Reviewed {
    /// That a finding still stands, as it is: its place in the list given.
    pub fn stands(finding: usize) -> Reviewed {
        Reviewed { finding: finding as u32, title: None, detail: None, severity: None, ids: None, at: None, fix: None }
    }
}

impl Tag {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Tag {
        Tag { key: key.into(), value: value.into() }
    }
}

impl Object {
    /// The value of one of its tags.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.key == key).map(|t| t.value.as_str())
    }

    /// Where all its nodes are, or none if some weren't downloaded.
    pub fn line(&self) -> Option<Vec<Place>> {
        self.places.iter().copied().collect()
    }
}

//! Trees along a line: a Mapache plugin with one tool.
//!
//! Build it with
//!
//!     cargo build --release --target wasm32-unknown-unknown
//!
//! What the tool is called, the selection it takes and its parameters are
//! in `plugin.json`. Here is only what it does: it looks at the selected
//! line and answers with the trees to add. Mapache checks them, previews
//! them and adds them as one step the user can undo.

use mapache_plugin::{Edit, Outcome, Place, Plugin, Tag, host, read_params};

/// The most trees at once.
const MOST: f64 = 500.0;
/// How near a node of the line a tree may be, in metres. Two nodes in the
/// same place look like a mistake.
const CLEAR: f64 = 0.1;

/// The parameters, as `plugin.json` lists them. Mapache always sends all
/// of them.
#[derive(serde::Deserialize)]
struct Params {
    /// How many trees, or none to work it out from `spacing`.
    count: Option<u32>,
    spacing: f64,
}

struct TreeRow;
mapache_plugin::plugin!(TreeRow);

impl Plugin for TreeRow {
    fn run(_tool: &str, selection: &[String], params: &str) -> Result<Outcome, String> {
        let params: Params = read_params(params)?;
        let way = host::get(selection).pop().ok_or("The line isn't there any more")?;
        let line = way.line().ok_or("Download the whole line first")?;

        let length: f64 = line.windows(2).map(|s| host::distance(s[0], s[1])).sum();
        let count = params.count.map_or(length / params.spacing, f64::from).round().clamp(1.0, MOST);
        // Half a gap at each end, so that a row goes on evenly in the next.
        let gap = length / count;
        if gap < 4.0 * CLEAR {
            return Err("The line is too short for so many trees".into());
        }

        let mut outcome = Outcome { edits: Vec::new(), select: Vec::new() };
        for i in 0..count as u32 {
            let at = tree(&line, gap * (f64::from(i) + 0.5)).ok_or("The line has no length")?;
            let id = format!("new:{}", i + 1);
            outcome.select.push(id.clone());
            outcome.edits.push(Edit::AddNode((id, at, vec![Tag::new("natural", "tree")])));
        }
        Ok(outcome)
    }
}

/// The place `metres` along the line, or just past a node that is there.
fn tree(line: &[Place], metres: f64) -> Option<Place> {
    let at = host::along(line, metres)?;
    if line.iter().all(|&node| host::distance(node, at) >= CLEAR) { Some(at) } else { host::along(line, metres + 2.0 * CLEAR) }
}

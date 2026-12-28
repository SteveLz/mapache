use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use mapache_core::query::{Key, Query};
use mapache_core::{geodesy, plane, BBox, DataSet, LatLon, NodeIdx, OsmId, Prim, WayIdx};
use wasmtime::component::{Component, HasSelf, InstancePre, Linker};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap, UpdateDeadline};

use crate::messages;
use crate::net::{Answers, Net};

mod tool_world {
    wasmtime::component::bindgen!({
        path: "../../plugins/api",
        world: "tool-plugin",
        imports: { default: trappable },
    });
}
mod check_world {
    wasmtime::component::bindgen!({
        path: "../../plugins/api",
        world: "check-plugin",
        with: {
            "mapache:plugin/types@0.2.0": super::tool_world::mapache::plugin::types,
            "mapache:plugin/host@0.2.0": super::tool_world::mapache::plugin::host,
            "mapache:plugin/geometry@0.2.0": super::tool_world::mapache::plugin::geometry,
        },
    });
}
mod action_world {
    wasmtime::component::bindgen!({
        path: "../../plugins/api",
        world: "action-plugin",
        with: {
            "mapache:plugin/types@0.2.0": super::tool_world::mapache::plugin::types,
            "mapache:plugin/host@0.2.0": super::tool_world::mapache::plugin::host,
            "mapache:plugin/geometry@0.2.0": super::tool_world::mapache::plugin::geometry,
        },
    });
}
mod review_world {
    wasmtime::component::bindgen!({
        path: "../../plugins/api",
        world: "review-plugin",
        with: {
            "mapache:plugin/types@0.2.0": super::tool_world::mapache::plugin::types,
            "mapache:plugin/host@0.2.0": super::tool_world::mapache::plugin::host,
            "mapache:plugin/geometry@0.2.0": super::tool_world::mapache::plugin::geometry,
        },
    });
}
use action_world::mapache::plugin::net;
use action_world::{ActionPlugin, ActionPluginPre};
use check_world::{CheckPlugin, CheckPluginPre};
use review_world::{ReviewPlugin, ReviewPluginPre};
pub(crate) use tool_world::mapache::plugin::geometry;
use tool_world::mapache::plugin::{host, types};
use tool_world::{ToolPlugin, ToolPluginPre};
pub use host::Level;
pub use types::{Area, Edit, Finding, Fix, Issue, Member, Outcome, Place, Reviewed, Severity, Tag};
use types::Object;

const ENGINE: &[u8] = include_bytes!("../engine/engine.wasm");

const TIME: Duration = Duration::from_secs(1);
pub const PREVIEW_TIME: Duration = Duration::from_millis(250);
const CHECK_TIME: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
const BATCH: usize = 256;
const BATCH_SIZE: usize = 8 << 20;
const ACTION_TIME: Duration = CHECK_TIME;
pub const FARTHEST: f64 = 1000.0;
const QUERIES: usize = 64;
const KEYS: usize = 100;
pub(crate) const MOST_FOUND: usize = 10_000;
const TICK: Duration = Duration::from_millis(10);
const LOOK: u64 = 5;
pub const MOST_ISSUES: usize = 10_000;
const MOST_NAMED: usize = 200_000;
pub const MOST_TEXT: usize = 1000;
pub(crate) const MOST_LABEL: usize = 100;
const MEMORY: usize = 64 << 20;
const JS_ERRORS: [&str; 6] = ["TypeError", "ReferenceError", "RangeError", "SyntaxError", "URIError", "InternalError"];
const FAILURES: u32 = 3;
const LOG_LINES: usize = 200;
const LOG_CHARS: usize = 2000;

#[derive(Clone, Debug)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

struct Log {
    plugin: String,
    lines: Mutex<VecDeque<Line>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Log {
    fn add(&self, level: Level, text: &str) {
        let text = messages::clean_lines(text, LOG_CHARS);
        let said = match level {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        };
        eprintln!("plugin {}: {said}: {text}", self.plugin);
        let mut lines = lock(&self.lines);
        if lines.len() == LOG_LINES {
            lines.pop_front();
        }
        lines.push_back(Line { level, text });
    }
}

pub(crate) struct State {
    ds: DataSet,
    reach: Option<f64>,
    lang: String,
    net: Option<Net>,
    until: Instant,
    stop: Arc<AtomicBool>,
    queries: HashMap<String, Query>,
    log: Arc<Log>,
    limits: StoreLimits,
}

impl State {
    pub(crate) fn is_over(&self) -> bool {
        let waited = self.net.as_ref().map_or(Duration::ZERO, |n| n.waited);
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.until + waited
    }

    pub(crate) fn on_time(&self) -> wasmtime::Result<()> {
        if self.is_over() { Err(Trap::Interrupt.into()) } else { Ok(()) }
    }
}

fn how_far(ds: &DataSet, w: WayIdx, flat: &geodesy::Flat) -> Option<f64> {
    let pieces = ds.way(w).nodes.windows(2).filter_map(|s| {
        let known = |n: NodeIdx| (!ds.meta(Prim::Node(n)).is_incomplete()).then(|| flat.to_xy(ds.coord(n)));
        plane::nearest_on_line(&[known(s[0])?, known(s[1])?], [0.0, 0.0]).map(|x| x.dist)
    });
    pieces.min_by(f64::total_cmp)
}

fn covered(b: &BBox, by: &[BBox], on_time: impl Fn() -> wasmtime::Result<()>) -> wasmtime::Result<bool> {
    let mut left = vec![b.swne()];
    for c in by {
        on_time()?;
        let [cs, cw, cn, ce] = c.swne();
        left = left
            .into_iter()
            .flat_map(|[s, w, n, e]| {
                if cs >= n || cn <= s || cw >= e || ce <= w {
                    return vec![[s, w, n, e]];
                }
                let (low, high) = (s.max(cs), n.min(cn));
                let parts = [[s, w, cs, e], [cn, w, n, e], [low, w, high, cw], [low, ce, high, e]];
                parts.into_iter().filter(|[s, w, n, e]| n > s && e > w).collect()
            })
            .collect();
        if left.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn place(ds: &DataSet, n: NodeIdx) -> Option<Place> {
    let at = (!ds.meta(Prim::Node(n)).is_incomplete()).then(|| ds.coord(n))?;
    Some(Place { lat: at.lat(), lon: at.lon() })
}

fn object(ds: &DataSet, p: Prim) -> Object {
    let id = |p| ds.osm_id(p).to_string();
    let meta = ds.meta(p);
    let mut o = Object {
        id: id(p),
        tags: ds.tag_vec(p).into_iter().map(|(key, value)| Tag { key, value }).collect(),
        nodes: Vec::new(),
        places: Vec::new(),
        members: Vec::new(),
        edited: meta.is_new() || meta.is_modified(),
        incomplete: meta.is_incomplete(),
    };
    match p {
        Prim::Node(n) => o.places.push(place(ds, n)),
        Prim::Way(w) => {
            let nodes = &ds.way(w).nodes;
            o.nodes = nodes.iter().map(|&n| id(Prim::Node(n))).collect();
            o.places = nodes.iter().map(|&n| place(ds, n)).collect();
        }
        Prim::Relation(r) => o.members = ds.relation(r).members.iter().map(|m| Member { id: id(m.prim), role: ds.str(m.role).to_string() }).collect(),
    }
    o
}

fn listed(e: &Edit) -> usize {
    1 + match e {
        Edit::SetTag(_) | Edit::MoveNode(_) | Edit::Delete(_) => 0,
        Edit::AddNode((_, _, tags)) => tags.len(),
        Edit::AddWay((_, nodes, tags)) => nodes.len() + tags.len(),
        Edit::AddRelation((_, members, tags)) => members.len() + tags.len(),
        Edit::SetNodes((_, nodes)) => nodes.len(),
        Edit::SetMembers((_, members)) => members.len(),
    }
}

fn size(o: &Object) -> usize {
    let texts = o.tags.iter().map(|t| 16 + t.key.len() + t.value.len()).chain(o.nodes.iter().map(|n| 8 + n.len())).chain(o.members.iter().map(|m| 16 + m.id.len() + m.role.len()));
    64 + texts.sum::<usize>() + 24 * o.places.len()
}

impl types::Host for State {}

impl net::Host for State {
    fn fetch(&mut self, url: String) -> Result<String, String> {
        match &mut self.net {
            Some(net) => net.fetch(&url),
            None => Err("only a plugin's actions reach the network, not its tools and checks".into()),
        }
    }
}

impl host::Host for State {
    fn log(&mut self, level: Level, text: String) -> wasmtime::Result<()> {
        self.log.add(level, &text);
        self.on_time()
    }

    fn get(&mut self, ids: Vec<String>) -> wasmtime::Result<Vec<Object>> {
        let (mut out, mut taken) = (Vec::new(), 0);
        for i in &ids {
            self.on_time()?;
            let Some(p) = i.parse::<OsmId>().ok().and_then(|i| self.ds.find_live(i)) else { continue };
            let o = object(&self.ds, p);
            taken += size(&o);
            if taken > MEMORY {
                return Err(wasmtime::Error::msg(format!("host.get: more than the {} MB it has, at once", MEMORY >> 20)));
            }
            out.push(o);
        }
        Ok(out)
    }

    fn find(&mut self, query: String, near: Place, metres: f64, most: u32) -> wasmtime::Result<Result<Vec<String>, String>> {
        self.on_time()?;
        let most = most as usize;
        if most > MOST_FOUND {
            return Ok(Err(format!("{most} objects at once, over {MOST_FOUND}")));
        }
        let mut found: HashMap<Prim, f64> = HashMap::new();
        let ended = self.search(&query, near, metres, |_, p, far| {
            let least = found.entry(p).or_insert(far);
            *least = least.min(far);
        });
        match ended {
            Ok(false) => Err(Trap::Interrupt.into()),
            Ok(true) => {
                let mut found: Vec<(Prim, f64)> = found.into_iter().collect();
                found.sort_unstable_by(|(p, a), (q, b)| a.total_cmp(b).then(p.cmp(q)));
                found.truncate(most);
                Ok(Ok(found.into_iter().map(|(p, _)| self.ds.osm_id(p).to_string()).collect()))
            }
            Err(why) => Ok(Err(why)),
        }
    }

    fn parents(&mut self, id: String) -> wasmtime::Result<Vec<String>> {
        self.on_time()?;
        let ds = &self.ds;
        let Some(p) = id.parse::<OsmId>().ok().and_then(|i| ds.find_live(i)) else { return Ok(Vec::new()) };
        let ways = p.node().map(|n| ds.parent_ways(n)).unwrap_or_default().into_iter().map(Prim::Way);
        let mut all: Vec<Prim> = ways.chain(ds.relations_of(p).iter().map(|&r| Prim::Relation(r))).filter(|&p| ds.is_live(p)).collect();
        all.sort_unstable();
        all.dedup();
        Ok(ds.id_strings(all))
    }

    fn values(&mut self, query: String, keys: Vec<String>, near: Place, metres: f64) -> wasmtime::Result<Result<Vec<String>, String>> {
        self.on_time()?;
        if keys.len() > KEYS {
            return Ok(Err(format!("{} keys at once, over {KEYS}", keys.len())));
        }
        let keys = match keys.iter().map(|k| Key::parse_foreign(k)).collect::<Result<Vec<Key>, String>>() {
            Ok(keys) => keys,
            Err(why) => return Ok(Err(why)),
        };
        let mut found: BTreeSet<String> = BTreeSet::new();
        let ended = self.search(&query, near, metres, |ds, p, _| {
            for (_, v) in ds.tag_pairs(p).filter(|(k, _)| keys.iter().any(|key| key.matches(k))) {
                if !found.contains(v) {
                    found.insert(v.to_string());
                }
            }
        });
        Ok(match ended {
            Ok(false) => return Err(Trap::Interrupt.into()),
            Ok(true) if found.iter().map(|v| 16 + v.len()).sum::<usize>() > MEMORY => Err(format!("host.values: more than the {} MB it has, at once", MEMORY >> 20)),
            Ok(true) => Ok(found.into_iter().collect()),
            Err(why) => Err(why),
        })
    }

    fn loaded(&mut self, near: Place, metres: f64) -> wasmtime::Result<bool> {
        self.on_time()?;
        match LatLon::checked(near.lat, near.lon).filter(|_| (0.0..=FARTHEST).contains(&metres)) {
            Some(at) => covered(&geodesy::Flat::bbox_around(at, metres), &self.ds.bounds, || self.on_time()),
            None => Ok(false),
        }
    }

    fn language(&mut self) -> wasmtime::Result<String> {
        Ok(self.lang.clone())
    }
}

impl State {
    fn search(&mut self, query: &str, near: Place, metres: f64, mut take: impl FnMut(&DataSet, Prim, f64)) -> Result<bool, String> {
        let at = LatLon::checked(near.lat, near.lon).ok_or_else(|| format!("no such place: {}, {}", near.lat, near.lon))?;
        let farthest = self.reach.unwrap_or(FARTHEST);
        if !(0.0..=farthest).contains(&metres) {
            return Err(match self.reach {
                Some(r) => format!("{metres} m: it has what is {r} m around (\"around\" in plugin.json)"),
                None => format!("{metres} m: from 0 to {FARTHEST}"),
            });
        }
        if !self.queries.contains_key(query) {
            let read = Query::parse_foreign(query)?;
            if self.queries.len() == QUERIES {
                self.queries.clear();
            }
            self.queries.insert(query.to_string(), read);
        }
        let (ds, q) = (&self.ds, &self.queries[query]);
        let wanted = |p: Prim| !ds.meta(p).is_incomplete() && q.matches(ds, p);
        let b = geodesy::Flat::bbox_around(at, metres);
        for n in ds.points_in(&b) {
            if self.is_over() {
                return Ok(false);
            }
            if wanted(Prim::Node(n)) {
                let far = geodesy::distance(at, ds.coord(n));
                if far <= metres {
                    take(ds, Prim::Node(n), far);
                }
            }
        }
        let flat = geodesy::Flat::new(at);
        for w in ds.ways_in(&b) {
            if self.is_over() {
                return Ok(false);
            }
            let way = Prim::Way(w);
            let mut matching = std::iter::once(way).chain(ds.relations_of(way).iter().map(|&r| Prim::Relation(r))).filter(|&p| ds.is_live(p) && wanted(p)).peekable();
            if matching.peek().is_some()
                && let Some(far) = how_far(ds, w, &flat).filter(|&far| far <= metres)
            {
                matching.for_each(|p| take(ds, p, far));
            }
        }
        Ok(true)
    }
}

struct Clock {
    engine: Engine,
    calls: Mutex<usize>,
    started: Condvar,
}

fn clock() -> Result<&'static Clock, String> {
    static CLOCK: OnceLock<Result<Clock, String>> = OnceLock::new();
    static THREAD: OnceLock<()> = OnceLock::new();
    let clock = CLOCK
        .get_or_init(|| {
            let mut config = Config::new();
            config.epoch_interruption(true);
            Ok(Clock { engine: Engine::new(&config).map_err(|e| format!("plugins can't run here: {e:#}"))?, calls: Mutex::new(0), started: Condvar::new() })
        })
        .as_ref()
        .map_err(String::clone)?;
    THREAD.get_or_init(|| {
        std::thread::spawn(move || {
            loop {
                let mut calls = lock(&clock.calls);
                while *calls == 0 {
                    calls = clock.started.wait(calls).unwrap_or_else(PoisonError::into_inner);
                }
                drop(calls);
                std::thread::sleep(TICK);
                clock.engine.increment_epoch();
            }
        });
    });
    Ok(clock)
}

struct Ticking(&'static Clock);

impl Ticking {
    fn start(clock: &'static Clock) -> Ticking {
        *lock(&clock.calls) += 1;
        clock.started.notify_one();
        Ticking(clock)
    }
}

impl Drop for Ticking {
    fn drop(&mut self) {
        *lock(&self.0.calls) -= 1;
    }
}

struct Running {
    store: Store<State>,
    tool: Option<ToolPlugin>,
    check: Option<CheckPlugin>,
    action: Option<ActionPlugin>,
    review: Option<ReviewPlugin>,
}

struct Lent<'a> {
    ds: &'a mut DataSet,
    running: &'a mut Running,
}

impl<'a> Lent<'a> {
    fn new(ds: &'a mut DataSet, running: &'a mut Running) -> Lent<'a> {
        std::mem::swap(ds, &mut running.store.data_mut().ds);
        Lent { ds, running }
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        std::mem::swap(self.ds, &mut self.running.store.data_mut().ds);
    }
}

enum Program {
    Wasm(InstancePre<State>),
    Js(String),
}

#[derive(Clone, Copy, Debug)]
pub struct Brings {
    pub tools: bool,
    pub checks: bool,
    pub actions: bool,
    pub reviews: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Tool,
    Check,
    Action,
    Review,
}

pub struct Code {
    clock: &'static Clock,
    program: Program,
    brings: Brings,
    log: Arc<Log>,
    name: Mutex<String>,
    failures: Mutex<BTreeMap<(Kind, String), u32>>,
    tools: Mutex<Option<Running>>,
    checks: Mutex<Option<Running>>,
    actions: Mutex<Option<Running>>,
    reviews: Mutex<Option<Running>>,
    answers: OnceLock<Arc<Answers>>,
}

pub struct Batches<'a> {
    pub check: &'a str,
    pub ds: &'a mut DataSet,
    pub objects: Vec<Prim>,
    pub reach: f64,
}

pub struct Found<'a> {
    pub action: &'a str,
    pub area: Area,
    pub findings: &'a [Finding],
    pub ds: &'a mut DataSet,
    pub reach: f64,
}

fn component(bytes: &[u8]) -> Result<Vec<u8>, String> {
    match bytes.get(..8) {
        Some([0, b'a', b's', b'm', 1, 0, 0, 0]) => {
            wit_component::ComponentEncoder::default().validate(true).module(bytes).and_then(|e| e.encode()).map_err(|e| format!("it doesn't follow the plugin interface: {e:#}"))
        }
        Some([0, b'a', b's', b'm', ..]) => Ok(bytes.to_vec()),
        _ => Err("it isn't a WebAssembly file".into()),
    }
}

fn prepare(clock: &Clock, bytes: &[u8]) -> Result<InstancePre<State>, String> {
    let component = Component::new(&clock.engine, bytes).map_err(|e| format!("{e:#}"))?;
    let mut linker = Linker::new(&clock.engine);
    host::add_to_linker::<_, HasSelf<_>>(&mut linker, |s: &mut State| s).map_err(|e| format!("{e:#}"))?;
    geometry::add_to_linker::<_, HasSelf<_>>(&mut linker, |s: &mut State| s).map_err(|e| format!("{e:#}"))?;
    net::add_to_linker::<_, HasSelf<_>>(&mut linker, |s: &mut State| s).map_err(|e| format!("{e:#}"))?;
    linker.instantiate_pre(&component).map_err(|e| format!("it asks for what plugins don't have: {e:#}"))
}

fn javascript() -> Result<&'static InstancePre<State>, String> {
    static JAVASCRIPT: OnceLock<Result<InstancePre<State>, String>> = OnceLock::new();
    JAVASCRIPT.get_or_init(|| prepare(clock()?, ENGINE)).as_ref().map_err(String::clone)
}

pub fn warm_javascript() {
    std::thread::spawn(|| {
        if let Err(e) = javascript() {
            eprintln!("plugins in JavaScript can't run: {e}");
        }
    });
}

impl Code {
    pub fn load(plugin: &str, file: &str, bytes: &[u8], brings: Brings) -> Result<Code, String> {
        let clock = clock()?;
        let program = if is_javascript(file) {
            Program::Js(String::from_utf8(bytes.to_vec()).map_err(|_| "it isn't UTF-8 text")?)
        } else {
            let pre = prepare(clock, &component(bytes)?)?;
            let fits = |r: wasmtime::Result<()>| r.map_err(|e| format!("it doesn't follow the plugin interface: {e:#}"));
            if brings.tools {
                fits(ToolPluginPre::new(pre.clone()).map(|_| ()))?;
            }
            if brings.checks {
                fits(CheckPluginPre::new(pre.clone()).map(|_| ()))?;
            }
            if brings.actions {
                fits(ActionPluginPre::new(pre.clone()).map(|_| ()))?;
            }
            if brings.reviews {
                fits(ReviewPluginPre::new(pre.clone()).map(|_| ()))?;
            }
            Program::Wasm(pre)
        };
        let log = Arc::new(Log { plugin: plugin.to_string(), lines: Mutex::default() });
        Ok(Code { clock, program, brings, log, name: Mutex::new(plugin.to_string()), failures: Mutex::default(), tools: Mutex::default(), checks: Mutex::default(), actions: Mutex::default(), reviews: Mutex::default(), answers: OnceLock::new() })
    }

    pub fn try_out(&self) -> Result<(), String> {
        let _ticking = Ticking::start(self.clock);
        let running = self.start().map_err(|e| match e.downcast_ref::<Trap>() {
            Some(Trap::Interrupt) => format!("it took longer than {} s to start", TIME.as_secs()),
            _ => messages::clean_lines(&e.root_cause().to_string(), LOG_CHARS),
        })?;
        let session = if self.brings.tools { &self.tools } else if self.brings.checks { &self.checks } else { &self.actions };
        *lock(session) = Some(running);
        Ok(())
    }

    pub fn set_name(&self, name: &str) {
        *lock(&self.name) = name.to_string();
    }

    pub fn log(&self) -> Vec<Line> {
        lock(&self.log.lines).iter().cloned().collect()
    }

    pub fn note(&self, level: Level, text: &str) {
        self.log.add(level, text);
    }

    pub fn is_off(&self, kind: Kind, id: &str) -> bool {
        lock(&self.failures).get(&(kind, id.to_string())).is_some_and(|&n| n >= FAILURES)
    }

    pub fn stopped(&self, kind: Kind, id: &str) -> Result<(), String> {
        if self.is_off(kind, id) { Err(messages::off(&lock(&self.name))) } else { Ok(()) }
    }

    fn went_well(&self, kind: Kind, id: &str) {
        lock(&self.failures).remove(&(kind, id.to_string()));
    }

    fn start(&self) -> wasmtime::Result<Running> {
        let pre = match &self.program {
            Program::Wasm(pre) => pre,
            Program::Js(_) => javascript().map_err(wasmtime::Error::msg)?,
        };
        let memories = if matches!(self.program, Program::Js(_)) { 4 } else { 1 };
        let limits = StoreLimitsBuilder::new().memory_size(MEMORY).memories(memories).instances(32).tables(32).table_elements(100_000).build();
        let state = State { ds: DataSet::default(), reach: None, lang: String::new(), net: None, until: Instant::now(), stop: Arc::default(), queries: HashMap::new(), log: self.log.clone(), limits };
        let mut store = Store::new(&self.clock.engine, state);
        store.limiter(|s| &mut s.limits);
        store.epoch_deadline_callback(|store| Ok(if store.data().is_over() { UpdateDeadline::Interrupt } else { UpdateDeadline::Continue(LOOK) }));
        allow(&mut store, TIME);
        let instance = pre.instantiate(&mut store)?;
        if let Program::Js(source) = &self.program {
            let load = instance.get_typed_func::<(&str,), (Result<Vec<String>, String>,)>(&mut store, "load")?;
            let has = load.call(&mut store, (source,))?.0.map_err(wasmtime::Error::msg)?;
            for (wanted, name) in [(self.brings.tools, "run"), (self.brings.checks, "check"), (self.brings.actions, "act"), (self.brings.reviews, "review")] {
                if wanted && !has.iter().any(|h| h == name) {
                    return Err(wasmtime::Error::msg(format!("it has no function {name}, which plugin.json needs")));
                }
            }
        }
        let tool = self.brings.tools.then(|| ToolPlugin::new(&mut store, &instance)).transpose()?;
        let check = self.brings.checks.then(|| CheckPlugin::new(&mut store, &instance)).transpose()?;
        let action = self.brings.actions.then(|| ActionPlugin::new(&mut store, &instance)).transpose()?;
        let review = self.brings.reviews.then(|| ReviewPlugin::new(&mut store, &instance)).transpose()?;
        Ok(Running { store, tool, check, action, review })
    }

    pub fn run(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str) -> Result<Outcome, String> {
        self.call_tool(ds, lang, tool, selection, params, TIME).map_err(|e| self.failed(Kind::Tool, tool, &e, TIME))?
    }

    pub fn preview(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str) -> Option<Result<Outcome, String>> {
        match self.call_tool(ds, lang, tool, selection, params, PREVIEW_TIME) {
            Ok(answer) => Some(answer),
            Err(e) if matches!(e.downcast_ref::<Trap>(), Some(Trap::Interrupt)) => None,
            Err(e) => Some(Err(self.failed(Kind::Tool, tool, &e, PREVIEW_TIME))),
        }
    }

    fn call_tool(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str, most: Duration) -> wasmtime::Result<Result<Outcome, String>> {
        if let Err(off) = self.stopped(Kind::Tool, tool) {
            return Ok(Err(off));
        }
        let mut session = lock(&self.tools);
        let _ticking = Ticking::start(self.clock);
        let answer = match session.take().map_or_else(|| self.start(), Ok) {
            Err(e) => Err(e),
            Ok(mut running) => {
                let lent = Lent::new(ds, &mut running);
                let Running { store, tool: plugin, .. } = &mut *lent.running;
                store.data_mut().lang = lang.to_string();
                allow(&mut *store, most);
                let answer = match plugin {
                    Some(p) => p.call_run(store, tool, selection, params),
                    None => Ok(Err("it has no tools".into())),
                };
                drop(lent);
                if answer.is_ok() {
                    *session = Some(running);
                }
                answer
            }
        };
        match answer {
            Ok(answer) => {
                self.went_well(Kind::Tool, tool);
                Ok(answer.map_err(|why| self.told(&why)))
            }
            Err(e) => Err(e),
        }
    }

    pub fn check(&self, batches: Batches, lang: &str, stop: &Arc<AtomicBool>) -> Result<Option<Vec<Issue>>, String> {
        let Batches { check, ds, objects, reach } = batches;
        self.stopped(Kind::Check, check)?;
        let failed = |e: &wasmtime::Error, most| self.failed(Kind::Check, check, e, most);
        let mut session = lock(&self.checks);
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let _ticking = Ticking::start(self.clock);
        let mut running = session.take().map_or_else(|| self.start(), Ok).map_err(|e| failed(&e, TIME))?;
        let state = running.store.data_mut();
        (state.reach, state.lang, state.stop) = (Some(reach), lang.to_string(), stop.clone());
        let lent = Lent::new(ds, &mut running);
        let Running { store, check: plugin, .. } = &mut *lent.running;
        let (mut found, mut named) = (Vec::new(), 0);
        let mut left = objects.as_slice();
        while !left.is_empty() && found.len() <= MOST_ISSUES && named <= MOST_NAMED {
            let ds = &store.data().ds;
            let (mut batch, mut taken) = (Vec::new(), 0);
            while let Some((&p, rest)) = left.split_first().filter(|_| batch.len() < BATCH && taken < BATCH_SIZE) {
                let o = object(ds, p);
                taken += size(&o);
                batch.push(o);
                left = rest;
            }
            allow(&mut *store, CHECK_TIME);
            let Some(plugin) = plugin else { break };
            let answer = plugin.call_check(&mut *store, check, &batch);
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            match answer {
                Ok(Ok(issues)) => {
                    for mut i in issues {
                        named += i.ids.len() + i.fix.as_ref().map_or(0, |f| f.edits.iter().map(listed).sum());
                        i.detail = messages::clean(&i.detail, MOST_TEXT);
                        if let Some(f) = &mut i.fix {
                            f.label = messages::clean(&f.label, MOST_LABEL);
                        }
                        found.push(i);
                        if found.len() > MOST_ISSUES || named > MOST_NAMED {
                            break;
                        }
                    }
                }
                Ok(Err(why)) => return Err(failed(&wasmtime::Error::msg(why), CHECK_TIME)),
                Err(e) => return Err(failed(&e, CHECK_TIME)),
            }
        }
        self.went_well(Kind::Check, check);
        drop(lent);
        *session = Some(running);
        Ok(Some(found))
    }

    pub fn answer_with(&self, answers: Answers) {
        let _ = self.answers.set(Arc::new(answers));
    }

    pub fn act(&self, action: &str, area: Area, lang: &str, hosts: Vec<String>) -> Result<Vec<Finding>, String> {
        self.stopped(Kind::Action, action)?;
        let failed = |e: &wasmtime::Error, most| self.failed(Kind::Action, action, e, most);
        let mut session = lock(&self.actions);
        let _ticking = Ticking::start(self.clock);
        let mut running = session.take().map_or_else(|| self.start(), Ok).map_err(|e| failed(&e, TIME))?;
        let state = running.store.data_mut();
        state.lang = lang.to_string();
        state.net = Some(Net { hosts, lang: lang.to_string(), answers: self.answers.get().cloned(), asked: 0, waited: Duration::ZERO });
        allow(&mut running.store, ACTION_TIME);
        let Some(plugin) = &running.action else { return Err("it has no actions".into()) };
        let answer = plugin.call_act(&mut running.store, action, area, "{}").map_err(|e| failed(&e, ACTION_TIME))?;
        self.went_well(Kind::Action, action);
        running.store.data_mut().net = None;
        *session = Some(running);
        answer.map_err(|why| self.told(&why))
    }

    pub fn review(&self, found: Found, lang: &str, stop: &Arc<AtomicBool>) -> Result<Option<Vec<Reviewed>>, String> {
        let Found { action, area, findings, ds, reach } = found;
        self.stopped(Kind::Review, action)?;
        let failed = |e: &wasmtime::Error, most| self.failed(Kind::Review, action, e, most);
        let mut session = lock(&self.reviews);
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let _ticking = Ticking::start(self.clock);
        let mut running = session.take().map_or_else(|| self.start(), Ok).map_err(|e| failed(&e, TIME))?;
        let state = running.store.data_mut();
        (state.reach, state.lang, state.stop) = (Some(reach), lang.to_string(), stop.clone());
        let lent = Lent::new(ds, &mut running);
        let Running { store, review: plugin, .. } = &mut *lent.running;
        let (mut reviewed, mut named) = (Vec::new(), 0);
        for (i, batch) in findings.chunks(BATCH).enumerate() {
            allow(&mut *store, CHECK_TIME);
            let Some(plugin) = plugin else { break };
            let answer = plugin.call_review(&mut *store, action, area, batch, "{}");
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let answer = answer.and_then(|said| said.map_err(wasmtime::Error::msg)).map_err(|e| failed(&e, CHECK_TIME))?;
            for mut r in answer {
                named += 1 + r.ids.as_ref().map_or(0, Vec::len) + r.fix.as_ref().map_or(0, |f| f.edits.iter().map(listed).sum());
                if named > MOST_NAMED {
                    return Err(failed(&wasmtime::Error::msg(format!("it names or changes more than {MOST_NAMED} objects")), CHECK_TIME));
                }
                r.finding = if (r.finding as usize) < batch.len() { r.finding + (i * BATCH) as u32 } else { u32::MAX };
                reviewed.push(r);
            }
        }
        self.went_well(Kind::Review, action);
        drop(lent);
        *session = Some(running);
        Ok(Some(reviewed))
    }

    fn told(&self, why: &str) -> String {
        let why = messages::clean(why, MOST_TEXT);
        let mistake = matches!(self.program, Program::Js(_)) && JS_ERRORS.iter().any(|e| why.strip_prefix(e).is_some_and(|rest| rest.starts_with(": ")));
        if mistake { messages::failed(&lock(&self.name), &why) } else { why }
    }

    pub fn gave_up(&self, kind: Kind, id: &str, why: String) -> String {
        *lock(&self.failures).entry((kind, id.to_string())).or_default() += 1;
        self.log.add(Level::Error, &why);
        why
    }

    fn failed(&self, kind: Kind, id: &str, e: &wasmtime::Error, most: Duration) -> String {
        let name = lock(&self.name).clone();
        let why = match e.downcast_ref::<Trap>() {
            Some(Trap::Interrupt) => messages::too_long(&name, most.as_secs()),
            Some(trap) => messages::failed(&name, &trap.to_string()),
            None => messages::failed(&name, &messages::clean(&e.root_cause().to_string(), MOST_TEXT)),
        };
        self.gave_up(kind, id, why)
    }
}

pub fn is_javascript(file: &str) -> bool {
    file.to_ascii_lowercase().ends_with(".js")
}

fn allow(store: &mut Store<State>, most: Duration) {
    store.data_mut().until = Instant::now() + most;
    store.set_epoch_deadline(LOOK);
}

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
            "mapache:plugin/types@0.1.0": super::tool_world::mapache::plugin::types,
            "mapache:plugin/host@0.1.0": super::tool_world::mapache::plugin::host,
        },
    });
}
mod action_world {
    wasmtime::component::bindgen!({
        path: "../../plugins/api",
        world: "action-plugin",
        with: {
            "mapache:plugin/types@0.1.0": super::tool_world::mapache::plugin::types,
            "mapache:plugin/host@0.1.0": super::tool_world::mapache::plugin::host,
        },
    });
}
use action_world::mapache::plugin::net;
use action_world::{ActionPlugin, ActionPluginPre};
use check_world::{CheckPlugin, CheckPluginPre};
use tool_world::mapache::plugin::{host, types};
use tool_world::{ToolPlugin, ToolPluginPre};
pub use host::Level;
pub use types::{Area, Edit, Finding, Issue, Outcome, Place, Severity};
use types::{Member, Object, Tag};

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
const TICK: Duration = Duration::from_millis(10);
const LOOK: u64 = 5;
pub const MOST_ISSUES: usize = 10_000;
const MOST_NAMED: usize = 200_000;
pub const MOST_TEXT: usize = 1000;
const MOST_LABEL: usize = 100;
const MEMORY: usize = 64 << 20;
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

struct State {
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
    fn is_over(&self) -> bool {
        let waited = self.net.as_ref().map_or(Duration::ZERO, |n| n.waited);
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.until + waited
    }

    fn on_time(&self) -> wasmtime::Result<()> {
        if self.is_over() { Err(Trap::Interrupt.into()) } else { Ok(()) }
    }
}

fn is_near(ds: &DataSet, w: WayIdx, at: LatLon, metres: f64) -> bool {
    let flat = geodesy::Flat::new(at);
    let here = flat.to_xy(at);
    ds.way(w).nodes.windows(2).any(|s| {
        let known = |n: NodeIdx| (!ds.meta(Prim::Node(n)).is_incomplete()).then(|| flat.to_xy(ds.coord(n)));
        let (Some(a), Some(b)) = (known(s[0]), known(s[1])) else { return false };
        plane::nearest_on_line(&[a, b], here).is_some_and(|x| x.dist <= metres)
    })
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

    fn values(&mut self, query: String, keys: Vec<String>, near: Place, metres: f64) -> wasmtime::Result<Result<Vec<String>, String>> {
        self.on_time()?;
        match self.search(&query, &keys, near, metres) {
            Ok(None) => Err(Trap::Interrupt.into()),
            Ok(Some(found)) => Ok(Ok(found)),
            Err(why) => Ok(Err(why)),
        }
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

    fn distance(&mut self, a: Place, b: Place) -> wasmtime::Result<f64> {
        Ok(match (LatLon::checked(a.lat, a.lon), LatLon::checked(b.lat, b.lon)) {
            (Some(a), Some(b)) => geodesy::distance(a, b),
            _ => f64::NAN,
        })
    }

    fn along(&mut self, line: Vec<Place>, metres: f64) -> wasmtime::Result<Option<Place>> {
        let Some(line) = line.into_iter().map(|p| LatLon::checked(p.lat, p.lon)).collect::<Option<Vec<LatLon>>>() else { return Ok(None) };
        let mut left = metres.max(0.0);
        for s in line.windows(2) {
            self.on_time()?;
            let (length, azimuth) = geodesy::inverse(s[0], s[1]);
            if left < length {
                let (lat, lon) = geodesy::direct_deg((s[0].lat(), s[0].lon()), azimuth, left);
                return Ok(Some(Place { lat, lon }));
            }
            left -= length;
        }
        Ok(line.last().map(|p| Place { lat: p.lat(), lon: p.lon() }))
    }
}

impl State {
    fn search(&mut self, query: &str, keys: &[String], near: Place, metres: f64) -> Result<Option<Vec<String>>, String> {
        let at = LatLon::checked(near.lat, near.lon).ok_or_else(|| format!("no such place: {}, {}", near.lat, near.lon))?;
        let farthest = self.reach.unwrap_or(FARTHEST);
        if !(0.0..=farthest).contains(&metres) {
            return Err(match self.reach {
                Some(r) => format!("{metres} m: this check has what is {r} m around (\"around\" in plugin.json)"),
                None => format!("{metres} m: from 0 to {FARTHEST}"),
            });
        }
        if keys.len() > KEYS {
            return Err(format!("{} keys at once, over {KEYS}", keys.len()));
        }
        let keys = keys.iter().map(|k| Key::parse_foreign(k)).collect::<Result<Vec<Key>, String>>()?;
        if !self.queries.contains_key(query) {
            let read = Query::parse_foreign(query)?;
            if self.queries.len() == QUERIES {
                self.queries.clear();
            }
            self.queries.insert(query.to_string(), read);
        }
        let (ds, q) = (&self.ds, &self.queries[query]);
        let wanted = |p: Prim| !ds.meta(p).is_incomplete() && q.matches(ds, p);
        let mut found: BTreeSet<&str> = BTreeSet::new();
        let mut take = |p: Prim| found.extend(ds.tag_pairs(p).filter(|(k, _)| keys.iter().any(|key| key.matches(k))).map(|(_, v)| v));
        let b = geodesy::Flat::bbox_around(at, metres);
        for n in ds.points_in(&b) {
            if self.is_over() {
                return Ok(None);
            }
            if wanted(Prim::Node(n)) && geodesy::distance(at, ds.coord(n)) <= metres {
                take(Prim::Node(n));
            }
        }
        for w in ds.ways_in(&b) {
            if self.is_over() {
                return Ok(None);
            }
            let way = Prim::Way(w);
            let mut matching = std::iter::once(way).chain(ds.relations_of(way).iter().map(|&r| Prim::Relation(r))).filter(|&p| ds.is_live(p) && wanted(p)).peekable();
            if matching.peek().is_some() && is_near(ds, w, at, metres) {
                matching.for_each(&mut take);
            }
        }
        if found.iter().map(|v| 16 + v.len()).sum::<usize>() > MEMORY {
            return Err(format!("host.values: more than the {} MB it has, at once", MEMORY >> 20));
        }
        Ok(Some(found.into_iter().map(str::to_string).collect()))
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
}

pub struct Code {
    clock: &'static Clock,
    program: Program,
    brings: Brings,
    log: Arc<Log>,
    failures: AtomicU32,
    tools: Mutex<Option<Running>>,
    checks: Mutex<Option<Running>>,
    actions: Mutex<Option<Running>>,
    answers: OnceLock<Arc<Answers>>,
}

pub struct Batches<'a> {
    pub check: &'a str,
    pub ds: DataSet,
    pub objects: Vec<Prim>,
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
            Program::Wasm(pre)
        };
        let log = Arc::new(Log { plugin: plugin.to_string(), lines: Mutex::default() });
        Ok(Code { clock, program, brings, log, failures: AtomicU32::new(0), tools: Mutex::default(), checks: Mutex::default(), actions: Mutex::default(), answers: OnceLock::new() })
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

    pub fn log(&self) -> Vec<Line> {
        lock(&self.log.lines).iter().cloned().collect()
    }

    pub fn note(&self, level: Level, text: &str) {
        self.log.add(level, text);
    }

    pub fn stopped(&self) -> Result<(), String> {
        if self.failures.load(Ordering::Relaxed) < FAILURES { Ok(()) } else { Err(messages::off(&self.log.plugin)) }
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
            for (wanted, name) in [(self.brings.tools, "run"), (self.brings.checks, "check"), (self.brings.actions, "act")] {
                if wanted && !has.iter().any(|h| h == name) {
                    return Err(wasmtime::Error::msg(format!("it has no function {name}, which plugin.json needs")));
                }
            }
        }
        let tool = self.brings.tools.then(|| ToolPlugin::new(&mut store, &instance)).transpose()?;
        let check = self.brings.checks.then(|| CheckPlugin::new(&mut store, &instance)).transpose()?;
        let action = self.brings.actions.then(|| ActionPlugin::new(&mut store, &instance)).transpose()?;
        Ok(Running { store, tool, check, action })
    }

    pub fn run(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str) -> Result<Outcome, String> {
        self.call_tool(ds, lang, tool, selection, params, TIME).map_err(|e| self.failed(&e, TIME))?
    }

    pub fn preview(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str) -> Option<Result<Outcome, String>> {
        match self.call_tool(ds, lang, tool, selection, params, PREVIEW_TIME) {
            Ok(answer) => Some(answer),
            Err(e) if matches!(e.downcast_ref::<Trap>(), Some(Trap::Interrupt)) => None,
            Err(e) => Some(Err(self.failed(&e, PREVIEW_TIME))),
        }
    }

    fn call_tool(&self, ds: &mut DataSet, lang: &str, tool: &str, selection: &[String], params: &str, most: Duration) -> wasmtime::Result<Result<Outcome, String>> {
        if let Err(off) = self.stopped() {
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
                self.failures.store(0, Ordering::Relaxed);
                Ok(answer.map_err(|why| messages::clean(&why, MOST_TEXT)))
            }
            Err(e) => Err(e),
        }
    }

    pub fn check(&self, batches: Batches, lang: &str, stop: &Arc<AtomicBool>) -> Result<Option<Vec<Issue>>, String> {
        self.stopped()?;
        let Batches { check, ds, objects, reach } = batches;
        let mut session = lock(&self.checks);
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let _ticking = Ticking::start(self.clock);
        let mut running = session.take().map_or_else(|| self.start(), Ok).map_err(|e| self.failed(&e, TIME))?;
        let state = running.store.data_mut();
        (state.ds, state.reach, state.lang, state.stop) = (ds, Some(reach), lang.to_string(), stop.clone());
        let (mut found, mut named) = (Vec::new(), 0);
        let mut left = objects.as_slice();
        while !left.is_empty() && found.len() <= MOST_ISSUES && named <= MOST_NAMED {
            let ds = &running.store.data().ds;
            let (mut batch, mut taken) = (Vec::new(), 0);
            while let Some((&p, rest)) = left.split_first().filter(|_| batch.len() < BATCH && taken < BATCH_SIZE) {
                let o = object(ds, p);
                taken += size(&o);
                batch.push(o);
                left = rest;
            }
            allow(&mut running.store, CHECK_TIME);
            let Some(plugin) = &running.check else { break };
            let answer = plugin.call_check(&mut running.store, check, &batch);
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            match answer {
                Ok(Ok(issues)) => {
                    for mut i in issues {
                        named += i.ids.len() + i.fix.as_ref().map_or(0, |f| f.edits.len());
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
                Ok(Err(why)) => return Err(self.failed(&wasmtime::Error::msg(why), CHECK_TIME)),
                Err(e) => return Err(self.failed(&e, CHECK_TIME)),
            }
        }
        self.failures.store(0, Ordering::Relaxed);
        running.store.data_mut().ds = DataSet::default();
        *session = Some(running);
        Ok(Some(found))
    }

    pub fn answer_with(&self, answers: Answers) {
        let _ = self.answers.set(Arc::new(answers));
    }

    pub fn act(&self, action: &str, area: Area, lang: &str, hosts: Vec<String>) -> Result<Vec<Finding>, String> {
        self.stopped()?;
        let mut session = lock(&self.actions);
        let _ticking = Ticking::start(self.clock);
        let mut running = session.take().map_or_else(|| self.start(), Ok).map_err(|e| self.failed(&e, TIME))?;
        let state = running.store.data_mut();
        state.lang = lang.to_string();
        state.net = Some(Net { hosts, lang: lang.to_string(), answers: self.answers.get().cloned(), asked: 0, waited: Duration::ZERO });
        allow(&mut running.store, ACTION_TIME);
        let Some(plugin) = &running.action else { return Err("it has no actions".into()) };
        let answer = plugin.call_act(&mut running.store, action, area).map_err(|e| self.failed(&e, ACTION_TIME))?;
        self.failures.store(0, Ordering::Relaxed);
        running.store.data_mut().net = None;
        *session = Some(running);
        answer.map_err(|why| messages::clean(&why, MOST_TEXT))
    }

    pub fn gave_up(&self, why: String) -> String {
        self.failures.fetch_add(1, Ordering::Relaxed);
        self.log.add(Level::Error, &why);
        why
    }

    fn failed(&self, e: &wasmtime::Error, most: Duration) -> String {
        let why = match e.downcast_ref::<Trap>() {
            Some(Trap::Interrupt) => messages::too_long(&self.log.plugin, most.as_secs()),
            Some(trap) => messages::failed(&self.log.plugin, &trap.to_string()),
            None => messages::failed(&self.log.plugin, &messages::clean(&e.root_cause().to_string(), MOST_TEXT)),
        };
        self.gave_up(why)
    }
}

pub fn is_javascript(file: &str) -> bool {
    file.to_ascii_lowercase().ends_with(".js")
}

fn allow(store: &mut Store<State>, most: Duration) {
    store.data_mut().until = Instant::now() + most;
    store.set_epoch_deadline(LOOK);
}

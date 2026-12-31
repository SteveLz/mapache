// Runs a plugin.js: made a WebAssembly component with QuickJS inside
// (`scripts/make-engine.sh`), which Mapache comes with.
import host from "mapache:plugin/host@0.1.0";
import net from "mapache:plugin/net@0.1.0";

let plugin;

// What goes to Mapache and what comes back, as plugin.wit has it: said here
// when it isn't, with where, because past here it can only stop the plugin.
class Wrong extends TypeError {}

function show(value) {
  if (typeof value === "string") return `"${value.length > 40 ? value.slice(0, 40) + "…" : value}"`;
  if (value instanceof Promise) return "a promise (there is no async)";
  if (Array.isArray(value)) return "a list";
  return value && typeof value === "object" ? "an object" : typeof value === "function" ? "a function" : String(value);
}

const must = (fine, wanted) => (value, at) => {
  if (!fine(value)) throw new Wrong(value === undefined ? `${at} is missing: it must be ${wanted}` : `${at} must be ${wanted}, not ${show(value)}`);
};
const text = must((v) => typeof v === "string", "a text");
const number = must((v) => typeof v === "number", "a number");
// Not NaN nor Infinity, which aren't anywhere.
const degrees = must(Number.isFinite, "a number");
const oneOf = (...names) => must((v) => names.includes(v), names.map((n) => `"${n}"`).join(" or "));
const option = (shape) => (value, at) => {
  if (value !== undefined && value !== null) shape(value, at);
};
const isList = must(Array.isArray, "a list");
const list = (shape) => (value, at) => {
  isList(value, at);
  for (let i = 0; i < value.length; i++) shape(value[i], `${at}[${i}]`);
};
const record = (fields) => {
  const names = Object.keys(fields);
  const is = must((v) => v && typeof v === "object" && !Array.isArray(v) && !(v instanceof Promise), `an object with ${names.join(", ")}`);
  return (value, at) => {
    is(value, at);
    for (const name of names) fields[name](value[name], `${at}.${name}`);
  };
};
const tuple = (...shapes) => (value, at) => {
  isList(value, at);
  if (value.length !== shapes.length) throw new Wrong(`${at} must have ${shapes.length} values, not ${value.length}`);
  shapes.forEach((shape, i) => shape(value[i], `${at}[${i}]`));
};

const place = record({ lat: degrees, lon: degrees });
const level = oneOf("info", "warning", "error");
const severity = oneOf("warning", "info");
const vals = {
  "set-tag": tuple(text, text, (value, at) => {
    if (value !== null && value !== undefined && typeof value !== "string") throw new Wrong(`${at} must be a text, or null to take the tag off, not ${show(value)}`);
  }),
  "add-node": tuple(text, place, list(record({ key: text, value: text }))),
};
const editTag = record({ tag: oneOf(...Object.keys(vals)) });
const edit = (value, at) => {
  editTag(value, at);
  vals[value.tag](value.val, `${at}.val`);
};
const answers = {
  run: record({ edits: list(edit), select: list(text) }),
  check: list(record({ severity, detail: text, ids: list(text), key: option(text), fix: option(record({ label: text, edits: list(edit) })) })),
  act: list(record({ title: text, detail: text, severity, ids: list(text), at: option(place), link: option(text) })),
};
function answered(name, value) {
  answers[name](value, `${name}()`);
  return value;
}

// `host` and `net` as given, with their arguments looked at.
function guarded(name, given, shapes) {
  const out = {};
  for (const [f, args] of Object.entries(shapes)) {
    out[f] = (...values) => {
      args.forEach((shape, i) => shape(values[i], `${name}.${f}(argument ${i + 1})`));
      return given[f](...values.slice(0, args.length));
    };
  }
  return Object.freeze(out);
}
const safeHost = guarded("host", host, {
  log: [level, text],
  get: [list(text)],
  values: [text, list(text), place, number],
  loaded: [place, number],
  language: [],
  distance: [place, place],
  along: [list(place), number],
});
const safeNet = guarded("net", net, { fetch: [text] });

// There is no clock: asking for one says so.
function noClock() {
  throw new Wrong("plugins have no clock: a Date needs its time given, as in new Date(\"2026-01-31\")");
}
const Dated = globalThis.Date;
const ClocklessDate = new Proxy(Dated, {
  construct: (target, args, as) => (args.length ? Reflect.construct(target, args, as) : noClock()),
  apply: noClock,
  get: (target, key) => (key === "now" ? noClock : Reflect.get(target, key)),
});
// A value as text. One that JSON can't have (an object that holds itself, a
// BigInt) is no reason to stop a plugin that only prints it.
function written(value) {
  if (typeof value === "string") return value;
  if (value instanceof Error) return String(value);
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    return show(value);
  }
}
const printed = (level) => (...values) => host.log(level, values.map(written).join(" "));

// Where in the plugin an error was: the lines of the stack that are its
// own, not this file's.
function where(error) {
  const lines = String((error && error.stack) || "").split("\n");
  return lines.map((l) => l.trim().match(/^at (.*?) ?\(?<\w+>:(\d+)/)).filter(Boolean).map((m) => `\n  line ${m[2]}${/^<|^$/.test(m[1]) ? "" : `, in ${m[1]}`}`).join("");
}

// What to answer for something thrown. `throw new Error("…")` and
// `throw "…"` are the plugin speaking; any other error is a mistake of its
// author, whose place goes to the log.
function said(error) {
  // What `host` and `net` say when they can't: a site that doesn't answer,
  // a search that can't be read.
  if (error && typeof error.payload === "string") {
    host.log("warning", error.payload + where(error));
    return error.payload;
  }
  if (!(error instanceof Error)) return written(error);
  if (error.constructor === Error) return error.message;
  host.log("error", `${error}${where(error)}`);
  return error instanceof Wrong ? error.message : String(error);
}

export function load(source) {
  globalThis.host = safeHost;
  globalThis.net = safeNet;
  globalThis.Date = ClocklessDate;
  Dated.prototype.constructor = ClocklessDate;
  globalThis.performance = { now: noClock };
  globalThis.console = { log: printed("info"), info: printed("info"), debug: printed("info"), warn: printed("warning"), error: printed("error") };
  try {
    plugin = (0, eval)(source + "\n;({ run: typeof run === 'function' ? run : null, check: typeof check === 'function' ? check : null, act: typeof act === 'function' ? act : null })");
  } catch (error) {
    throw (error instanceof Wrong ? error.message : String(error)) + where(error);
  }
  return ["run", "check", "act"].filter((name) => plugin[name]);
}

export function run(tool, selection, params) {
  try {
    return answered("run", plugin.run(tool, selection, JSON.parse(params)));
  } catch (error) {
    throw said(error);
  }
}

export function check(name, objects) {
  try {
    return answered("check", plugin.check(name, objects));
  } catch (error) {
    throw said(error);
  }
}

export function act(name, area) {
  try {
    return answered("act", plugin.act(name, area));
  } catch (error) {
    throw said(error);
  }
}

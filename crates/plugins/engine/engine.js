// Runs a plugin.js: made a WebAssembly component with QuickJS inside
// (`scripts/make-engine.sh`), which Mapache comes with.
import host from "mapache:plugin/host@0.2.0";
import geometry from "mapache:plugin/geometry@0.2.0";
import net from "mapache:plugin/net@0.2.0";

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
const whole = must((v) => Number.isInteger(v) && v >= 0 && v < 2 ** 32, "a whole number");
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
// A field nothing reads is a misspelt one, or of another version: said once
// for each, with the places in lists left out.
const unread = new Set();
function lookForUnread(value, names, at) {
  for (const name of Object.keys(value)) {
    const where = `${at}.${name}`.replace(/\[\d+\]/g, "[]");
    if (names.includes(name) || unread.has(where)) continue;
    unread.add(where);
    host.log("warning", `${where} isn't read: there is ${names.join(", ")}`);
  }
}
const record = (fields) => {
  const names = Object.keys(fields);
  const is = must((v) => v && typeof v === "object" && !Array.isArray(v) && !(v instanceof Promise), `an object with ${names.join(", ")}`);
  return (value, at) => {
    is(value, at);
    for (const name of names) fields[name](value[name], `${at}.${name}`);
    lookForUnread(value, names, at);
  };
};
const tuple = (...shapes) => (value, at) => {
  isList(value, at);
  if (value.length !== shapes.length) throw new Wrong(`${at} must have ${shapes.length} values, not ${value.length}`);
  shapes.forEach((shape, i) => shape(value[i], `${at}[${i}]`));
};

const place = record({ lat: degrees, lon: degrees });
const tags = list(record({ key: text, value: text }));
const members = list(record({ id: text, role: text }));
const level = oneOf("info", "warning", "error");
const severity = oneOf("warning", "info");
const orNone = "a text, or null to take the tag off";
const vals = {
  "set-tag": tuple(text, text, must((v) => v === null || v === undefined || typeof v === "string", orNone)),
  "add-node": tuple(text, place, tags),
  "add-way": tuple(text, list(text), tags),
  "add-relation": tuple(text, members, tags),
  "move-node": tuple(text, place),
  "set-nodes": tuple(text, list(text)),
  "set-members": tuple(text, members),
  delete: text,
};
const isEdit = must((v) => v && typeof v === "object" && !Array.isArray(v), "an object with tag, val");
const kind = oneOf(...Object.keys(vals));
const edit = (value, at) => {
  isEdit(value, at);
  kind(value.tag, `${at}.tag`);
  lookForUnread(value, ["tag", "val"], at);
  vals[value.tag](value.val, `${at}.val`);
};
const fix = option(record({ label: text, edits: list(edit) }));
const answers = {
  run: record({ edits: list(edit), select: list(text), message: option(text) }),
  check: list(record({ severity, detail: text, ids: list(text), key: option(text), fix, at: option(place) })),
  act: list(record({ title: text, detail: text, severity, ids: list(text), at: option(place), link: option(text), data: option(text) })),
  review: list(record({ finding: whole, title: option(text), detail: option(text), severity: option(severity), ids: option(list(text)), at: option(place), fix })),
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
  find: [text, place, number, whole],
  parents: [text],
  values: [text, list(text), place, number],
  loaded: [place, number],
  language: [],
});
const line = list(place);
const safeGeometry = guarded("geometry", geometry, {
  distance: [place, place],
  length: [line],
  area: [line],
  inside: [line, place],
  bearing: [place, place],
  towards: [place, number, number],
  along: [line, number],
  nearest: [line, place],
  crossings: [line, line],
  offset: [line, number],
});
// Edits written shorter: `edit.setTag(way.id, "lit", "yes")`.
const tagList = (all) => (Array.isArray(all) ? all : Object.entries(all).map(([key, value]) => ({ key, value })));
const someTags = (value, at) => {
  if (value === undefined) return;
  if (!value || typeof value !== "object") throw new Wrong(`${at} must be tags, as { highway: "service" }, not ${show(value)}`);
  tags(tagList(value), at);
};
const shortEdit = guarded(
  "edit",
  {
    setTag: (id, key, value) => ({ tag: "set-tag", val: [id, key, value] }),
    addNode: (id, at, tags = []) => ({ tag: "add-node", val: [id, at, tagList(tags)] }),
    addWay: (id, nodes, tags = []) => ({ tag: "add-way", val: [id, nodes, tagList(tags)] }),
    addRelation: (id, members, tags = []) => ({ tag: "add-relation", val: [id, members, tagList(tags)] }),
    moveNode: (id, at) => ({ tag: "move-node", val: [id, at] }),
    setNodes: (id, nodes) => ({ tag: "set-nodes", val: [id, nodes] }),
    setMembers: (id, members) => ({ tag: "set-members", val: [id, members] }),
    delete: (id) => ({ tag: "delete", val: id }),
  },
  {
    // Not undefined, which is more likely a slip than a tag to take off.
    setTag: [text, text, must((v) => v === null || typeof v === "string", orNone)],
    addNode: [text, place, someTags],
    addWay: [text, list(text), someTags],
    addRelation: [text, members, someTags],
    moveNode: [text, place],
    setNodes: [text, list(text)],
    setMembers: [text, members],
    delete: [text],
  },
);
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
  globalThis.geometry = safeGeometry;
  globalThis.edit = shortEdit;
  globalThis.net = safeNet;
  globalThis.Date = ClocklessDate;
  Dated.prototype.constructor = ClocklessDate;
  globalThis.performance = { now: noClock };
  globalThis.console = { log: printed("info"), info: printed("info"), debug: printed("info"), warn: printed("warning"), error: printed("error") };
  try {
    plugin = (0, eval)(source + "\n;({ run: typeof run === 'function' ? run : null, check: typeof check === 'function' ? check : null, act: typeof act === 'function' ? act : null, review: typeof review === 'function' ? review : null })");
  } catch (error) {
    throw (error instanceof Wrong ? error.message : String(error)) + where(error);
  }
  return ["run", "check", "act", "review"].filter((name) => plugin[name]);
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

export function act(name, area, params) {
  try {
    return answered("act", plugin.act(name, area, JSON.parse(params)));
  } catch (error) {
    throw said(error);
  }
}

export function review(name, area, findings, params) {
  try {
    return answered("review", plugin.review(name, area, findings, JSON.parse(params)));
  } catch (error) {
    throw said(error);
  }
}

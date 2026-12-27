// A check in JavaScript: this file and plugin.json are the whole plugin.
// Edit them with the plugin added to Mapache from this folder and followed
// (Settings > Plugins), and each save is loaded.
//
// What `host` offers, and what a check is given and answers, is in
// plugins/api/plugin.wit.

const STREETS = "highway name | place=square name";
const METRES = 300;
// A street may have a name in each language, and others besides.
const NAMES = ["name", "name:*", "alt_name", "alt_name:*", "official_name", "official_name:*", "loc_name", "short_name", "old_name"];

const TEXTS = {
  en: { change: (name) => `Change to “${name}”` },
  es: { change: (name) => `Cambiar a «${name}»` },
};

// Mapache calls it with some of the objects plugin.json asks for at a time.
function check(name, objects) {
  const texts = TEXTS[host.language()] || TEXTS.en;
  const issues = [];
  for (const object of objects) {
    const street = object.tags.find((t) => t.key === "addr:street").value;
    // A building's corners, or the point itself; those of its walls, when
    // it is a relation. One not downloaded has no place.
    const parts = object.members.length ? host.get(object.members.map((m) => m.id)) : [object];
    const at = parts.flatMap((o) => o.places).find((p) => p);
    // With part of the surroundings missing, the street may be there.
    if (!at || !host.loaded(at, METRES)) continue;

    const near = host.values(STREETS, NAMES, at, METRES).flatMap((v) => v.split(";").map((n) => n.trim()));
    if (near.length === 0 || near.includes(street)) continue;

    const issue = { severity: "info", detail: street, ids: [object.id], key: "addr:street" };
    const meant = closest(street, near);
    if (meant) {
      // Offered: it is changed only if the user says so.
      issue.severity = "warning";
      issue.fix = { label: texts.change(meant), edits: [{ tag: "set-tag", val: [object.id, "addr:street", meant] }] };
    }
    issues.push(issue);
  }
  return issues;
}

// The name `street` seems to be a misspelling of, if there is only one.
function closest(street, names) {
  let best = [];
  let least = Infinity;
  for (const name of new Set(names)) {
    const d = distance(street, name);
    if (d < least) {
      least = d;
      best = [];
    }
    if (d === least && d < Infinity) best.push(name);
  }
  return best.length === 1 ? best[0] : undefined;
}

// How many letters apart two names are, word by word: a slip in a word of
// four letters or more. "Calle 5" and "Calle 6", or "Calle A" and "Calle B",
// are two streets, not a mistake.
function distance(a, b) {
  const [as, bs] = [words(a), words(b)];
  if (as.length !== bs.length) return Infinity;
  let sum = 0;
  for (let i = 0; i < as.length; i++) {
    if (as[i] === bs[i]) continue;
    const most = Math.floor(Math.max(as[i].length, bs[i].length) / 4);
    if (Math.abs(as[i].length - bs[i].length) > most || /\d/.test(as[i] + bs[i])) return Infinity;
    const d = letters(as[i], bs[i]);
    if (d > most) return Infinity;
    sum += d;
  }
  return sum;
}

// Without capitals and accents, which are the commonest slips. Kept: the
// same streets come up for every address of a town.
const known = new Map();
function words(name) {
  let w = known.get(name);
  if (!w) {
    w = name.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").split(/[\s-]+/).filter(Boolean);
    known.set(name, w);
  }
  return w;
}

// Letters added, taken off, changed or swapped with the next from `a` to
// `b`.
function letters(a, b) {
  const d = Array.from({ length: a.length + 1 }, (_, i) => [i]);
  for (let j = 1; j <= b.length; j++) d[0][j] = j;
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      const same = a[i - 1] === b[j - 1];
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (same ? 0 : 1));
      const swapped = i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1];
      if (swapped) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
    }
  }
  return d[a.length][b.length];
}

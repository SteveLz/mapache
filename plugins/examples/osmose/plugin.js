// An action in JavaScript: it asks a site about the area in view and lists
// what it answers. Mapache runs it only when the user asks for it. `act` gets
// the area and nothing else of what is open; `review` sees what the user has
// edited near its findings, and has no network.

const SITE = "https://osmose.openstreetmap.fr";
const API = `${SITE}/api/0.3`;
// Osmose answers by tiles, the squares web maps are made of, which it can keep
// ready for everybody. It has them for these zooms.
const FARTHEST = 7;
const CLOSEST = 18;
// The most it gives of a tile: one with as many may have more.
const FULL = 100;
// The tiles to begin with, and all that may be asked for: with the names, the
// 20 requests that a plugin has.
const FIRST = 9;
const MOST = 19;
// Degrees, some 20 km: a larger area has too many issues anyway.
const WIDEST = 0.2;
// Metres: what the user edited so near an issue may have mended it.
const NEAR = 10;

const TEXTS = {
  en: { closer: "Zoom in: there are too many issues in an area this large", edited: "Edited nearby" },
  es: { closer: "Acércate más: hay demasiados problemas en una zona tan grande", edited: "Editado cerca" },
};
const texts = () => TEXTS[host.language()] || TEXTS.en;

function act(action, area) {
  if (area.north - area.south > WIDEST || area.east - area.west > WIDEST) throw texts().closer;
  const issues = issuesIn(area);
  if (issues.length === 0) return [];
  const kinds = kindsByNumber();
  return issues.map(({ uuid, item, class: number, at }) => {
    const kind = kinds.get(`${item}/${number}`) || {};
    return {
      title: said(kind.title) || `${item}/${number}`,
      detail: said(kind.group),
      // 1 is the most serious of three levels.
      severity: kind.level === 1 ? "warning" : "info",
      ids: [],
      at,
      link: `${SITE}/en/issue/${uuid}`,
    };
  });
}

// Osmose's analysis is older than what the user has just done, and its tiles
// don't say which objects an issue is about: says where it may be mended.
function review(action, area, findings) {
  return findings.map((found, finding) => {
    const edited = host.find("modified", found.at, NEAR, 1).length > 0;
    return edited ? { finding, detail: [texts().edited, found.detail].filter(Boolean).join(" · ") } : { finding };
  });
}

function issuesIn(area) {
  const issues = [];
  const waiting = tilesOver(area);
  for (let asked = 1; waiting.length > 0; asked++) {
    // Part of the issues would look like all of them.
    if (asked + waiting.length - 1 > MOST) throw texts().closer;
    const tile = waiting.shift();
    const { features } = JSON.parse(net.fetch(`${API}/issues/${tile.zoom}/${tile.x}/${tile.y}.geojson`));
    if (features.length >= FULL && tile.zoom < CLOSEST) {
      waiting.push(...quarters(tile).filter((quarter) => isOver(quarter, area)));
      continue;
    }
    for (const { geometry, properties } of features) {
      const [lon, lat] = geometry.coordinates;
      if (lat >= area.south && lat <= area.north && lon >= area.west && lon <= area.east) issues.push({ ...properties, at: { lat, lon } });
    }
  }
  return issues;
}

// The smallest tiles that cover the area without being too many.
function tilesOver(area) {
  for (let zoom = CLOSEST; ; zoom--) {
    const first = tileAt(area.north, area.west, zoom);
    const last = tileAt(area.south, area.east, zoom);
    const columns = last.x - first.x + 1;
    const rows = last.y - first.y + 1;
    if (columns * rows > FIRST && zoom > FARTHEST) continue;
    return Array.from({ length: columns * rows }, (_, i) => ({ zoom, x: first.x + (i % columns), y: first.y + Math.floor(i / columns) }));
  }
}

function tileAt(lat, lon, zoom) {
  const across = 2 ** zoom;
  const angle = (lat * Math.PI) / 180;
  return {
    x: Math.floor(((lon + 180) / 360) * across),
    y: Math.floor(((1 - Math.asinh(Math.tan(angle)) / Math.PI) / 2) * across),
  };
}

function quarters({ zoom, x, y }) {
  return [0, 1, 2, 3].map((i) => ({ zoom: zoom + 1, x: 2 * x + (i % 2), y: 2 * y + Math.floor(i / 2) }));
}

function isOver({ zoom, x, y }, area) {
  const first = tileAt(area.north, area.west, zoom);
  const last = tileAt(area.south, area.east, zoom);
  return x >= first.x && x <= last.x && y >= first.y && y <= last.y;
}

// What each kind of issue is called and how serious it is, in the language of
// Mapache, which is asked for with the page. Osmose lets it be kept, so it
// isn't asked for each time.
function kindsByNumber() {
  const { categories } = JSON.parse(net.fetch(`${API}/items`));
  const items = categories.flatMap((category) => category.items);
  return new Map(items.flatMap((item) => item.class.map((kind) => [`${item.item}/${kind.class}`, { title: kind.title, level: kind.level, group: item.title }])));
}

// Some names have gaps for the tags of each issue ("{{0.key}} is wrong"), which
// only its page fills.
function said(text) {
  return ((text && text.auto) || "").replace(/\{\{.*?\}\}/g, "…");
}

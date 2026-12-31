// An action in JavaScript: it asks a site about the area in view and lists
// what it answers. Mapache runs it only when the user asks for it, and
// gives it the area and nothing else of what is open.

const SITE = "https://osmose.openstreetmap.fr";
// The most Osmose gives at once.
const MOST = 500;
// Degrees, some 20 km: a larger area has more than that anyway.
const WIDEST = 0.2;

const TEXTS = {
  en: { closer: "Zoom in: there are too many issues in an area this large" },
  es: { closer: "Acércate más: hay demasiados problemas en una zona tan grande" },
};

function act(action, area) {
  const texts = TEXTS[host.language()] || TEXTS.en;
  if (area.north - area.south > WIDEST || area.east - area.west > WIDEST) throw texts.closer;

  const box = [area.west, area.south, area.east, area.north].map((d) => d.toFixed(5)).join(",");
  const answer = JSON.parse(net.fetch(`${SITE}/api/0.3/issues?bbox=${box}&full=true&limit=${MOST}`));
  // Part of them would look like all of them.
  if (answer.issues.length >= MOST) throw texts.closer;

  return answer.issues.map((issue) => ({
    // In the language of Mapache, which is asked for with the page.
    title: said(issue.title),
    detail: said(issue.subtitle),
    // 1 is the most serious of three levels.
    severity: issue.level === 1 ? "warning" : "info",
    ids: objects(issue.osm_ids),
    at: { lat: issue.lat, lon: issue.lon },
    link: `${SITE}/en/issue/${issue.id}`,
  }));
}

function said(text) {
  return (text && text.auto) || "";
}

// { nodes: [1], ways: [2] } as Mapache writes it: "n1", "w2".
function objects(ids) {
  const letters = { nodes: "n", ways: "w", relations: "r" };
  return Object.entries(ids || {}).flatMap(([type, list]) => (letters[type] ? list.map((id) => letters[type] + id) : []));
}

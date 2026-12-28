// A tool in JavaScript that draws areas: it works out where each parking
// space goes, looks at what is there already, and answers with the points and
// areas to add. Mapache checks them, previews them and adds them as one step
// the user can undo.
//
// What it can use is explained in plugins/REFERENCE.md.

// The most spaces at once.
const MOST = 200;
// What a space doesn't go over. How near to look for it, in metres.
const TAKEN = "amenity=parking_space | building building!=roof";
const NEAR = 30;
// Two spaces that touch, or nearly, aren't one over the other.
const TOUCH = 0.2;

const TEXTS = {
  en: {
    whole: "Download the whole line first",
    none: "There is no room for a space there",
    many: `There is room for more than ${MOST} spaces: say how many`,
    left: (n) => (n === 1 ? "1 space left out, as something is there" : `${n} spaces left out, as something is there`),
  },
  es: {
    whole: "Descarga antes toda la línea",
    none: "Ahí no cabe ninguna plaza",
    many: `Caben más de ${MOST} plazas: indica cuántas`,
    left: (n) => (n === 1 ? "1 plaza omitida, porque ya hay algo ahí" : `${n} plazas omitidas, porque ya hay algo ahí`),
  },
};

function run(tool, selection, params) {
  const texts = TEXTS[host.language()] || TEXTS.en;
  const [way] = host.get(selection);
  // A node that wasn't downloaded has no place.
  if (way.places.some((place) => !place)) throw texts.whole;

  const right = params.side === "right" ? 1 : -1;
  const [wide, deep] = params.placed === "across" ? [params.width, params.length] : [params.length, params.width];
  // Where the spaces begin: the line, moved to that side.
  const edge = geometry.offset(way.places, right * params.gap);

  const edits = [];
  const spaces = [];
  let leftOut = 0;
  // The spaces drawn along the straight pieces before, which one may go over
  // where the line turns.
  const drawn = [];
  for (let piece = 1; piece < edge.length; piece++) {
    const [from, to] = [edge[piece - 1], edge[piece]];
    const bearing = geometry.bearing(from, to);
    const length = geometry.distance(from, to);
    const fit = Math.floor(length / wide);
    // As much room at one end as at the other.
    const start = (length - fit * wide) / 2;
    const at = (along, back) => geometry.towards(geometry.towards(from, bearing, along), bearing + 90 * right, back);

    // A space shares its corners with the next.
    const corners = new Set();
    const corner = (n, back) => {
      const id = `new:${piece}-${n}-${back ? "back" : "front"}`;
      if (!corners.has(id)) edits.push(edit.addNode(id, at(start + n * wide, back)));
      corners.add(id);
      return id;
    };

    const here = [];
    for (let n = 0; n < fit && spaces.length < (params.count ?? Infinity); n++) {
      const [a, b] = [start + n * wide + TOUCH, start + (n + 1) * wide - TOUCH];
      const inner = [at(a, TOUCH), at(b, TOUCH), at(b, deep - TOUCH), at(a, deep - TOUCH), at(a, TOUCH)];
      if ([...drawn, ...around(inner[0])].some((other) => overlap(inner, other))) {
        leftOut++;
        continue;
      }
      if (spaces.length === MOST) throw texts.many;
      const first = corner(n, 0);
      const id = `new:${piece}-${n}`;
      edits.push(edit.addWay(id, [first, corner(n + 1, 0), corner(n + 1, deep), corner(n, deep), first], { amenity: "parking_space" }));
      spaces.push(id);
      here.push(inner);
    }
    drawn.push(...here);
  }
  if (spaces.length === 0) throw leftOut ? texts.left(leftOut) : texts.none;
  return { edits, select: spaces, message: leftOut ? texts.left(leftOut) : null };
}

// The outlines of what is near a place and may be in the way.
function around(place) {
  const ids = host.find(TAKEN, place, NEAR, 100);
  return host.get(ids).map((object) => object.places).filter((outline) => outline.length && outline.every((p) => p));
}

// Whether one area is over another: their outlines cross, or one is inside.
function overlap(a, b) {
  return geometry.crossings(a, b).length > 0 || geometry.inside(b, a[0]) || geometry.inside(a, b[0]);
}

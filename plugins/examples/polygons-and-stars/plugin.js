// A tool in JavaScript that draws a shape worked out from a few numbers: a
// regular polygon or a star around the selected point. Mapache shows it on the
// map as the user changes them, and draws it as one step they can undo.
//
// What it can use is explained in plugins/REFERENCE.md.

// How many corners, if the user leaves it on Auto.
const CORNERS = { polygon: 8, star: 5 };

function run(tool, selection, params) {
  const [center] = host.get(selection);
  const [middle] = center.places;

  const star = params.shape === "star";
  const corners = params.corners ?? CORNERS[params.shape];
  // A star has an inner corner between each two of the others.
  const points = star ? corners * 2 : corners;
  const edits = [];
  const outline = [];
  for (let i = 0; i < points; i++) {
    const inner = star && i % 2 === 1;
    const metres = inner ? (params.radius * params.inner) / 100 : params.radius;
    // Clockwise, the first one to the north unless it is turned.
    const bearing = params.turned + (i * 360) / points;
    const id = `new:corner-${i}`;
    edits.push(edit.addNode(id, geometry.towards(middle, bearing, metres)));
    outline.push(id);
  }
  // An area ends where it starts.
  edits.push(edit.addWay("new:shape", [...outline, outline[0]]));

  // The point was only there to say where, unless it is something by itself
  // or part of something else.
  if (center.tags.length === 0 && host.parents(center.id).length === 0) edits.push(edit.delete(center.id));
  return { edits, select: ["new:shape"] };
}

// What {{name}} does. What it is called, the selection its tool takes and
// the objects its check is given are in plugin.json.
//
// What it can use, and what each function is given and answers:
// https://github.com/oxcar/mapache/blob/main/plugins/README.md
//
// Your editor may know it too: with jsconfig.json and mapache.d.ts here, VS
// Code and others complete the names and mark what isn't right.

// A tool, run on the selection. It answers with the edits it proposes:
// Mapache checks them, previews them and makes them one step to undo.
/** @type {mapache.Run} */
function run(tool, selection, params) {
  const [way] = host.get(selection);
  // A node that wasn't downloaded has no place.
  if (way.places.some((place) => !place)) throw "Download the whole line first";
  const at = geometry.along(way.places, params.metres);
  return { edits: [edit.addNode("new:1", at, { highway: "street_lamp" })], select: ["new:1"] };
}

// A check, given some of the objects at a time. It answers with what it
// finds wrong, each with a fix if there is one.
/** @type {mapache.Check} */
function check(name, objects) {
  /** @type {mapache.Issue[]} */
  const issues = [];
  for (const object of objects) {
    const value = object.tags.find((t) => t.key === "name").value;
    const right = value.trim().replace(/ +/g, " ");
    if (value === right) continue;
    issues.push({
      severity: "warning",
      detail: value,
      ids: [object.id],
      key: "name",
      fix: { label: `Change to “${right}”`, edits: [edit.setTag(object.id, "name", right)] },
    });
  }
  return issues;
}

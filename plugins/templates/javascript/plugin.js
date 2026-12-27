// What {{name}} does. What it is called, the selection its tool takes and
// the objects its check is given are in plugin.json.
//
// What `host` offers, and what each function is given and answers:
// https://github.com/oxcar/mapache/blob/main/plugins/README.md

// A tool, run on the selection. It answers with the edits it proposes:
// Mapache checks them, previews them and makes them one step to undo.
function run(tool, selection, params) {
  const [way] = host.get(selection);
  // A node that wasn't downloaded has no place.
  if (way.places.some((place) => !place)) throw "Download the whole line first";
  const at = host.along(way.places, params.metres);
  const tags = [{ key: "highway", value: "street_lamp" }];
  return { edits: [{ tag: "add-node", val: ["new:1", at, tags] }], select: ["new:1"] };
}

// A check, given some of the objects at a time. It answers with what it
// finds wrong, each with a fix if there is one.
function check(name, objects) {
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
      fix: { label: `Change to “${right}”`, edits: [{ tag: "set-tag", val: [object.id, "name", right] }] },
    });
  }
  return issues;
}

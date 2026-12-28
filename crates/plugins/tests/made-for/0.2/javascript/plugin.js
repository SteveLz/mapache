// All that version 0.2 of the interface has, used once. `rust/src/lib.rs`
// beside it does the same.

const yes = (is) => (is ? "yes" : "no");
const round = (n) => n.toFixed(0);

function run(tool, selection, params) {
  const [way] = host.get(selection);
  const line = way.places;
  const start = line[0];
  const benches = host.find("amenity=bench", start, 500, 5);
  const colours = host.values("amenity=bench", ["colour"], start, 500);
  const at = host.get(benches.slice(0, 1))[0].places[0];
  const ring = [{ lat: -0.001, lon: 0.0004 }, { lat: 0.001, lon: 0.0004 }, { lat: 0.001, lon: 0.0015 }, { lat: -0.001, lon: 0.0015 }];
  const g = geometry;
  const foot = g.nearest(line, at);
  const crossings = g.crossings(line, ring);
  const message = [
    tool, params.metres, params.many ?? "auto", yes(params.lit), params.called, params.side, "|",
    host.language(), benches.join(), colours.join(), host.parents(way.id).join() + host.parents(way.nodes[0]).join(), yes(host.loaded(start, 100)) + yes(way.edited) + yes(way.incomplete), "|",
    round(g.length(line)), round(g.area(ring) / 100), yes(g.inside(ring, at)) + yes(g.inside(ring, start)), round(g.bearing(start, line[1])),
    round(g.distance(start, g.towards(start, 90, params.metres))), round(g.distance(start, g.along(line, params.metres))),
    round(foot.metres), round(foot.along), foot.piece, crossings.length, `${crossings[1].pieceA}${crossings[1].pieceB}`, round(g.distance(start, g.offset(line, params.metres)[0])),
  ].join(" ");
  host.log("info", "ran");
  return {
    edits: [
      edit.setTag(way.id, "name", params.called),
      edit.setTag(way.id, "note", null),
      edit.addNode("new:corner", { lat: 0.001, lon: 0 }, { entrance: "yes" }),
      edit.addWay("new:house", [way.nodes[0], way.nodes[1], "new:corner", way.nodes[0]], [{ key: "building", value: "yes" }]),
      { tag: "add-relation", val: ["new:site", [{ id: "new:house", role: "house" }], [{ key: "type", value: "site" }]] },
      edit.moveNode(benches[0], { lat: 0.0002, lon: 0.0005 }),
      edit.setNodes(way.id, way.nodes.slice(0, 2)),
      edit.setMembers("r1", [{ id: way.id, role: "b" }]),
      edit.delete(benches[1]),
    ],
    select: ["new:site"],
    message,
  };
}

function check(name, objects) {
  return objects.map((o) => {
    const colour = o.tags.find((t) => t.key === "colour").value;
    return {
      severity: "warning",
      detail: `${name} ${colour} ${host.find("highway", o.places[0], 100, 1).join()}`,
      ids: [o.id],
      key: "colour",
      fix: { label: "Blue", edits: [edit.setTag(o.id, "colour", "blue")] },
      at: o.places[0],
    };
  });
}

function act(action, area, params) {
  const title = net.fetch(`https://example.org/${action}?${area.south},${area.west},${area.north},${area.east}`);
  return [{ title, detail: JSON.stringify(params), severity: "info", ids: ["w1"], at: { lat: area.south, lon: area.west }, link: "https://example.org/page", data: "blue" }];
}

function review(action, area, findings, params) {
  const f = findings[0];
  const [way] = host.get(f.ids);
  const bench = host.find("amenity=bench", way.places[0], 100, 1);
  return [
    {
      finding: 0,
      title: `${action}: ${f.title}`,
      detail: `${f.data} ${area.south} ${JSON.stringify(params)}`,
      severity: "warning",
      ids: bench,
      at: way.places[0],
      fix: { label: "Blue", edits: [edit.setTag(bench[0], "colour", f.data)] },
    },
  ];
}

# Writing a Mapache plugin

A plugin adds tools, checks and actions to Mapache. It is a folder with two files:
`plugin.json`, which says what it brings, and its code, a single
`plugin.js` or a WebAssembly file made from Rust.

> [!IMPORTANT]
> **Plugins are experimental**, and more will come. A plugin made for this
> version of the interface, 0.2, goes on running in later Mapaches: what is new
> is added beside it. Those made for 0.1, the first draft, don't run any more:
> see [what changed](#from-01-to-02). If something you need is missing, open
> an [issue](https://github.com/oxcar/mapache/issues).

- [What a plugin can do](#what-a-plugin-can-do)
- [Where it shows in Mapache](#where-it-shows-in-mapache)
- [Start one](#start-one)
- [The code](#the-code)
- [The five examples, explained](#the-five-examples-explained)
- [Tests](#tests)
- [From 0.1 to 0.2](#from-01-to-02)
- [Sharing it](#sharing-it)
- [Reference](REFERENCE.md): every field, function and limit

## What a plugin can do

It brings any of these, one or many of each:

| | Works on | Gives | Runs |
| --- | --- | --- | --- |
| **Tool** | what the user selected | edits, one step to undo | when the user runs it, and to preview it |
| **Check** | what the user created or changed, the lines whose points they moved, and what is around it | warnings and notes, each with a fix if there is one | by itself, as the data changes, without slowing editing |
| **Action** | the area on the screen, and then, if it has a **review**, what it found beside the open data | a list of places and objects, each with a fix if its review has one | when the user clicks its button |

What it can read and change:

| | Tool | Check | Action | An action's review |
| --- | --- | --- | --- | --- |
| Read tags, places, a line's nodes, a relation's members | yes | yes | no | yes |
| Read any object by its id | yes | those it checks and what `around` asks for | no | those its findings name and what `around` asks for |
| Search for objects near a place, or the values a tag has there (up to 1000 m) | yes | what `around` asks for | no | what `around` asks for |
| Set and remove tags, on points, lines and relations | yes, of any object | in a fix, of the issue's objects | no | in a fix, of the finding's objects |
| Move points, change which points a line has and which members a relation has, delete | yes, any object | in a fix, the issue's objects | no | in a fix, the finding's objects |
| Make points, lines, areas and relations | yes | in a fix | no | in a fix |
| Choose what is selected afterwards, and say how it went | yes | no | no | no |
| Ask a website | no | no | the ones in `plugin.json` | no |

### What it can't do yet

- **Search the whole map**: only up to 1000 m from a place.
- **Make all the fixes of a list at once**: the user makes each. Hundreds of
  changes taken from a website are an import, which OpenStreetMap asks to be
  discussed first.
- **Change the interface**: it has no windows, panels, fields, toolbar buttons
  or map drawings of its own (only Mapache's marks of what an action finds), no
  imagery and no map styles. What it brings shows in [the places below](#where-it-shows-in-mapache), drawn by Mapache.
- **Set a keyboard shortcut** itself: the user can give it one.
- **Do something when** the user clicks, selects, opens a file or uploads.
- **Keep anything** from one session to the next, or have settings of its own.

If one of these stops you, say in an
[issue](https://github.com/oxcar/mapache/issues) what you want to make.

### What it never will

Open files, upload, start programs, see accounts or passwords, turn itself or
another plugin on, or send a website the data that is open. Tools, checks and
reviews read the data and have no network; actions have the network and get only
the area.

### You may not need one

| To… | Use |
| --- | --- |
| Add presets, form fields, links, or rules about tags | [a pack](../packs/README.md), with no code |
| Change how the map looks | [a map style](../docs/guide/map.md) (MapCSS) |
| Repeat some steps | [a macro](../docs/guide/automation.md#lists-of-actions-and-macros) |
| Drive Mapache from a program of yours, with its actions | [`mapache-cli`](../docs/guide/automation.md) |

## Where it shows in Mapache

You write texts and an icon's name in `plugin.json`; Mapache draws the rest, so
a plugin looks like any other part of it, in the light theme and the dark one.

### A tool

The tool of [`tree-row`](examples/tree-row). With a line selected, its icon is
the two trees, last but one. Pointed at, the map shows in blue the trees it would
add:

![A tool's icon beside the map, and a preview of the points it would add](images/icon.jpg)

And once it is run:

![Its Adjust panel, the trees it added and its step in the History tab](../docs/guide/images/plugin-tool.jpg)

- **Beside the map**, an icon when the selection is one it takes, and in the
  **radial menu** (right-click).
- In the **Tools menu**, under the plugin's name, and in the **command bar**
  (`Ctrl+K` / `⌘K`), by its name.
- **On the map**, what it would add, move or delete, as the pointer goes over its
  icon; or, by the pointer, the error it throws. Tags it would change aren't
  shown until it is run.
- The **Adjust panel**, after running it, with a field for each of its `params`:
  a number, a checkbox, a text or a choice. Changing one runs the tool again.
- The **History** tab: its step, with the plugin's name.
- The **bar at the bottom**: its `hint` when the selection isn't one it takes,
  and any error it throws or `message` it answers.

### A check

The check of [`street-names`](examples/street-names):

![A check's issues in the Issues tab, and one of them under its field](images/check.jpg)

- The **Issues** tab: a group with the check's `title` and a plug icon, and a
  row for each issue with its objects, its `detail` and a **Fix** button, which
  says the fix's `label` when pointed at. A click on the row goes to it, or to
  its `at`.
- The **properties panel**, with the object selected: the title under the field
  of the issue's `key`, and a button with the fix's `label`.
- **Settings → Validation**, where the user can turn it off or change whether it
  is a warning or a note.
- The user can ignore one issue or all like it. They never stop an upload.

### An action

The action of [`osmose`](examples/osmose), with made-up answers:

![An action's button in the Issues tab, and what it found](images/action.jpg)

- The **Issues** tab: a button with its name and icon, and below it the list of
  what it found. Each row has a `title`, its objects, a `detail`, and an icon
  that opens its `link`. A click selects the objects that are open, and takes
  the map there.
- The **map**, while that list is open: a mark for each, at its `at` or, without
  one, on the first of its objects that is open. Those close together share a
  mark with a number.
- With a [review](#an-actions-review), a **Fix** button on the rows that have
  one, which shows what it would change while it is pointed at, as that of a
  check's issue does; and how many findings were left out. The list follows the data as the
  user edits, without asking the website again.
- The **command bar**, by its name.

### The plugin itself

![What the user is told before adding a plugin](images/ask.jpg)

**Settings → Plugins** shows its name, description, version, author, licence and
page, and what it connects to with the `reason` you give, before adding it. Then
it has the switch to turn it on and off, and its log.

### In scripts, macros and AI agents

Its tools and actions are actions of Mapache as any other:
`tool.<plugin>.<tool>` and `plugin.<plugin>.<action>`. A shortcut (**Settings →
Keyboard and mouse**), a macro, `mapache-cli` and an AI agent can run them, once
the user has added the plugin. None of those can add one or turn it on.

## Start one

`mapache-cli` comes with Mapache ([where it
is](../docs/guide/automation.md)). The folder's name is the plugin's id:
lower-case letters, digits and hyphens.

```sh
mapache-cli plugin new my-plugin
mapache-cli plugin test my-plugin
```

It has a tool, a check and a test of each, to change into yours. In JavaScript
it has `jsconfig.json` and `mapache.d.ts` too: with them, VS Code and other
editors complete the names of the interface, say what each thing is and mark
what isn't right as you write. Mapache doesn't need them. Then add
the folder in **Settings → Plugins**, and turn on **Load it again when its
files change**: each save is loaded, and when it can't be, the page says why
and the one before stays.

JavaScript needs nothing installed. Rust is faster, which a check of a whole
city notices and a tool doesn't.

### In Rust

```sh
rustup target add wasm32-unknown-unknown
mapache-cli plugin new my-plugin --rust
cd my-plugin
cargo build --release --target wasm32-unknown-unknown
mapache-cli plugin test .
```

The folder `mapache/` in it has the interface and the SDK
([`sdk/`](sdk/src/lib.rs)) of the Mapache that made it. Any language that
makes WebAssembly components can be used, with
[`api/plugin.wit`](api/plugin.wit).

## The code

In JavaScript, a function for each kind of thing it brings. In Rust, the same
four of the trait `Plugin`. The first argument says which of them, by its `id`
in `plugin.json`.

| | Is given | Answers |
| --- | --- | --- |
| `run(tool, selection, params)` | the ids selected, and a value for each parameter | `{ edits, select, message }` |
| `check(name, objects)` | some of the objects, whole | a list of issues |
| `act(name, area, params)` | `south`, `west`, `north`, `east`. `params` is empty for now | a list of findings |
| `review(name, area, findings, params)` | what `act` found, some at a time | which of them still stand, and their fixes |

All they can ask of Mapache is in `host` and `geometry`, and in `net` for
actions:

| | |
| --- | --- |
| `host.get(ids)` | the objects with those ids |
| `host.find(search, place, metres, most)` | the ids of what is near a place, the nearest first |
| `host.parents(id)` | the ids of the lines and relations an object is in |
| `host.values(search, keys, place, metres)` | which values those keys have near a place |
| `host.loaded(place, metres)` | whether all around a place was downloaded |
| `host.language()` | the language of the interface |
| `host.log(level, text)` | a line in the plugin's log |
| `geometry.length(line)`, `.distance(a, b)`, `.area(ring)`, `.bearing(a, b)` | measures |
| `geometry.along(line, metres)`, `.towards(place, bearing, metres)`, `.offset(line, metres)` | places |
| `geometry.nearest(line, place)`, `.crossings(a, b)`, `.inside(ring, place)` | how things lie |
| `net.fetch(url)` | the text of a page |

In JavaScript, `edit` writes the edits: `edit.setTag(id, key, value)`,
`edit.addNode(id, place, tags)` and the rest.

Each is explained, with every field, in the [reference](REFERENCE.md).

### Some to start from

A tool that sets a tag on all that is selected, and removes another:

```js
function run(tool, selection, params) {
  const edits = selection.flatMap((id) => [edit.setTag(id, "lit", "yes"), edit.setTag(id, "note", null)]);
  return { edits, select: [] };
}
```

One that adds a point halfway along the selected line, and says why when it
can't:

```js
function run(tool, selection, params) {
  const [way] = host.get(selection);
  if (way.places.some((place) => !place)) throw "Download the whole line first";
  const middle = geometry.along(way.places, geometry.length(way.places) / 2);
  return {
    edits: [edit.addNode("new:1", middle, { amenity: "bench" })],
    select: ["new:1"],
  };
}
```

One that draws a square of 10 m around the selected point:

```js
function run(tool, selection, params) {
  const [node] = host.get(selection);
  const nodes = ["new:1", "new:2", "new:3", "new:4"];
  // To each corner, half the diagonal.
  const corner = (i) => geometry.towards(node.places[0], 45 + 90 * i, 5 * Math.SQRT2);
  return {
    edits: [
      ...nodes.map((id, i) => edit.addNode(id, corner(i))),
      edit.addWay("new:square", [...nodes, nodes[0]], { building: "yes" }),
    ],
    select: ["new:square"],
  };
}
```

A check of a tag's value, with a fix:

```js
function check(name, objects) {
  const issues = [];
  for (const object of objects) {
    const phone = object.tags.find((t) => t.key === "phone").value;
    if (!phone.startsWith("00")) continue;
    const right = "+" + phone.slice(2);
    issues.push({
      severity: "warning",
      detail: phone,
      ids: [object.id],
      key: "phone",
      fix: { label: `Change to ${right}`, edits: [edit.setTag(object.id, "phone", right)] },
    });
  }
  return issues;
}
```

with `"checks": [{ "id": "phone", "title": { "en": "Phone number starting with
00" }, "objects": "phone" }]`.

### Good to know

- **All the edits are made or none is**, in one step to undo. Mapache looks at
  them first: a tag has 255 characters at most, on one line.
- **What you return** has every field, `select` too (`[]` leaves the selection
  as it was); only what is marked optional can be left out, or be `null`. One it
  doesn't know is said in the log. A
  tag's value is a text: `"2"`, not `2`. When
  something isn't as it should be, the error says where: `run().edits[0].val[2]
  must be a text`.
- **To tell the user something**, `throw "Download the whole line first"` (or
  `throw new Error("…")`). Any other error is a mistake in the plugin: it goes
  to its log too, with its line. What `host` and `net` can't do is an error that
  you can catch. For a check, throwing is failing.
- **To print something**, `console.log(…)` or `host.log("info", "…")`: it goes
  to the plugin's log, and to the terminal with `mapache-cli`.
- **Some of the map may be missing.** A node that wasn't downloaded has no
  place, and what you don't find nearby may not have been downloaded: ask
  `host.loaded` before saying it isn't there.
- **A tool is also run to preview it**, as the pointer goes over its icon, and
  its edits aren't made. So it must be quick, and always give the same for the
  same selection. One that takes over a quarter of a second isn't previewed
  again until it is run and takes less.
- **A check is called again and again**, with some of the objects each time. It
  works on a copy, so a slow one doesn't slow editing.
- **Don't count on what a variable had.** One outside your functions may last
  from a call to the next, which is good to remember what takes long to work
  out, and may be gone at any time. Tools, checks, actions and reviews don't
  share them.
- **There is no clock**: `Date.now()` and `new Date()` are errors, and `new
  Date("2026-01-31")` works. Nor `import`, `setTimeout`, `async`, `URL`, `Intl`
  or `fetch`: use `encodeURIComponent` and `net.fetch`.
- **A tool can change objects that weren't selected**: the user is told how
  many.

## The five examples, explained

**These are only examples, not official Mapache plugins.** They show how a
plugin is written: three tools, a check and an action. They don't come with Mapache and aren't
maintained as features of it. Copy what you want from them.

### `tree-row`: a tool, in Rust

[`tree-row`](examples/tree-row) adds a row of trees along the selected line: as
many as the user says, or one every so many metres.

1. `plugin.json` says it takes one line (`"types": ["way"], "max": 1`) and has
   two parameters: `count`, that can be left empty, and `spacing`. That is all
   the Adjust panel needs.
2. `run` asks for the line with `host::get`, and stops with a message if part of
   it wasn't downloaded.
3. It asks for the line's length with `geometry::length`, and works out the gap
   between trees. There is half a gap at each end, so that the next row goes on
   evenly.
4. `geometry::along` gives the place of each tree, and an `AddNode` with
   `natural=tree` goes there: `new:1`, `new:2`…
5. It answers with those edits and the new trees selected. The line stays as it
   was.

**Look at it for**: parameters, geometry, new points.

### `polygons-and-stars`: a tool, in JavaScript

[`polygons-and-stars`](examples/polygons-and-stars) draws a regular polygon or a
star around the selected point. It is the shortest one that draws: a good one to
start from.

1. `plugin.json` says it takes one point, and has a parameter for each thing that
   can change. `corners` can be left empty: it is then 8 for a polygon and 5 for a
   star.
2. The corners go round the point, at the same angle from each other.
   `geometry.towards` gives the place of each, from a direction and a distance in
   metres. In a star, one in two is nearer the point.
3. Each is a new point, and `edit.addWay` joins them. It has no tags: the plugin
   can't know what it is, so it leaves the shape selected for the user to say.
4. The point selected is deleted only if it has no tags and `host.parents` gives
   nothing: it isn't in a line or a relation.

**Look at it for**: a shape from numbers, a new area, deleting with care.

### `parking-spaces`: a tool, in JavaScript

[`parking-spaces`](examples/parking-spaces) draws parking spaces along one side of
the selected line, those that fit or as many as the user says, but not over what
is there.

1. `plugin.json` has a parameter of each kind it needs: `side` and `placed` are
   choices, `count` can be left empty, and the rest are metres.
2. `geometry.offset` moves the line to the side, by the distance the user wants:
   the spaces begin there.
3. Along each straight piece, `geometry.towards` gives the corners, from the
   direction that `geometry.bearing` says.
4. Each corner is added once, and the two spaces that meet there have it in their
   nodes: `edit.addNode`, then `edit.addWay`, which ends where it starts.
5. Before drawing a space, `host.find` gives the buildings and the spaces near,
   and `host.get` their outlines. `geometry.crossings` and `geometry.inside` say
   if it would be over one of them, or over one it drew before a bend.
6. It answers with the edits, the spaces selected, and a `message` with how many
   it left out.

**Look at it for**: new areas, what is around, telling the user how it went.

### `street-names`: a check, in JavaScript

[`street-names`](examples/street-names) finds addresses whose street isn't the
name of any street or square nearby, and offers the right one when it looks
misspelt.

1. `plugin.json` asks for the objects with `addr:street` (`objects`), and for
   the named streets and squares up to 300 m from them (`around`).
2. For each address, `check` takes its place: the point's, a corner of the
   building, or, for a relation, a corner of one of its members.
3. `host.loaded` says whether all those 300 m were downloaded. If not, it says
   nothing: the street may be in the part that is missing.
4. `host.values` gives the names of the streets there are, in any language. If
   the address has one of them, it is fine.
5. Otherwise it looks for the closest name, letter by letter. “Calle Mayro” is a
   slip for “Calle Mayor”: a warning, with a fix. “Calle 5” and “Calle 6” are
   two streets, so with nothing close enough it is a note, without a fix.

**Look at it for**: what is around an object, fixes, texts in two languages.

### `osmose`: an action, in JavaScript

[`osmose`](examples/osmose) asks [Osmose](https://osmose.openstreetmap.fr), a
quality checker, for the problems it found on the part of the map in view, and
lists them. It isn't made nor endorsed by Osmose's team.

1. `plugin.json` names the site in `network`, with the reason the user reads
   before adding the plugin, and says that the action has a `review`.
2. `act` gets the area. If it is too large, it says to zoom in, without asking
   the site for anything.
3. It asks for the tiles that cover the area, as web maps do: squares that are
   the same for everybody, so Osmose keeps them ready. Asking for the exact area
   took half a minute. Ask how a service prefers to be used: its team suggested
   this.
4. `net.fetch` asks for each and waits for it: there is no `async`. The answer is
   a text, which `JSON.parse` reads. A tile gives 100 issues at most, so one that
   is full is asked for again in quarters, up to the requests a plugin has.
5. The tiles only number each kind of issue. Its name and how serious it is are
   in a longer list, which Osmose lets be kept: Mapache doesn't ask for it again
   each time.
6. Each issue becomes a finding: a title, where it is, and a link to its page.
   The tiles don't say which objects it is about, so `ids` is `[]`.
7. Osmose's analysis is older than what the user has just done. So `review` looks
   for something edited near each issue, and says so in its `detail`. It doesn't
   leave the issue out: being near isn't enough to know that it was mended.

It offers no fixes, as Osmose's list has none. Osmose gets the area, the user's
language and their network address, and none of the data that is open.

**Look at it for**: a website, a list with links, a map asked for by tiles, a
review, tests without the network.

### An action's review

`act` never sees the open data, so on its own it lists what is mapped already.
`review` is given what it found, sees the data and has no network. What it says
never goes back to `act`, so a website can't be told what is open.

1. Add `review` to the action in `plugin.json`. The objects the findings name
   come by themselves; `around` is for what else is near them:

   ```json
   "review": { "around": { "query": "amenity=bench", "metres": 10 } }
   ```

2. In `act`, put in `data` what the review will need of each finding. It is a
   text, and is never shown.
3. In `review`, answer which findings still stand, by their place in the list.
   The rest are left out. Add a `fix` if you have one:

   ```js
   function review(action, area, findings) {
     return findings.flatMap((found, finding) => {
       if (host.find("amenity=bench", found.at, 10, 1).length > 0) return [];
       const edits = [edit.addNode("new:1", found.at, { amenity: "bench", ref: found.data })];
       return [{ finding, fix: { label: "Add the bench", edits } }];
     });
   }
   ```

It runs again each time the user stops editing, so it must be quick. Before
offering to add what a website has, check that its licence allows it in
OpenStreetMap.

## Tests

Each `tests/*.json` names a file of data beside it, and a tool or a check:

```json
{ "data": "street.osm", "tool": "lamp", "select": ["w1"], "params": { "metres": 20 } }
```

`mapache-cli plugin test <folder>` says what comes out. If it is right,
`--accept` writes it in the test as `expect` (a crash is never accepted), and
from then on the test fails when something else does. It has all that a tool
changed: the new objects whole, what is different in the others (tags, places,
nodes, members) and what was deleted, besides what is selected and its
`message`. `"language": "es"` runs it in that language.

The test of an action has an area, and a file with the answer for each
address it asks for. Tests never reach the network:

```json
{ "action": "issues", "area": [40, 0, 40.1, 0.1], "answers": { "https://example.org/a": "answer.json" } }
```

If the action has a review, the test also needs `data`, the file it looks at.
`left_out` in `expect` is how many findings it left out.

To try it on data of your own:

```sh
mapache-cli plugin issues my-plugin town.osm
mapache-cli plugin run my-plugin lamp town.osm w123 '{ "metres": 20 }'
mapache-cli plugin act my-plugin issues 40,0,40.1,0.1 town.osm
```

The file isn't changed. The last one does connect to the plugin's sites; the
file is for the action's review.

## From 0.1 to 0.2

The first draft had two edits and no search. To bring a plugin from it:

1. In `plugin.json`, `"api": "0.2"`.
2. `host.distance` and `host.along` are now `geometry.distance` and
   `geometry.along`.
3. In JavaScript, copy `jsconfig.json` and `mapache.d.ts` from a new
   `plugin new`, if you want your editor's help.
4. In Rust, take the folder `mapache/` that a new `plugin new --rust` makes,
   and give the new fields: `message: None` in an `Outcome` (or
   `..Outcome::default()`), `at: None` in an `Issue`, `data: None` in a
   `Finding`, and a third argument in `act`.

## Sharing it

- A plugin lives in your own repository. Give people its address, for **Add from
  an address…** in **Settings → Plugins**:
  - On GitHub, the page of the repository, or of the folder in it, that has
    `plugin.json`. It is taken from the branch shown.
  - For one that is built, as in Rust, attach `plugin.json` and the `.wasm` to a
    release, and give the page of your releases: the latest is taken. As a
    release has no folders, `file` has to be only a name, such as `"plugin.wasm"`.
  - On any other site, the `https` address of `plugin.json`, with the code beside
    it, where `file` says.
- They can also download its folder and add it from there.
- There is no list of plugins in Mapache yet. People get a new version with
  **Look for a new version**, which asks at the same address, so give one that
  stays: the page of your releases, not that of one of them. Change `version` each
  time. They are asked before it takes the place of the one they have, and told
  of any site it didn't connect to before.
- Mapache tells them that nobody has reviewed it. Say what it does and where its
  code is.
- What people upload with it is subject to OpenStreetMap's rules. A tool that
  changes many objects at once makes [automated
  edits](https://wiki.openstreetmap.org/wiki/Automated_Edits_code_of_conduct),
  and one that brings data from elsewhere, an
  [import](https://wiki.openstreetmap.org/wiki/Import/Guidelines).

## Licence

This folder (the interface, the SDK, the examples and what `plugin new`
makes) is in the public domain, under [CC0](LICENSE): copy what you want with
nothing to ask or mention. The rest of Mapache is under the GPL, version 3 or
later.

For your plugin, please choose a licence [compatible with the
GPL](https://www.gnu.org/licenses/license-list.html) and publish its code. A
list of plugins in Mapache, if there is one, will only have those.
`plugin new` writes `GPL-3.0-or-later`: change it if you choose another.

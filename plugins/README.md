# Writing a Mapache plugin

A plugin adds tools, checks and actions to Mapache. It is a folder with two files:
`plugin.json`, which says what it brings, and its code, a single
`plugin.js` or a WebAssembly file made from Rust.

> [!IMPORTANT]
> **Plugins are experimental.** What a plugin and Mapache say to each other
> may still change. Mapache says so when a plugin was made for another
> version, and doesn't run it. If something you need is missing, open an
> [issue](https://github.com/oxcar/mapache/issues).

- [What a plugin can do](#what-a-plugin-can-do)
- [Where it shows in Mapache](#where-it-shows-in-mapache)
- [Start one](#start-one)
- [The code](#the-code)
- [The three examples, explained](#the-three-examples-explained)
- [Tests](#tests)
- [Sharing it](#sharing-it)
- [Reference](REFERENCE.md): every field, function and limit

## What a plugin can do

It brings any of these, one or many of each:

| | Works on | Gives | Runs |
| --- | --- | --- | --- |
| **Tool** | what the user selected | edits, one step to undo | when the user runs it, and to preview it |
| **Check** | what the user created or changed, and what is around it | warnings and notes, each with a fix if there is one | by itself, as the data changes, without slowing editing |
| **Action** | the area on the screen | a list of places and objects | when the user clicks its button |

What it can read and change:

| | Tool | Check | Action |
| --- | --- | --- | --- |
| Read tags, places, a line's nodes, a relation's members | yes | yes | no |
| Read any object by its id | yes | those it checks and what `around` asks for | no |
| Know which values a tag has nearby (up to 1000 m) | yes | what `around` asks for | no |
| Set and remove tags, on points, lines and relations | yes, of any object | in a fix, of the issue's objects | no |
| Add points with tags | yes | in a fix | no |
| Choose what is selected afterwards | yes | no | no |
| Ask a website | no | no | the ones in `plugin.json` |

### What it can't do yet

- **Edit** anything else: draw or change lines and areas, move or delete
  objects, put a point into a line, or change a relation's members.
- **Search for objects**: `host.values` tells the values of tags nearby, not
  whose they are.
- **Change the interface**: it has no windows, panels, fields, toolbar buttons
  or map drawings of its own, no imagery and no map styles. What it brings shows
  in [the places below](#where-it-shows-in-mapache), drawn by Mapache.
- **Set a keyboard shortcut** itself: the user can give it one.
- **Do something when** the user clicks, selects, opens a file or uploads.
- **Keep anything** from one session to the next, or have settings of its own.

If one of these stops you, say in an
[issue](https://github.com/oxcar/mapache/issues) what you want to make.

### What it never will

Open files, upload, start programs, see accounts or passwords, turn itself or
another plugin on, or send a website the data that is open. Tools and checks
read the data and have no network; actions have the network and get only the
area.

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
- **On the map**, the points it would add, as the pointer goes over its icon; or,
  by the pointer, the error it throws. Tags it would change aren't shown until it
  is run.
- The **Adjust panel**, after running it, with a field for each of its `params`:
  a number, a checkbox, a text or a choice. Changing one runs the tool again.
- The **History** tab: its step, with the plugin's name.
- The **bar at the bottom**: its `hint` when the selection isn't one it takes,
  and any error it throws.

### A check

The check of [`street-names`](examples/street-names):

![A check's issues in the Issues tab, and one of them under its field](images/check.jpg)

- The **Issues** tab: a group with the check's `title` and a plug icon, and a
  row for each issue with its objects, its `detail` and a **Fix** button, which
  says the fix's `label` when pointed at. A click on the row goes to it.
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

It has a tool, a check and a test of each, to change into yours. Then add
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
three of the trait `Plugin`. The first argument says which of them, by its `id`
in `plugin.json`.

| | Is given | Answers |
| --- | --- | --- |
| `run(tool, selection, params)` | the ids selected, and a value for each parameter | `{ edits, select }` |
| `check(name, objects)` | some of the objects, whole | a list of issues |
| `act(name, area)` | `south`, `west`, `north`, `east` | a list of findings |

All they can ask of Mapache is in `host`, and in `net` for actions:

| | |
| --- | --- |
| `host.get(ids)` | the objects with those ids |
| `host.values(search, keys, place, metres)` | which values those keys have near a place |
| `host.loaded(place, metres)` | whether all around a place was downloaded |
| `host.distance(a, b)` | metres between two places |
| `host.along(line, metres)` | the place so far along a line |
| `host.language()` | the language of the interface |
| `host.log(level, text)` | a line in the plugin's log |
| `net.fetch(url)` | the text of a page |

Each is explained, with every field, in the [reference](REFERENCE.md).

### Some to start from

A tool that sets a tag on all that is selected, and removes another:

```js
function run(tool, selection, params) {
  const edits = selection.flatMap((id) => [
    { tag: "set-tag", val: [id, "lit", "yes"] },
    { tag: "set-tag", val: [id, "note", null] },
  ]);
  return { edits, select: [] };
}
```

One that adds a point halfway along the selected line, and says why when it
can't:

```js
function run(tool, selection, params) {
  const [way] = host.get(selection);
  if (way.places.some((place) => !place)) throw "Download the whole line first";
  let length = 0;
  for (let i = 1; i < way.places.length; i++) length += host.distance(way.places[i - 1], way.places[i]);
  const middle = host.along(way.places, length / 2);
  return {
    edits: [{ tag: "add-node", val: ["new:1", middle, [{ key: "amenity", value: "bench" }]] }],
    select: ["new:1"],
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
      fix: { label: `Change to ${right}`, edits: [{ tag: "set-tag", val: [object.id, "phone", right] }] },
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
  as it was); only what is marked optional can be left out, or be `null`. Tags
  are a list of `{ key, value }`, and a value is a text: `"2"`, not `2`. When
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
  out, and may be gone at any time. Tools, checks and actions don't share them.
- **There is no clock**: `Date.now()` and `new Date()` are errors, and `new
  Date("2026-01-31")` works. Nor `import`, `setTimeout`, `async`, `URL`, `Intl`
  or `fetch`: use `encodeURIComponent` and `net.fetch`.
- **A tool can change objects that weren't selected**: the user is told how
  many.

## The three examples, explained

**These are only examples, not official Mapache plugins.** They show how a
plugin is written, one of each kind. They don't come with Mapache and aren't
maintained as features of it. Copy what you want from them.

### `tree-row`: a tool, in Rust

[`tree-row`](examples/tree-row) adds a row of trees along the selected line: as
many as the user says, or one every so many metres.

1. `plugin.json` says it takes one line (`"types": ["way"], "max": 1`) and has
   two parameters: `count`, that can be left empty, and `spacing`. That is all
   the Adjust panel needs.
2. `run` asks for the line with `host::get`, and stops with a message if part of
   it wasn't downloaded.
3. It adds up the line's length with `host::distance`, and works out the gap
   between trees. There is half a gap at each end, so that the next row goes on
   evenly.
4. `host::along` gives the place of each tree, and an `AddNode` with
   `natural=tree` goes there: `new:1`, `new:2`…
5. It answers with those edits and the new trees selected. The line stays as it
   was.

**Look at it for**: parameters, geometry, new points.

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
   before adding the plugin.
2. `act` gets the area. If it is too large, it says to zoom in, without asking
   the site for anything.
3. `net.fetch` asks for the page and waits for it: there is no `async`. The
   answer is a text, which `JSON.parse` reads.
4. Each problem becomes a finding: a title, its objects as Mapache writes them
   (`n1`, `w2`), where it is, and a link to its page.

It only lists: the plugin never sees the data that is open, and Osmose gets the
area, the user's language and their network address.

**Look at it for**: a website, a list with links, tests without the network.

## Tests

Each `tests/*.json` names a file of data beside it, and a tool or a check:

```json
{ "data": "street.osm", "tool": "lamp", "select": ["w1"], "params": { "metres": 20 } }
```

`mapache-cli plugin test <folder>` says what comes out. If it is right,
`--accept` writes it in the test as `expect` (a crash is never accepted), and
from then on the test fails when something else does. `"language": "es"` runs it in that language.

The test of an action has an area, and a file with the answer for each
address it asks for. Tests never reach the network:

```json
{ "action": "issues", "area": [40, 0, 40.1, 0.1], "answers": { "https://example.org/a": "answer.json" } }
```

To try it on data of your own:

```sh
mapache-cli plugin issues my-plugin town.osm
mapache-cli plugin run my-plugin lamp town.osm w123 '{ "metres": 20 }'
mapache-cli plugin act my-plugin issues 40,0,40.1,0.1
```

The file isn't changed. The last one does connect to the plugin's sites.

## Sharing it

- A plugin lives in your own repository. People download its folder and add it
  in **Settings → Plugins**. For Rust, give them `plugin.json` with the built
  `.wasm` where `file` says.
- There is no list of plugins in Mapache yet, and no updates: people add a new
  version from its folder, over the one they have.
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

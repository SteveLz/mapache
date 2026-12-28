# Plugin reference

Every field, function and limit of a Mapache plugin. How to write one, with
examples, is in [Writing a Mapache plugin](README.md). The interface itself is
[`api/plugin.wit`](api/plugin.wit).

- [plugin.json](#pluginjson)
- [Objects and places](#objects-and-places)
- [What a tool answers](#what-a-tool-answers)
- [What a check answers](#what-a-check-answers)
- [What an action answers](#what-an-action-answers)
- [host](#host)
- [geometry](#geometry)
- [net](#net)
- [Limits](#limits)

## plugin.json

| Field | | Where it shows |
| --- | --- | --- |
| `format`, `api` | `"mapache-plugin/1"` and `"0.2"` | |
| `id` | lower-case letters, digits and hyphens, starting with a letter. By custom, the folder's name too | in the ids of its actions |
| `name` | text | everywhere the plugin is named |
| `description` | text | Settings → Plugins |
| `version`, `author`, `licence` | | Settings → Plugins, before adding it too |
| `homepage` | optional: its page, an `https://` address | the same |
| `file` | the code, in the folder: a `.js` file or a WebAssembly one | |
| `tools`, `checks`, `actions` | what it brings, one at least | |
| `network` | the sites its actions connect to, five at most: `host` (`"example.org"`) and `reason`, a text such as "to ask for…". It goes with `actions`: neither without the other | Settings → Plugins, before adding it |

**A text** has its languages: `{ "en": "…", "es": "…" }`. English is needed, and
shows where there is no other. A field that isn't here is an error.

### A tool

| Field | | Where it shows |
| --- | --- | --- |
| `id` | | `tool.<plugin>.<id>`, for scripts and shortcuts |
| `name`, `description` | texts | beside the map, the menus, the command bar |
| `icon` | optional: the name of a [Lucide](https://lucide.dev/icons) icon. Without it, or with a name there isn't, a puzzle piece | the same |
| `applies` | the selections it takes, below | it is offered only for those |
| `params` | optional: what the user can set, below | the Adjust panel |

`applies`:

| Field | |
| --- | --- |
| `types` | which of `"node"`, `"way"` and `"relation"` |
| `min`, `max` | how many objects. From 1, with no maximum, unless you say so |
| `query` | optional: a [search](#searches) that each object must match |
| `hint` | a text: what to select. The user reads it when the selection isn't that |

Each of `params` has a `name`, a `label` (a text) and a `kind`:

| `kind` | Its fields | In the panel | What the tool gets |
| --- | --- | --- | --- |
| `number` | `default`, `min`, `max`, `unit` (optional) | a number | a number |
| `count` | `min`, `max` | a whole number, or **Auto** | a whole number, or `null`: work it out |
| `bool` | `default` | a checkbox | `true` or `false` |
| `text` | `default` (optional) | a text field | a text |
| `choice` | `default`, and `options`, each with `value` and `label` | buttons, one for each | the `value` |

`params` always has a value for each. In Rust it comes as JSON: `read_params`
reads it into a type of yours.

### A check

| Field | | Where it shows |
| --- | --- | --- |
| `id` | | |
| `title` | a text, what its issues say: "No street nearby has this name" | the Issues tab, the properties panel, Settings → Validation |
| `objects` | a [search](#searches): which objects it is given | |
| `around` | optional: `query`, a search, and `metres`, from 1 to 1000: what else of the map it may look at | |

It is given only what the user created or changed, the ways with a node that
was, and the relations with any of these. `mapache-cli plugin test` and
`plugin issues` give it the whole file.

What a check asks for is copied while the user waits, so ask for no more than you
need: the log says when it takes too long. Checks with the same `around` share one
copy, so one may also find the objects that another checks.

### An action

| Field | | Where it shows |
| --- | --- | --- |
| `id` | | `plugin.<plugin>.<id>`, for scripts and shortcuts |
| `name`, `description` | texts | the Issues tab, the command bar |
| `icon` | optional, as a tool's | the same |
| `review` | optional: [`review`](#what-a-review-answers) looks at what it finds. `{}`, or with `around`, as a check's: what else of the map it may look at, near the objects and places of the findings | |

What a review asks for is copied while the user waits, and again when they stop
editing. If that takes over a quarter of a second, the user is told to zoom in.

### Searches

They are written [as in Mapache](../docs/guide/editing.md): `highway name`,
`shop -opening_hours`, `highway name | place=square name`. Here they have 2000
characters at most and no very large regular expression: they are made while the
user waits, and one that takes too long is a failure of the plugin.

## Objects and places

An **id** is a text: `"n123"` a node, `"w5"` a way, `"r7"` a relation. With a
negative number (`"n-1"`), it was never uploaded, and will have another id once
it is.

A **place** is `{ lat, lon }`, in degrees.

An **object**, from `host.get` or given to a check:

| Field | |
| --- | --- |
| `id` | |
| `tags` | a list of `{ key, value }` |
| `nodes` | a way's nodes, their ids in order. An area's first is also its last |
| `places` | where each of `nodes` is, or the one place of a node. One that wasn't downloaded has none (`undefined`). A relation has no places: ask for its members |
| `members` | a relation's: a list of `{ id, role }` |
| `edited` | whether it is new, or was changed since it was downloaded |
| `incomplete` | it is known only by its id. You don't get any today: what wasn't downloaded is left out |

In Rust, `object.tag("name")` gives a tag's value, and `object.line()` all the
places, or none if one is missing.

## What a tool answers

`{ edits, select, message }`. `select` lists the ids to select afterwards, new
ones too, and `[]` leaves the selection as it was. `message` is optional: what
the user is told once it is done, such as "3 had a number already". A tool may
only select, or only speak: with no edits there is no step to undo.

These are the edits:

| Edit | JavaScript | Rust |
| --- | --- | --- |
| Set a tag of any object | `edit.setTag(id, "key", "value")` | `Edit::SetTag((id, key, Some(value)))` |
| Remove one | `edit.setTag(id, "key", null)` | `Edit::SetTag((id, key, None))` |
| Add a point | `edit.addNode("new:1", place, tags)` | `Edit::AddNode((id, place, tags))` |
| Draw a line or an area | `edit.addWay("new:2", nodes, tags)` | `Edit::AddWay((id, nodes, tags))` |
| Make a relation | `edit.addRelation("new:3", members, tags)` | `Edit::AddRelation((id, members, tags))` |
| Move a point | `edit.moveNode(id, place)` | `Edit::MoveNode((id, place))` |
| Change which points a line has | `edit.setNodes(id, nodes)` | `Edit::SetNodes((id, nodes))` |
| Change which members a relation has | `edit.setMembers(id, members)` | `Edit::SetMembers((id, members))` |
| Delete an object | `edit.delete(id)` | `Edit::Delete(id)` |

`nodes` is a list of ids, and `members` one of `{ id, role }`. In JavaScript
`tags` is an object, `{ highway: "service" }`, or a list of `{ key, value }` as
an object of the map has it, or nothing; in Rust it is that list. What the short
forms of `edit` give is the edit as the interface has it, `{ tag: "set-tag", val:
[id, "key", "value"] }`, which you can write yourself.

- **A new object's id** is one of your choice that starts with `new:`. It works
  in the edits after the one that makes it, and in `select`.
- **An area** ends with the node it starts with.
- **`set-nodes` and `set-members` give the whole list** as it ends up, in order.
  To put a point into a line, give the line's nodes with it among them: a new
  point that is only on top of a line isn't part of it.
- **What is deleted leaves no loose ends**, as with the Delete tool. It goes from
  the lines and relations it was in, a line left with one point goes too, and so
  do its points without tags that nothing else has. It is the same for a point
  that `set-nodes` leaves out.
- **Edits say how things end up**, so two that differ about the same (two values
  for a tag, two places for a point, a line changed and deleted) are an error.
- With an error none of the edits is made. Other errors are a line with under 2
  points or over 2000, a relation with over 32,000 members, and changing the
  points of a line when some of them weren't downloaded.

## What a check answers

A list of **issues**, or `[]`:

| Field | |
| --- | --- |
| `severity` | `"warning"` or `"info"`, never an error: those stop an upload |
| `detail` | what is particular to this one: the value that is wrong. The title is the check's |
| `ids` | the objects it is about, one at least |
| `key` | optional: the tag it is about. The issue shows under its field too |
| `fix` | optional: `label` ("Change to Main Street") and `edits`, as a tool's. They change only the objects in `ids`, or make new ones |
| `at` | optional: a place, where on the objects it is, such as where two lines cross. A click on the issue goes there |

An issue that isn't right (no objects, a fix that can't be made) is left out,
and the log says why.

## What an action answers

A list of **findings**, or `[]`:

| Field | |
| --- | --- |
| `title` | |
| `detail` | a text, `""` if there is nothing to add |
| `severity` | `"warning"` or `"info"`: its icon |
| `ids` | the objects it is about, or `[]`. They don't need to be downloaded |
| `at` | optional: a place, where its mark goes on the map. Needed when `ids` is `[]` |
| `link` | optional: an `https://` page on one of the sites in `network` |
| `data` | optional: a text for `review`, never shown. JSON, if it is more than one thing |

## What a review answers

`review` gets the findings of `act` that are right, some at a time, and answers
a list. **A finding it says nothing of is left out**, and the user is told how
many were.

| Field | |
| --- | --- |
| `finding` | which one: its place in the list it was given, from 0 |
| `title`, `detail`, `severity`, `ids`, `at` | optional: instead of what `act` said |
| `fix` | optional: `label` ("Add the bench") and `edits`, as a tool's. They change only the objects in `ids`, or make new ones |

It gives no `link`: the finding keeps that of `act`. In Rust,
`Reviewed::stands(place)` is one that stands as it was.

It is called again, with the same findings, when the data changes. One that
isn't right (a fix that can't be made, the same finding twice) is left out, and
the log says why.

## host

For tools, checks and reviews. In `act`, `get`, `find`, `parents` and `values`
find nothing and `loaded` says no: it isn't given the data that is open.

**`host.get(ids)`** gives the objects with those ids, in that order. One that
isn't there, or wasn't downloaded, is left out: look for each by its `id`, not
by its place in the list. A check has the objects it checks, the members of
those that are relations, and what `around` asks for. A review has the same, of
the objects its findings name.

**`host.find(search, place, metres, most)`** gives the ids of the objects that
match the [search](#searches) within so many metres of a place: the nearest
first, and no more than `most`. How far an area is, is how far its outline is. A
check or a review only finds what `around` asks for.

```js
// The nearest street within 50 m, whole.
const [street] = host.get(host.find("highway name", place, 50, 1));
```

**`host.parents(id)`** gives the ids of the lines a point is in and of the
relations an object is a member of. A check or a review gets those of them it was
given.

**`host.values(search, keys, place, metres)`** gives the values those keys have,
each once and in order, on the objects `find` would give. `"name:*"` is every
key that starts so. It is far quicker than getting each object.

```js
// The names of the streets within 200 m.
host.values("highway name", ["name", "name:*"], place, 200);
```

**`host.loaded(place, metres)`** says whether all that is that near was
downloaded. If it wasn't, what you didn't find may still exist.

**`host.language()`** gives the language of the interface: `"en"`, `"es"`,
`"pt-BR"`. What is in `plugin.json` is translated by itself: this is for the
texts in your code.

**`host.log(level, text)`** adds a line to the plugin's log; `level` is
`"info"`, `"warning"` or `"error"`. In JavaScript, `console.log`, `console.warn`
and `console.error` do the same.

## geometry

Measures and places on the Earth as it is, in metres, for tools, checks and
actions. A `line` is a list of places, and a `ring` the one around an area, with
its first place repeated at the end or not. Directions are degrees clockwise from
north: 90 is east.

| | |
| --- | --- |
| `geometry.distance(a, b)` | metres between two places |
| `geometry.length(line)` | metres |
| `geometry.area(ring)` | square metres |
| `geometry.inside(ring, place)` | whether the place is inside |
| `geometry.bearing(a, b)` | the direction from one place to another, 0 to 360 |
| `geometry.towards(place, bearing, metres)` | the place so far away in that direction |
| `geometry.along(line, metres)` | the place so far along a line, or its nearer end when that is off it |
| `geometry.nearest(line, place)` | the place of the line nearest another: `{ at, metres, along, piece }`, how far it is, how far along the line, and which piece it is on |
| `geometry.crossings(a, b)` | where two lines cross or touch, along the first: a list of `{ at, pieceA, pieceB }`. Not where they run together |
| `geometry.offset(line, metres)` | the line moved sideways, to its right, or its left when negative. A ring whose last place is its first stays one |

A **piece** is what goes from a place of the line to the next: 0 is the first. In
Rust it is `piece_a` and `piece_b`.

A place that isn't on Earth gives `NaN`, nothing (`undefined`) or an empty list.
Places are taken as the map keeps them, to about a centimetre.

```js
// Put a point into a line, where it is nearest to a place.
const foot = geometry.nearest(way.places, place);
const nodes = [...way.nodes];
nodes.splice(foot.piece + 1, 0, "new:1");
const edits = [edit.addNode("new:1", foot.at), edit.setNodes(way.id, nodes)];
```

## net

Only for `act`: a review has no network.

**`net.fetch(url)`** waits for a page and gives its text. Only `https://` works,
and only for the sites in `network`, each by its whole name: `example.org` isn't
`api.example.org`. It follows three redirects at most, to those sites too. An
answer that isn't a success (404, 500) is an error. It can't send data other
than in the address, nor headers of its own.

A page is kept in memory for as long as its site lets it be (`Cache-Control:
max-age`), an hour at most: asked for again meanwhile, it comes at once,
without asking the site. It still counts as one of the requests.

Read the terms of the service you use, and ask for no more than you show.

## Limits

One that goes past a limit is stopped, or what is over is left out: the user is
told, or the log says so. A tool, a check or an action that fails three times in
a row, itself or its review, is turned off until the user turns it on again; the
others go on.

| | |
| --- | --- |
| Memory | 64 MB |
| Time to start | 1 second |
| A tool | 1 second, with what `host` and `geometry` do for it. 50,000 edits, 50,000 objects selected, and in all 500,000 tags, and 500,000 nodes and members |
| A tool's preview | a quarter of a second |
| A check | 5 seconds each time it is called, with 256 objects or 8 MB at most. In all, 10,000 issues, which name or change 200,000 objects, counting each tag, node and member of their fixes |
| An issue | 1000 objects, and 1000 edits in its fix. `detail` 1000 characters, `label` 100 |
| An action | 5 seconds, besides what it waits for its sites. 1000 findings, or 10,000 if it has a review, which may leave 1000 |
| A review | 5 seconds each time it is called, with 256 findings at most. In all, its fixes name or change 200,000 objects, counted as a check's |
| A finding | 1000 objects, and 1000 edits in its fix. `title` and `detail` 300 characters each, `data` 10,000, `label` 100 |
| `net.fetch` | 60 seconds of waiting in all, 20 requests, 4 MB each |
| `host.find`, `host.values` | 1000 metres, or what `around` says in a check or a review. 10,000 objects found, and 100 keys |
| `geometry.crossings` | the first 10,000 |
| The log | the last 200 lines, of 2000 characters |
| A tag | 255 characters for the key and for the value, on one line |
| `plugin.json` | 256 KB. 50 tools, 50 checks and 50 actions. 20 parameters for each tool, with 200 options. 60 languages. 1000 characters for a text, on one line |
| The code | 8 MB |

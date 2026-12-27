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
- [net](#net)
- [Limits](#limits)

## plugin.json

| Field | | Where it shows |
| --- | --- | --- |
| `format`, `api` | `"mapache-plugin/1"` and `"0.1"` | |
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
| `icon` | optional: the name of a [Lucide](https://lucide.dev/icons) icon. Without it, a puzzle piece | the same |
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

It is given only what the user created or changed. `mapache-cli plugin test` and
`plugin issues` give it the whole file.

### An action

| Field | | Where it shows |
| --- | --- | --- |
| `id` | | `plugin.<plugin>.<id>`, for scripts and shortcuts |
| `name`, `description` | texts | the Issues tab, the command bar |
| `icon` | optional, as a tool's | the same |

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

`{ edits, select }`. `select` lists the ids to select afterwards, new ones too,
and `[]` leaves the selection as it was. There are two edits:

| Edit | JavaScript | Rust |
| --- | --- | --- |
| Set a tag of any object | `{ tag: "set-tag", val: [id, "key", "value"] }` | `Edit::SetTag((id, key, Some(value)))` |
| Remove one | `{ tag: "set-tag", val: [id, "key", null] }` | `Edit::SetTag((id, key, None))` |
| Add a point | `{ tag: "add-node", val: ["new:1", { lat, lon }, [{ key, value }]] }` | `Edit::AddNode((id, place, tags))` |

A new point's id is one of your choice that starts with `new:`. It works in the
edits after it, and in `select`. The point is on its own: it isn't part of a
line, even if it is on one. Two different values for the same tag of an object
are an error, and with an error none of the edits is made.

## What a check answers

A list of **issues**, or `[]`:

| Field | |
| --- | --- |
| `severity` | `"warning"` or `"info"`, never an error: those stop an upload |
| `detail` | what is particular to this one: the value that is wrong. The title is the check's |
| `ids` | the objects it is about, one at least |
| `key` | optional: the tag it is about. The issue shows under its field too |
| `fix` | optional: `label` ("Change to Main Street") and `edits`, as a tool's. They change only the objects in `ids`, or add points |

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
| `at` | optional: a place. Needed when `ids` is `[]` |
| `link` | optional: an `https://` page on one of the sites in `network` |

## host

For tools and checks. In an action, `get` and `values` find nothing and `loaded`
says no: it isn't given the data that is open.

**`host.get(ids)`** gives the objects with those ids, in that order. One that
isn't there, or wasn't downloaded, is left out: look for each by its `id`, not
by its place in the list. A check has the objects it checks, the members of
those that are relations, and what `around` asks for.

**`host.values(search, keys, place, metres)`** gives the values those keys have,
each once and in order, on the objects that match the search within so many
metres. `"name:*"` is every key that starts so.

```js
// The names of the streets within 200 m.
host.values("highway name", ["name", "name:*"], place, 200);
```

**`host.loaded(place, metres)`** says whether all that is that near was
downloaded. If it wasn't, what you didn't find may still exist.

**`host.distance(a, b)`** gives the metres between two places.

**`host.along(line, metres)`** gives the place so many metres along a list of
places, or its nearer end when that is off it.

**`host.language()`** gives the language of the interface: `"en"`, `"es"`,
`"pt-BR"`. What is in `plugin.json` is translated by itself: this is for the
texts in your code.

**`host.log(level, text)`** adds a line to the plugin's log; `level` is
`"info"`, `"warning"` or `"error"`. In JavaScript, `console.log`, `console.warn`
and `console.error` do the same.

## net

Only for actions.

**`net.fetch(url)`** waits for a page and gives its text. Only `https://` works,
and only for the sites in `network`, each by its whole name: `example.org` isn't
`api.example.org`. It follows three redirects at most, to those sites too. An
answer that isn't a success (404, 500) is an error. It can't send data other
than in the address, nor headers of its own.

Read the terms of the service you use, and ask for no more than you show.

## Limits

One that goes past a limit is stopped, or what is over is left out: the user is
told, or the log says so. After three failures in a row the plugin is turned off
until the user turns it on again.

| | |
| --- | --- |
| Memory | 64 MB |
| Time to start | 1 second |
| A tool | 1 second, with what `host` does for it. 50,000 edits, 500,000 tags and 50,000 objects selected |
| A tool's preview | a quarter of a second |
| A check | 5 seconds each time it is called, with 256 objects or 8 MB at most. In all, 10,000 issues, which name or change 200,000 objects |
| An issue | 1000 objects, and 1000 edits in its fix. `detail` 1000 characters, `label` 100 |
| An action | 5 seconds, besides what it waits for its sites. 1000 findings |
| A finding | 1000 objects. `title` and `detail` 300 characters each |
| `net.fetch` | 60 seconds of waiting in all, 20 requests, 4 MB each |
| `host.values` | 1000 metres, or what `around` says in a check, and 100 keys |
| The log | the last 200 lines, of 2000 characters |
| A tag | 255 characters for the key and for the value, on one line |
| `plugin.json` | 256 KB. 50 tools, 50 checks and 50 actions. 20 parameters for each tool, with 200 options. 60 languages. 1000 characters for a text, on one line |
| The code | 8 MB |

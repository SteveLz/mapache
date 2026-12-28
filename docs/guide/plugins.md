# Plugins

English · [Español](es/plugins.md)

> [!IMPORTANT]
> **Plugins are experimental.** One made now may stop working in a later
> version of Mapache.

A plugin is something that somebody else made for Mapache: tools, which work
on what you select; checks, which add warnings and notes to the **Issues**
tab; or actions, which ask a website about the area you are looking at.
Mapache comes with none.

A plugin works on the data you have open and proposes edits, which you can
undo. It can't open your files or upload. It connects only to the websites
it names before you add it, and those never get the data you have open.

![Settings → Plugins, with two plugins added](images/plugins.jpg)

## Adding one

1. Download the plugin's folder: the one with a `plugin.json` file in it.
2. In **Settings → Plugins**, click **Add from a folder…** and choose it.
3. Read what it is, who made it and what it connects to, and click **Add and turn on**.

Nobody has reviewed it: add plugins only from people you trust, and check
what they do before uploading. You are responsible for what you upload.

Mapache keeps its own copy, so a change in the folder does nothing until you
add it again. Only you can add a plugin or turn it on: AI agents can't.

## Using it

![A plugin's tool: its panel, the trees it added and its step in the History tab](images/plugin-tool.jpg)

- **Its tools** are with the others, once you select what they take, and in
  the command bar (`Ctrl+K` / `⌘K`). If one also changes objects you didn't
  select, Mapache tells you how many.
- **Its actions** have a button in the **Issues** tab, and are in the
  command bar too. What one finds is listed there: click a row to go to it.
  The website gets the area on your screen, your language and your network
  address.
- **Its issues** have a plug icon in the **Issues** tab. They never stop an
  upload, and can be ignored as any other.

If a plugin fails several times in a row, Mapache turns it off. In
**Settings → Plugins** you can see its log, turn it on again or remove it.
What it edited stays.

## Making your own

One JavaScript file is enough, with nothing to install: [Writing a Mapache
plugin](../../plugins/README.md) says what a plugin can do, where it shows in
Mapache and how to write one, and explains three examples to start from. They
are only examples, not official Mapache plugins. Every field and limit is in the
[reference](../../plugins/REFERENCE.md).

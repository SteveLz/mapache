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

1. In **Settings → Plugins**, click **Add from an address…**.
2. Paste the address its author gives: its page on GitHub, or that of its
   `plugin.json` file on any site. Click **Download**.
3. Read what it is, who made it, where it was downloaded from and what it
   connects to, and click **Add and turn on**. Nothing of it runs before that.

If you have its folder, the one with a `plugin.json` file in it, click **Add from
a folder…** instead.

Nobody has reviewed it: add plugins only from people you trust, and check
what they do before uploading. You are responsible for what you upload.

Mapache keeps its own copy, so a change in the folder or at the address does
nothing until you add it again. For one from an address, click **Look for a new version** in
**Settings → Plugins**: Mapache doesn't look by itself. If there is one, it asks
you as when you added it, and marks as **New** what the version you have doesn't
do, such as connecting to another site. The one you have goes on working until
you click **Update**.

Only you can add a plugin or turn it on: AI agents can't.

## Using it

![A plugin's tool: its panel, the trees it added and its step in the History tab](images/plugin-tool.jpg)

- **Its tools** are with the others, once you select what they take, and in
  the command bar (`Ctrl+K` / `⌘K`). If one also changes objects you didn't
  select, Mapache tells you how many.
- **Its actions** have a button in the **Issues** tab, and are in the
  command bar too. What one finds is listed there and, while the list is open, marked on the map: click a row
  to go to it, or a mark to select what it is about. A mark with a number is for
  several, and each click goes to the next. `⇧`+click takes what is under it.
  If a row has a **Fix** button, point at it to see what it would change, in
  words and on the map. A click makes that change, which you can undo: look first
  at whether it is right. The plugin may leave out what no longer applies
  to your data, and the list says how many. The website gets the area on your
  screen, your language and your network address.
- **Its issues** have a plug icon in the **Issues** tab. They never stop an
  upload, and can be ignored as any other. When a check fails or is off for
  failing, the tab and **Review & Upload** say what wasn't checked.

If a tool, a check or an action of a plugin fails several times in a row,
Mapache turns that one off, and the rest goes on. In **Settings → Plugins** you
can see which, read the plugin's log, turn it on again or remove it.
What it edited stays.

## Making your own

One JavaScript file is enough, with nothing to install: [Writing a Mapache
plugin](../../plugins/README.md) says what a plugin can do, where it shows in
Mapache and how to write one, and explains five examples to start from. They
are only examples, not official Mapache plugins. Every field and limit is in the
[reference](../../plugins/REFERENCE.md).

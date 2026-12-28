# Example: parking spaces along a line

> [!IMPORTANT]
> **This is only an example, not an official Mapache plugin.** It is here to
> show how a plugin is written. It doesn't come with Mapache, and isn't
> maintained as a feature of it: it may change or go at any time. Check what it
> does before uploading anything made with it.

A **tool**, in JavaScript. It draws `amenity=parking_space` areas along one side
of the selected line, side by side or end to end, but not over buildings and
spaces that are there already.

## Trying it

1. In **Settings → Plugins → Add from a folder…**, choose this folder.
2. Select a parking aisle, or any line, and look for **Parking spaces along a
   line** in the command bar (`Ctrl+K` / `⌘K`).
3. Change the side, how they are placed, how many and their size in the panel.

The line stays as it was, and one undo takes the spaces away.

Compare them with the imagery: only map spaces that are there. The spaces aren't
joined to the line, even with 0 m between them.

## What it shows

Step by step, it is explained in [the guide for authors](../../README.md#parking-spaces-a-tool-in-javascript).

- New areas, which share their corners.
- `host.find`, to look at what is there before drawing.
- Geometry from Mapache: `offset`, `towards`, `crossings`, `inside`.
- A `message` to the user once it is done, in two languages.
- Tests of a tool that draws, in `tests/`.

Copy what you want from it: it is in the public domain ([CC0](../../LICENSE)).
How to write a plugin is in [the guide for authors](../../README.md).

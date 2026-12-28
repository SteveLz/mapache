# Example: polygons and stars

> [!IMPORTANT]
> **This is only an example, not an official Mapache plugin.** It is here to
> show how a plugin is written. It doesn't come with Mapache, and isn't
> maintained as a feature of it: it may change or go at any time. Check what it
> does before uploading anything made with it.

A **tool**, in JavaScript. It draws a regular polygon or a star around the
selected point: a bandstand, a kiosk, a fountain, a flower bed, a star fort.

## Trying it

1. In **Settings → Plugins → Add from a folder…**, choose this folder.
2. Select a point, and look for **Polygon or star** in the command bar
   (`Ctrl+K` / `⌘K`).
3. Change the shape, its corners, its size and how much it is turned in the
   panel, and look at the map. On **Auto**, a polygon has 8 corners and a star 5.
   The inner corners are only for stars: at 38% it is the usual one.
4. Say what it is: the shape has no tags, and it is selected.

The point goes away, unless it has tags or is part of something else. One undo
brings it back and takes the shape away.

Few things are that regular: compare the shape with the imagery, and move its
points where it differs. To design an area with numbers, Mapache has a window of
its own: the **Precision shapes** module.

## What it shows

Step by step, it is explained in [the guide for authors](../../README.md#polygons-and-stars-a-tool-in-javascript).

- Geometry worked out from a few numbers, with `geometry.towards`.
- A new area.
- Deleting a point only if nothing needs it: `host.parents`.
- Tests of what is drawn and of what stays, in `tests/`.

Copy what you want from it: it is in the public domain ([CC0](../../LICENSE)).
How to write a plugin is in [the guide for authors](../../README.md).

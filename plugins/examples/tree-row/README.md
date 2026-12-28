# Example: trees along a line

> [!IMPORTANT]
> **This is only an example, not an official Mapache plugin.** It is here to
> show how a plugin is written. It doesn't come with Mapache, and isn't
> maintained as a feature of it: it may change or go at any time. Check what it
> does before uploading anything made with it.

A **tool**, in Rust. It adds evenly spaced `natural=tree` points along the
selected line, by number or by distance.

## Trying it

1. Build it, in this folder:

   ```sh
   rustup target add wasm32-unknown-unknown
   cargo build --release --target wasm32-unknown-unknown
   ```

2. In **Settings → Plugins → Add from a folder…**, choose this folder.
3. Select a line and look for **Trees along a line** in the command bar
   (`Ctrl+K` / `⌘K`).

The line stays as it was, and one undo takes the trees away.

Count the trees on the imagery first and give that number: only map trees that
are there.

## What it shows

Step by step, it is explained in [the guide for authors](../../README.md#tree-row-a-tool-in-rust).

- A tool with parameters, previewed as they change.
- Geometry from Mapache (`geometry::length`, `geometry::along`).
- New objects, and a message when it can't be done.
- The Rust SDK, and tests of a tool, in `tests/`.

Copy what you want from it: it is in the public domain ([CC0](../../LICENSE)).
How to write a plugin is in [the guide for authors](../../README.md).

# Example: Osmose issues

> [!IMPORTANT]
> **This is only an example, not an official Mapache plugin.** It is here to
> show how a plugin is written. It doesn't come with Mapache, and isn't
> maintained as a feature of it: it may change or go at any time. Check what it
> does before uploading anything made with it.

An **action**, in JavaScript. It asks [Osmose](https://osmose.openstreetmap.fr)
which problems it found in the area in view, and lists them. It isn't made by
Osmose's team either, nor endorsed by them.

## Trying it

1. In **Settings → Plugins → Add from a folder…**, choose this folder.
2. Zoom in to a few streets and click **Osmose issues in view** in the
   **Issues** tab. It takes a few seconds.
3. Click a row to go to it, or its icon for its page on Osmose, which says
   everything about it.

It asks only when you click. Osmose gets the area on your screen, your language
and your network address, and none of the data you have open.

Its issues are of its last analysis. The list says which are near something you
changed, as you may have mended them. Others may have been mended by somebody
else, and not all are mistakes. Look at each before changing anything.

## What it shows

Step by step, it is explained in [the guide for authors](../../README.md#osmose-an-action-in-javascript).

- `network` in `plugin.json`: the sites it connects to, and why.
- `net.fetch`, and a list of findings with places and links.
- Asking a site for what it can answer quickly: small squares of the map that it
  keeps ready, and more of them only where there is more.
- `review`, which looks at what was found beside the open data, without network.
- Tests that answer from a file, in `tests/`, without reaching the network.

Copy what you want from it: it is in the public domain ([CC0](../../LICENSE)).
How to write a plugin is in [the guide for authors](../../README.md).

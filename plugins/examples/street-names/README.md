# Example: street names in addresses

> [!IMPORTANT]
> **This is only an example, not an official Mapache plugin.** It is here to
> show how a plugin is written. It doesn't come with Mapache, and isn't
> maintained as a feature of it: it may change or go at any time. Check what it
> does before uploading anything made with it.

A **check**, in JavaScript. It looks for addresses whose `addr:street` is not
the name of any street or square within 300 m, and offers the closest name when
it looks misspelt.

## Trying it

1. In **Settings → Plugins → Add from a folder…**, choose this folder.
2. Misspell the `addr:street` of an address near a street with that name.
3. The **Issues** tab says so, with a button to change it to the right name.

It looks only at what you created or changed, and says nothing where the
surroundings weren't all downloaded.

A street can be right and not be on the map yet: look before changing a name.

## What it shows

Step by step, it is explained in [the guide for authors](../../README.md#street-names-a-check-in-javascript).

- `objects` and `around` in `plugin.json`: what a check is given.
- Issues with a fix, and `host.loaded` before saying something isn't there.
- Texts in two languages.
- Tests of a check, in `tests/`.

Copy what you want from it: it is in the public domain ([CC0](../../LICENSE)).
How to write a plugin is in [the guide for authors](../../README.md).

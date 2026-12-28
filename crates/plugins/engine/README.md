# The engine of plugin.js

`engine.wasm` is what runs a plugin written in JavaScript: QuickJS, made a
WebAssembly component that takes the plugin's source and answers as a plugin
does. Mapache comes with it, so whoever writes a plugin needs nothing else.
It runs within the same limits as any plugin, and reaches only `host`.

It is a built file kept in the repository, as building Mapache shouldn't need
Node. It is made by `scripts/make-engine.sh`, with
componentize-qjs 0.7.0, from:

- `engine.js`: reads the source, calls it, and tells what the plugin says
  from a mistake of its author's, with its line;
- `engine.wit`: what it answers to, and `plugins/api/plugin.wit`.

`made-from.txt` has the hash of each: a test fails when one changed and the
engine wasn't made again. (Made twice from the same, the file isn't the same
byte by byte.)

`LICENSES.txt` has the licenses of what is in it.

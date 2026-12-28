# Plugins made for each version of the interface

A plugin made for a version goes on running in every later Mapache.
Here is one of each version, in Rust and in JavaScript, that uses all the version
has: `tests/made_for.rs` runs them and expects of both what they gave then.

**They aren't changed nor built again**, whatever changes in Mapache: they stand
for the plugins people have, whose authors may be gone. `rust/plugin.wasm` is kept
built; `rust/src` is what it was made from, with the SDK of its version. When one
of them fails, what broke it is wrong, not the plugin.

A new version of the interface brings a folder of its own.

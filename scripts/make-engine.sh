#!/bin/sh
# The engine that runs a plugin.js, made again: crates/plugins/engine/
# (README.md there). Needed when engine.js, engine.wit or
# plugins/api/plugin.wit change; a test says so.
#
#   scripts/make-engine.sh
#
# Needs Node and npm. Downloads componentize-qjs (some 40 MB) into a
# temporary folder, or uses the one in COMPONENTIZE_QJS, a folder where
# `npm install componentize-qjs@VERSION` was run.
set -eu
cd "$(dirname "$0")/.."

version=0.7.0
engine=crates/plugins/engine
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

tool=${COMPONENTIZE_QJS:-$work/tool}
if [ -z "${COMPONENTIZE_QJS:-}" ]; then
    mkdir "$tool"
    npm install --prefix "$tool" --no-audit --no-fund --ignore-scripts "componentize-qjs@$version"
fi
have=$(node -p 'require(process.argv[1]).version' "$tool/node_modules/componentize-qjs/package.json")
[ "$have" = "$version" ] || { echo "componentize-qjs $have, not $version" >&2; exit 1; }

mkdir "$work/wit"
cp plugins/api/plugin.wit "$engine/engine.wit" "$work/wit/"
# No WASI: what it would reach the system with only stops it.
node "$tool/node_modules/componentize-qjs/cli.mjs" --wit "$work/wit" --js "$engine/engine.js" --world engine --sync --opt-size --stub-wasi -o "$engine/engine.wasm"

# What it was made from, for the test.
for f in plugins/api/plugin.wit "$engine/engine.wit" "$engine/engine.js" "$engine/engine.wasm"; do
    printf '%s  %s\n' "$(node -p 'require("crypto").createHash("sha256").update(require("fs").readFileSync(process.argv[1])).digest("hex")' "$f")" "$f"
done > "$engine/made-from.txt"
cat "$engine/made-from.txt"

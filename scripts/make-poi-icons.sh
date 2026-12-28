#!/bin/sh
# Build the icons of points on the map and of fields' options: every icon iD's
# presets and fields name (Maki, Temaki, Font Awesome, Roentgen, Pinhead, and
# iD's own of crossing markings, roads, waterways, relations…), rasterized white
# on transparent into one atlas (the app tints them), with an index of names in
# atlas order.
#
#   scripts/make-poi-icons.sh
#
# Needs curl, python3, rsvg-convert and ImageMagick (magick).
set -e
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/crates/app/assets/poi"
SCHEMA="$ROOT/crates/presets/data/id-tagging-schema"
ID="https://raw.githubusercontent.com/openstreetmap/iD/v2.43.1/svg/iD-sprite"
# Drawn in several colours, a solid shape in one: the app shows the general icon.
NOT_IN_ONE_COLOUR="iD-boundary iD-multipolygon iD-route-detour"
CELL=32
COLS=32
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"
for url in \
  https://registry.npmjs.org/@mapbox/maki/-/maki-8.2.0.tgz \
  https://registry.npmjs.org/@rapideditor/temaki/-/temaki-5.13.0.tgz \
  https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz \
  https://registry.npmjs.org/@enzet/roentgen/-/roentgen-0.16.0.tgz \
  https://registry.npmjs.org/@waysidemapping/pinhead/-/pinhead-16.26.0.tgz; do
  name="$(basename "$url" .tgz)"
  mkdir -p "$name"
  curl -sfL "$url" | tar xz -C "$name"
done
# iD's own, one by one: they aren't in a package.
mkdir iD
grep -o '"iD-crossing_markings-[a-z_]*"' "$SCHEMA/fields.min.json" | sort -u | tr -d '"' | sed 's/^iD-//' | while read -r name; do
  curl -sfL "$ID/fields/crossing_markings/$name.svg" -o "iD/$name.svg"
done
# Those of presets have wide margins: cut to the drawing, in a square.
grep -o '"icon":"iD-[a-z-]*"' "$SCHEMA/presets.min.json" | sort -u | cut -d '"' -f 4 | while read -r icon; do
  case " $NOT_IN_ONE_COLOUR " in *" $icon "*) continue ;; esac
  name="${icon#iD-}"
  curl -sfL "$ID/presets/$name.svg" -o "$name.svg"
  rsvg-convert -a -w 512 -h 512 "$name.svg" -o "$name.png"
  magick "$name.png" -trim +repage -background none -gravity center -extent "%[fx:max(w,h)]x%[fx:max(w,h)]" -resize ${CELL}x${CELL} "iD/$name.png"
done
# Name → SVG file, for the icons the presets and the fields use.
python3 - "$SCHEMA/presets.min.json" "$SCHEMA/fields.min.json" > list.txt <<'PY'
import json, os, sys
dirs = {
    "maki": ["maki-8.2.0/package/icons/"],
    "temaki": ["temaki-5.13.0/package/icons/"],
    "fas": ["fontawesome-free-7.3.1/package/svgs/solid/"],
    "far": ["fontawesome-free-7.3.1/package/svgs/regular/"],
    "roentgen": ["roentgen-0.16.0/package/icons/"],
    "pinhead": ["pinhead-16.26.0/package/dist/icons/"],
    "iD": ["iD/"],
}
presets, fields = (json.load(open(f)).values() for f in sys.argv[1:])
names = {p["icon"] for p in presets if isinstance(p, dict) and isinstance(p.get("icon"), str)}
names |= {icon for f in fields for icon in f.get("icons", {}).values()}
names = sorted(names)
for n in names:
    prefix, _, rest = n.partition("-")
    for file in (d + rest + ext for d in dirs.get(prefix, []) for ext in (".svg", ".png")):
        if os.path.exists(file):
            print(n, file)
            break
PY
mkdir png
i=0
while read -r name file; do
  png="png/$(printf %04d $i).png"
  case "$file" in
    *.png) cp "$file" "$png" ;;
    *) rsvg-convert -a -w $CELL -h $CELL "$file" -o "$png" ;;
  esac
  echo "$name" >> names.txt
  i=$((i + 1))
done < list.txt
magick montage png/*.png -background none -gravity center -geometry ${CELL}x${CELL}+0+0 -tile ${COLS}x "$TMP/atlas.png"
# White, keeping the shape in the alpha channel: the app tints them.
magick "$TMP/atlas.png" -channel RGB -evaluate set 100% +channel "$OUT/poi-icons.png"
{
  echo "# Map point icons: name per cell, row by row, $COLS columns of ${CELL}px (scripts/make-poi-icons.sh)"
  cat names.txt
} > "$OUT/poi-icons.txt"
cat > "$OUT/LICENSES.md" <<'TXT'
# Icons of points and of fields' options

Rasterized from:

- Maki 8.2.0 (Mapbox) — CC0 1.0
- Temaki 5.13.0 (Rapid Editor) — CC0 1.0
- Pinhead 16.26.0 (Wayside Mapping) — CC0 1.0
- Font Awesome Free 7.3.1 (Fonticons) — icons CC BY 4.0, https://fontawesome.com/license/free
- Röntgen 0.16.0 (Sergey Vartanov) — CC BY 4.0, https://github.com/enzet/Roentgen
- iD 2.43.1 (its own drawings: crossing markings, roads, waterways, relations) — ISC, https://github.com/openstreetmap/iD

As named by iD's tagging schema, in its presets and fields.

iD's licence:

TXT
curl -sfL "https://raw.githubusercontent.com/openstreetmap/iD/v2.43.1/LICENSE.md" >> "$OUT/LICENSES.md"
echo "$(wc -l < names.txt) icons"

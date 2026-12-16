# Inception type tester

**[Live demo](https://ruzvaliakhmetov.github.io/inception-demo/)**

A single-page tester for the Inception font from
[harfbuzz-wasm-examples](https://github.com/harfbuzz/harfbuzz-wasm-examples).
The text is an SVG rendering; you type straight into it through an invisible
field that covers the rendering exactly.

## Run it locally

The page is three static files in `docs/`, with nothing to install. Serve the
folder over HTTP, since `fetch` does not work from `file://`:

```sh
python3 -m http.server -d docs
```

## How the layers stay together

1. The page reads the `Font` table of `Inception-VF.ttf`, which is the inner
   font (Recursive). It adds the missing `OS/2` and `name` tables, swaps in the
   outer font's axis records, drops `avar`, and loads the result as a web font.
2. The field is a `contenteditable` element set in that font, in transparent
   color. The shaper takes its advances from the same table, so widths and
   kerning match.
3. The browser does the line breaking. The page reads the position of each word
   from the field and places the shaped word there as SVG paths, one path per
   dot color.

Shaped words are cached until an axis changes, so typing reshapes only the word
that changed.

## What is in the folders

| Path | What it is |
| --- | --- |
| `docs/` | The finished page, served by GitHub Pages |
| `shaper/` | HarfRust wrapper with plain C exports, compiled to `shaper.wasm` |
| `inception/` | The font's own shaper with the descender fix, and the script that puts it into the font |
| `font/Inception-original.ttf` | The font as published in the examples repository |
| `inception-descenders.patch` | The same fix as a patch for the examples repository |
| `build.sh` | Rebuilds both binaries |

## The fix

The original rasterizer started its pixel grid at (0, 0), so everything below
the baseline or left of the origin was cut off: the tails of g, p, y, the
comma. The grid now starts at the corner of the glyph box, snapped to a whole
pixel. To apply it upstream:

```sh
cd harfbuzz-wasm-examples
git apply /path/to/inception-descenders.patch
cd inception && make
```

The patch is against commit `74d4ab3`.

## Credits

Font and shaper: harfbuzz-wasm-examples by Simon Cozens. Inner font: Recursive,
Copyright 2019 The Recursive Project Authors. Shaping: HarfRust (MIT). The
examples repository had no license file at commit `74d4ab3`, so ask its author
before you reuse the font beyond a demo.

Made with AI assistance.

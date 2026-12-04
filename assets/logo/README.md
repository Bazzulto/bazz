# The Bazz logo

A peach. Round body, a soft cleft, a short stem and one leaf, drawn by hand
for Bazz as flat shapes so it stays readable at 16 px. It is original
artwork, released under the repository licence (MIT, see `/LICENSE`).

## Files

- `bazz.svg`: full colour, the master. No text, no external references.
- `bazz-mono.svg`: one colour (`currentColor`), with the cleft and the gap
  below the leaf cut out so the silhouette still reads.
- `bazz-16.png`, `bazz-32.png`, `bazz-128.png`, `bazz-256.png`,
  `bazz-512.png`: renders of `bazz.svg` on a transparent background.

The website copies `bazz.svg` at build time (`website/scripts/sync.mjs`) and
the VS Code extension icon is `bazz-128.png`, so edit only the files here.

## Regenerate the PNGs

```sh
brew install librsvg   # once
cd assets/logo
for s in 16 32 128 256 512; do rsvg-convert -w $s -h $s bazz.svg -o bazz-$s.png; done
cp bazz-128.png ../../editors/vscode/images/icon.png
```

## Palette

| Part | Hex |
| --- | --- |
| Body | `#ffb38a` |
| Cleft side | `#ff8f6b` |
| Highlight | `#ffffff` at 70% |
| Stem and leaf | `#7c5cff` (the site's accent) |

The violet matches the accent of the site (`website/src/styles/custom.css`).
The peach tones are the one warm note, so the fruit reads as a peach on both
light and dark pages.

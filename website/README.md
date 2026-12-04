# The Bazz website

This folder builds the Bazz website, <https://bazzulto.github.io/bazz/>,
with [Astro](https://astro.build) and its docs theme,
[Starlight](https://starlight.astro.build).

Most of the site is not written here. The language reference (`spec/`) and
the compiler docs (`docs/`) stay where they are, and the API reference comes
from the `///` doc comments of the library. A script copies them into the
site on every build, so there is one source for every page.

## Run it locally

You need Node 24 and npm 11, and the Rust toolchain for `bazz doc`.

```bash
cd website
npm ci
npm run dev       # copy the docs, then serve the site at http://localhost:4321/bazz/
npm run build     # copy the docs, then build the site into dist/
npm run preview   # serve dist/ as GitHub Pages would
```

Without `cargo` the site still builds, with a placeholder API page.

## How a build works

`npm run build` runs two steps:

1. `scripts/sync.mjs` fills `src/content/docs/`:
   - `spec/*.md` becomes `spec/`, `docs/*.md` becomes `compiler/` and
     `docs/design/*.md` becomes `design/`. Each file's first `# ` heading
     becomes its `title` in the frontmatter, `README.md` becomes the
     section's `index.md`, and the chapter number sets the sidebar order.
   - Links between those files become site routes (`03-types.md#char` is
     `/bazz/spec/03-types/#char`); links to other files in the repo, such
     as `STYLE.md` or a golden test, point to the file on GitHub.
   - The API reference is `bazz doc --library --out src/content/docs/api`,
     one page per type. When `bazz help` lists no `doc` command, the script
     writes a placeholder page instead.

   These copies are git-ignored. Edit the originals, never the copies.
2. `astro build` builds the static site into `dist/`, and
   [starlight-links-validator](https://github.com/HiDeoo/starlight-links-validator)
   fails the build on any broken internal link or `#anchor`.

## What lives here

| Path | What it is |
|------|------------|
| `astro.config.mjs` | site URL, base path `/bazz/`, sidebar, plugins |
| `scripts/sync.mjs` | the copy step described above |
| `src/content/docs/index.mdx` | the home page; its samples are imported from `tests/golden/` |
| `src/content/docs/getting-started.md` | the one guide written for the site |
| `../editors/vscode/syntaxes/bazz.tmLanguage.json` | the TextMate grammar that highlights ` ```bazz ` blocks (it lives in the VS Code extension), from spec chapter 2 |
| `src/styles/custom.css` | the accent colour and the wordmark |

Mermaid diagrams (` ```mermaid ` blocks) are drawn in the browser by
[astro-mermaid](https://github.com/joesaby/astro-mermaid), in the light or
dark theme of the page.

## Deploy

`.github/workflows/website.yml` builds the site and publishes it to GitHub
Pages on every push to `main` that touches the site, the spec, the docs, the
compiler or the library, and on demand from the Actions tab. Pages must be
set to the source "GitHub Actions" in the repo settings.

//! Fills the site's content collection from the repo, before every build.
//!
//! The spec (`spec/`) and the compiler docs (`docs/`) stay the source of
//! truth: this script copies them into `src/content/docs/`, where Starlight
//! reads pages, so nothing is written twice. On the way it does the two
//! things a Markdown file on GitHub does not need but a site page does:
//!
//! 1. Frontmatter. Starlight wants a `title`; it is the file's first `# `
//!    heading, which is then dropped so the page does not show it twice.
//! 2. Links. `03-types.md#char` works on GitHub, but on the site the page
//!    lives at `/bazz/spec/03-types/`. Links between synced pages become
//!    site routes; links to anything else in the repo (STYLE.md, a golden
//!    test) become links to the file on GitHub.
//!
//! Then it builds the API reference with `bazz doc`, or writes a
//! placeholder page when this `bazz` has no `doc` command yet.
//!
//! The copies are git-ignored (see `website/.gitignore`): edit the
//! originals, never the copies.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { namespacesOf } from "./namespaces.mjs";

const website = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repo = path.resolve(website, "..");
const content = path.join(website, "src/content/docs");

// Keep in step with `base` in astro.config.mjs.
const BASE = "/bazz";
const GITHUB = "https://github.com/Bazzulto/bazz";

// Repo folder -> site folder. `docs/` becomes `compiler/` because that is
// what its pages are about; its `design/` subfolder gets a section of its own.
const SECTIONS = [
  { from: "spec", to: "spec" },
  { from: "docs", to: "compiler" },
  { from: "docs/design", to: "design" },
  { from: "docs/guides", to: "guides" },
];

// Single files that become a page of their own, outside the sections above.
const FILES = [{ from: "CHANGELOG.md", to: "changelog" }];

// Where a repo Markdown file lands on the site, or null if it is not synced.
function routeOf(repoPath) {
  const file = FILES.find((f) => f.from === repoPath);
  if (file) return `${BASE}/${file.to}/`;
  const dir = path.posix.dirname(repoPath);
  const section = SECTIONS.find((s) => s.from === dir);
  if (!section || !repoPath.endsWith(".md")) return null;
  const name = path.posix.basename(repoPath, ".md");
  return name === "README" ? `${BASE}/${section.to}/` : `${BASE}/${section.to}/${name}/`;
}

// Rewrites one link target found in `sourcePath` (a repo path).
function rewriteTarget(target, sourcePath) {
  if (/^[a-z]+:/i.test(target) || target.startsWith("#") || target.startsWith("/")) return target;
  const [file, anchor] = target.split("#");
  const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(sourcePath), file));
  const route = routeOf(resolved);
  const hash = anchor ? `#${anchor}` : "";
  if (route) return route + hash;
  const kind = fs.existsSync(path.join(repo, resolved)) && fs.statSync(path.join(repo, resolved)).isDirectory() ? "tree" : "blob";
  return `${GITHUB}/${kind}/main/${resolved.replace(/\/$/, "")}${hash}`;
}

// Rewrites `](target)` links outside fenced code blocks, where a `](`
// could be code, and escapes headings.
function rewriteLinks(markdown, sourcePath) {
  let fenced = false;
  return markdown
    .split("\n")
    .map((line) => {
      if (/^\s*```/.test(line)) fenced = !fenced;
      if (fenced) return line;
      // A heading like `### List<T>` would lose `<T>` to the HTML parser
      // (GitHub shows it), so escape `<` in headings outside inline code.
      if (/^#{1,6} /.test(line)) line = line.split("`").map((part, i) => (i % 2 ? part : part.replace(/</g, "&lt;"))).join("`");
      return line.replace(/\]\(([^)\s]+)\)/g, (_, target) => `](${rewriteTarget(target, sourcePath)})`);
    })
    .join("\n");
}

function toPage(markdown, sourcePath) {
  const heading = markdown.match(/^# (.+)$/m);
  if (!heading) throw new Error(`${sourcePath} has no "# " heading to use as its title`);
  const title = heading[1].replace(/`/g, "");
  const name = path.posix.basename(sourcePath, ".md");
  // README is the section's front page; numbered chapters keep their order;
  // anything unnumbered (the glossary) goes last.
  const number = name.match(/^(\d+)-/);
  const order = name === "README" ? 0 : number ? Number(number[1]) : 1000;
  const body = rewriteLinks(markdown.replace(heading[0], ""), sourcePath);
  const frontmatter = [
    "---",
    `title: ${JSON.stringify(title)}`,
    "sidebar:",
    `  order: ${order}`,
    ...(name === "README" ? ["  label: Introduction"] : []),
    "editUrl: " + JSON.stringify(`${GITHUB}/edit/main/${sourcePath}`),
    "---",
  ];
  return frontmatter.join("\n") + "\n" + body.replace(/^\s+/, "");
}

function syncSection({ from, to }) {
  const target = path.join(content, to);
  fs.rmSync(target, { recursive: true, force: true });
  fs.mkdirSync(target, { recursive: true });
  for (const file of fs.readdirSync(path.join(repo, from))) {
    if (!file.endsWith(".md")) continue;
    const sourcePath = `${from}/${file}`;
    const page = toPage(fs.readFileSync(path.join(repo, sourcePath), "utf8"), sourcePath);
    fs.writeFileSync(path.join(target, file === "README.md" ? "index.md" : file), page);
  }
}

function syncFile({ from, to }) {
  const page = toPage(fs.readFileSync(path.join(repo, from), "utf8"), from);
  fs.writeFileSync(path.join(content, `${to}.md`), page);
}

const PLACEHOLDER = `---
title: API browser
description: The reference of the Bazz library, generated from its doc comments.
sidebar:
  label: API browser
---

This section is generated by \`bazz doc\` from the \`///\` doc comments of
the library, one page per type, grouped by namespace.

The \`bazz\` this site was built with has no \`doc\` command yet, so the
reference is empty for now. Until then, the library is described in the
[language reference](${BASE}/spec/13-the-bazzulto-namespace/), chapters 13
to 18.
`;

// The API browser's front page: every namespace by its full name, as
// declared in the `.bazz` files, with how many types it holds. `bazz doc`
// names the folders in lowercase, so the name comes from each namespace
// page's title, never from the folder.
function writeApiIndex(out) {
  const rows = namespacesOf(out).map(({ name, dir }) => {
    const types = fs.readdirSync(dir).filter((f) => f.endsWith(".md") && f !== "index.md").length;
    const route = path.relative(out, dir).split(path.sep).join("/");
    return `| [${name}](${BASE}/api/${route}/) | ${types} |`;
  });
  fs.writeFileSync(
    path.join(out, "index.md"),
    `---\ntitle: API browser\ndescription: The reference of the Bazz library, generated from its doc comments.\nsidebar:\n  label: API browser\n  order: 0\n---\n\nGenerated by \`bazz doc\` from the \`///\` doc comments of the library. Pick a namespace to see its types, by kind, with a summary of each.\n\n| Namespace | Types |\n|-----------|-------|\n${rows.join("\n")}\n`,
  );
}

// `bazz doc` links pages as relative files (`./error.md`, `../string.md`),
// which also work on GitHub. On the site a page lives at a route, so turn
// each relative `.md` link into the route of the file it names (an
// `index.md` is its folder's route), keeping the anchor. A doc comment may
// also link out of the API into the spec (`../../../spec/27-command-line.md`
// from `library/Bazzulto/CommandLine/`): the API tree sits one level below
// the site root, as `library/` does below the repo root, so such a link
// leaves `api/` and names a site section.
function rewriteApiLinks(dir, root = dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      rewriteApiLinks(file, root);
      continue;
    }
    if (!entry.name.endsWith(".md")) continue;
    const text = fs.readFileSync(file, "utf8").replace(/\]\(((?:\.{1,2}\/)[^)\s#]*\.md)(#[^)\s]*)?\)/g, (_, link, anchor = "") => {
      const target = path.relative(root, path.resolve(path.dirname(file), link)).split(path.sep).join("/");
      const route = target.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "/");
      if (route.startsWith("../")) return `](${BASE}/${route.slice(3)}${anchor})`;
      return `](${BASE}/api/${route}${anchor})`;
    });
    fs.writeFileSync(file, text);
  }
}

// Runs `bazz doc` when the compiler has it. The check reads `bazz help`,
// so a real failure of `bazz doc` still fails the build instead of being
// hidden behind the placeholder.
function syncApi() {
  const out = path.join(content, "api");
  fs.rmSync(out, { recursive: true, force: true });
  fs.mkdirSync(out, { recursive: true });
  const bazz = (args, options) =>
    spawnSync("cargo", ["run", "--quiet", "--release", "-p", "bazz-cli", "--", ...args], { cwd: repo, encoding: "utf8", ...options });
  const help = bazz(["help"]);
  if (help.error) {
    console.warn("sync: cargo not found, so the API reference is a placeholder");
  } else if (help.status !== 0) {
    throw new Error(`sync: building bazz failed:\n${help.stderr}`);
  } else if (!/^\s+doc\b/m.test(help.stdout)) {
    console.log("sync: this bazz has no `doc` command yet, so the API reference is a placeholder");
  } else {
    const doc = bazz(["doc", "--library", "--out", out], { stdio: "inherit" });
    if (doc.status !== 0) throw new Error("sync: `bazz doc` failed");
    // `bazz doc` writes an index per namespace; the section needs one too,
    // or /bazz/api/ is a dead link.
    writeApiIndex(out);
    rewriteApiLinks(out);
    return;
  }
  fs.writeFileSync(path.join(out, "index.md"), PLACEHOLDER);
}

// The header logo: Starlight wants it under src/, the master lives in assets/logo/.
fs.mkdirSync(path.join(website, "src/assets"), { recursive: true });
fs.copyFileSync(path.join(repo, "assets/logo/bazz.svg"), path.join(website, "src/assets/bazz.svg"));
// The icons and the social image are served as they are, from public/.
// Every file there is generated and git-ignored, so a fresh clone has no
// public/ folder until this makes it.
fs.mkdirSync(path.join(website, "public"), { recursive: true });
for (const [from, to] of [
  ["bazz.svg", "favicon.svg"],
  ["bazz-16.png", "favicon-16.png"],
  ["bazz-32.png", "favicon-32.png"],
  ["bazz-apple-touch.png", "apple-touch-icon.png"],
  ["bazz-og.png", "og.png"],
]) {
  fs.copyFileSync(path.join(repo, "assets/logo", from), path.join(website, "public", to));
}

SECTIONS.forEach(syncSection);
FILES.forEach(syncFile);
syncApi();
console.log(`sync: copied ${SECTIONS.map((s) => s.from + "/").join(", ")} into src/content/docs`);

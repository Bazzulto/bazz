// @ts-check
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import mermaid from "astro-mermaid";
import starlightLinksValidator from "starlight-links-validator";
import path from "node:path";
import { apiSidebar } from "./scripts/api-sidebar.mjs";
import bazz from "../editors/vscode/syntaxes/bazz.tmLanguage.json" with { type: "json" };

const chapters = (folder, names) => names.map((name) => ({ slug: `${folder}/${name}` }));

// GitHub Pages serves the repo's site under /bazz/. Keep `base` in step
// with BASE in scripts/sync.mjs, which writes links with it.
export default defineConfig({
  site: "https://bazzulto.github.io",
  base: "/bazz",
  trailingSlash: "always",
  integrations: [
    // Before Starlight, so ```mermaid blocks become diagrams instead of
    // code blocks (astro-mermaid's README, "Integration Order").
    mermaid({ autoTheme: true, enableLog: false }),
    starlight({
      title: "Bazz",
      description: "Bazz, the programming language of Bazzulto OS: a language made to be learned from.",
      favicon: "/favicon.svg",
      // Icons and the social card come from assets/logo through scripts/sync.mjs.
      head: [
        { tag: "link", attrs: { rel: "icon", href: "/bazz/favicon-16.png", sizes: "16x16", type: "image/png" } },
        { tag: "link", attrs: { rel: "icon", href: "/bazz/favicon-32.png", sizes: "32x32", type: "image/png" } },
        { tag: "link", attrs: { rel: "apple-touch-icon", href: "/bazz/apple-touch-icon.png", sizes: "180x180" } },
        { tag: "meta", attrs: { property: "og:image", content: "https://bazzulto.github.io/bazz/og.png" } },
        { tag: "meta", attrs: { property: "og:image:width", content: "1200" } },
        { tag: "meta", attrs: { property: "og:image:height", content: "630" } },
        { tag: "meta", attrs: { property: "og:image:alt", content: "The Bazz logo, a peach, and the name Bazz" } },
        { tag: "meta", attrs: { name: "twitter:card", content: "summary_large_image" } },
        { tag: "meta", attrs: { name: "twitter:image", content: "https://bazzulto.github.io/bazz/og.png" } },
      ],
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/Bazzulto/bazz" }],
      editLink: { baseUrl: "https://github.com/Bazzulto/bazz/edit/main/website/" },
      customCss: ["./src/styles/custom.css"],
      expressiveCode: { shiki: { langs: [bazz] } },
      plugins: [starlightLinksValidator()],
      routeMiddleware: "./src/routeData.ts",
      components: {
        Header: "./src/components/Header.astro",
        Sidebar: "./src/components/Sidebar.astro",
        Hero: "./src/components/Hero.astro",
      },
      // One group per section of the site; src/routeData.ts shows each
      // page only the group of its own section. nav.ts says which page is
      // in which section, and the group labels are the section names.
      sidebar: [
        {
          label: "Language",
          items: [
            { slug: "getting-started" },
            {
              label: "The language",
              items: [
                { label: "Introduction", slug: "spec" },
                ...chapters("spec", ["01-overview", "02-lexical-structure", "03-types", "04-declarations", "05-statements-and-expressions", "06-classes", "07-generics", "08-anonymous-types-and-typeof", "09-errors", "10-exceptions", "11-namespaces-and-visibility"]),
              ],
            },
            {
              label: "The standard library",
              items: chapters("spec", ["13-the-bazzulto-namespace", "14-collections", "15-math-and-random", "16-files-and-the-environment", "17-time", "18-text", "22-processes", "23-terminal-and-signals", "24-streaming-files", "25-globs", "26-json", "27-command-line"]),
            },
          ],
        },
        { label: "APIs", items: apiSidebar(path.join(import.meta.dirname, "src/content/docs/api")) },
        {
          label: "Tools",
          // How to use a tool, then what the spec promises about it. How the
          // tools work inside is theory and lives in Learn.
          items: [
            { slug: "tools" },
            { slug: "tools/debugging" },
            { slug: "tools/editor-support" },
            {
              label: "In the specification",
              items: chapters("spec", ["20-building-programs", "21-projects-and-solutions"]),
            },
          ],
        },
        {
          label: "Resources",
          items: [
            { slug: "resources" },
            { slug: "why-bazz" },
            ...chapters("spec", ["12-roadmap", "19-stability"]),
            { slug: "changelog" },
            { slug: "guides/distributing-on-macos" },
            { slug: "compiler/glossary" },
            { slug: "design/standard-library" },
          ],
        },
        {
          label: "Learn",
          items: [
            { slug: "learn" },
            {
              label: "How a compiler works",
              items: [
                { label: "Overview", slug: "compiler" },
                ...chapters("compiler", ["01-pipeline", "02-lexer", "03-parser", "04-checker", "05-interpreter", "06-vm"]),
              ],
            },
            {
              label: "How the tools work",
              items: [
                { label: "Bytecode files and executables", slug: "compiler/07-executables" },
                { label: "Loading projects and solutions", slug: "compiler/08-projects" },
                { label: "The debugger", slug: "compiler/09-debugger" },
                { label: "The language server", slug: "compiler/10-language-server" },
                { label: "The editor extension", slug: "compiler/11-editor-extension" },
              ],
            },
          ],
        },
      ],
    }),
  ],
  vite: {
    // The landing page imports golden programs from tests/golden/, outside
    // website/, so the dev server must be allowed to read the repo.
    server: { fs: { allow: [".."] } },
    // Mermaid and its layout engines ship as chunks over 500 kB. They load
    // only on a page with a diagram, so their size is expected, not a leak.
    build: { chunkSizeWarningLimit: 2000 },
  },
});

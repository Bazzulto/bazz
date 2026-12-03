// @ts-check
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import mermaid from "astro-mermaid";
import starlightLinksValidator from "starlight-links-validator";
import bazz from "./src/bazz.tmLanguage.json" with { type: "json" };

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
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/Bazzulto/bazz" }],
      editLink: { baseUrl: "https://github.com/Bazzulto/bazz/edit/main/website/" },
      customCss: ["./src/styles/custom.css"],
      expressiveCode: { shiki: { langs: [bazz] } },
      plugins: [starlightLinksValidator()],
      sidebar: [
        {
          label: "Start here",
          items: [
            { label: "Getting started", slug: "getting-started" },
            { label: "Why Bazz", link: "/spec/01-overview/#why-bazz-exists" },
          ],
        },
        { label: "Language reference", items: [{ autogenerate: { directory: "spec" } }] },
        { label: "How the compiler works", items: [{ autogenerate: { directory: "compiler" } }] },
        { label: "Design notes", collapsed: true, items: [{ autogenerate: { directory: "design" } }] },
        { label: "API reference", collapsed: true, items: [{ autogenerate: { directory: "api" } }] },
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

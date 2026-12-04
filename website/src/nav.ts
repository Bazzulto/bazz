// What the two bars at the top of every page hold, and which section of the
// site a page belongs to. The sidebar (astro.config.mjs) and the route
// middleware (routeData.ts) use the same section names.
import { getCollection } from "astro:content";

// Keep in step with `base` in astro.config.mjs.
const BASE = "/bazz";
const GITHUB = "https://github.com/Bazzulto/bazz";

export type Section = "Language" | "APIs" | "Tools" | "Learn" | "Resources";
export interface Link {
  label: string;
  href: string;
}
export interface Menu {
  label: string;
  /** The section this menu opens, to mark it on its pages. */
  section?: Section;
  items: Link[];
}

// A page id as a route: `spec/index` and `spec` are both `spec`.
const normalize = (id: string) => id.replace(/(^|\/)index$/, "").replace(/^\/|\/$/g, "");

const RESOURCE_PAGES = ["spec/12-roadmap", "spec/19-stability", "compiler/glossary"];
const TOOL_PAGES = ["spec/20-building-programs", "spec/21-projects-and-solutions", "compiler/07-executables", "compiler/08-projects", "compiler/10-language-server", "compiler/11-editor-extension"];
const SECTION_OF_FOLDER: Record<string, Section> = {
  spec: "Language",
  api: "APIs",
  tools: "Tools",
  learn: "Learn",
  compiler: "Learn",
  "getting-started": "Learn",
  resources: "Resources",
  "why-bazz": "Resources",
  changelog: "Resources",
  guides: "Resources",
  design: "Resources",
};

export function sectionOf(id: string): Section | undefined {
  const page = normalize(id);
  if (RESOURCE_PAGES.includes(page)) return "Resources";
  if (TOOL_PAGES.includes(page)) return "Tools";
  return SECTION_OF_FOLDER[page.split("/")[0]];
}

const page = (label: string, route: string): Link => ({ label, href: `${BASE}/${route}` });
const spec = (label: string, chapter: string) => page(label, `spec/${chapter}/`);

let cache: Promise<{ top: Menu[]; second: Menu[]; download: Link }> | undefined;

export function getNav() {
  return (cache ??= build());
}

async function build() {
  const pages = await getCollection("docs");
  const routes = new Set(pages.map((entry) => normalize(entry.id)));
  // One entry per namespace page, named as the .bazz files declare it.
  const namespaces = pages
    .filter((entry) => /^api\/[^/]+(\/[^/]+)*$/.test(normalize(entry.id)) && entry.id.endsWith("index"))
    .map((entry) => page(entry.data.title, `${normalize(entry.id)}/`))
    .sort((a, b) => a.label.localeCompare(b.label));

  const top: Menu[] = [
    {
      label: "Documentation",
      items: [
        page("Documentation home", ""),
        page("Language reference", "spec/"),
        page("API browser", "api/"),
        page("Tools", "tools/"),
        page("How the compiler works", "compiler/"),
        page("Resources", "resources/"),
      ],
    },
    {
      label: "Learn",
      section: "Learn",
      items: [
        page("Get started", "getting-started/"),
        page("Learn Bazz, step by step", "learn/"),
        page("Why Bazz", "why-bazz/"),
        spec("Read the overview", "01-overview"),
        page("How a compiler works", "compiler/01-pipeline/"),
        { label: "Golden programs on GitHub", href: `${GITHUB}/tree/main/tests/golden` },
      ],
    },
    {
      label: "Topics",
      items: [
        spec("Types and null safety", "03-types"),
        spec("Generics", "07-generics"),
        spec("Errors and exceptions", "09-errors"),
        spec("Collections", "14-collections"),
        spec("Text and regular expressions", "18-text"),
        spec("JSON", "26-json"),
        page("Compiler internals", "compiler/"),
        page("Standard library scope", "design/standard-library/"),
      ],
    },
  ];

  const second: Menu[] = [
    {
      label: "Language",
      section: "Language",
      items: [
        page("Language reference", "spec/"),
        spec("Overview", "01-overview"),
        spec("Lexical structure", "02-lexical-structure"),
        spec("Types and inference", "03-types"),
        spec("Declarations", "04-declarations"),
        spec("Statements and expressions", "05-statements-and-expressions"),
        spec("Classes", "06-classes"),
        spec("Generics", "07-generics"),
        spec("Anonymous types and typeof", "08-anonymous-types-and-typeof"),
        spec("Errors", "09-errors"),
        spec("Exceptions", "10-exceptions"),
        spec("Namespaces, imports and visibility", "11-namespaces-and-visibility"),
      ],
    },
    {
      label: "Features",
      items: [
        page("Type patterns", "spec/05-statements-and-expressions/#type-patterns"),
        spec("Generics", "07-generics"),
        spec("Errors", "09-errors"),
        spec("Exceptions", "10-exceptions"),
        page("Null safety", "spec/03-types/#null-and-nullable-types"),
        spec("Projects and solutions", "21-projects-and-solutions"),
        spec("Building executables", "20-building-programs"),
      ],
    },
    { label: "APIs", section: "APIs", items: [page("API browser", "api/"), ...namespaces] },
    {
      label: "Tools",
      section: "Tools",
      items: [
        page("The bazz command", "tools/"),
        page("bazz new", "tools/#make-a-project"),
        page("bazz build", "tools/#build-an-executable"),
        page("Debugging", "tools/debugging/"),
        page("bazz doc", "tools/#write-the-documentation"),
        page("Editor support", "tools/editor-support/"),
        spec("Projects and solutions", "21-projects-and-solutions"),
        page("Bytecode files and executables", "compiler/07-executables/"),
      ],
    },
    {
      label: "Resources",
      section: "Resources",
      items: [
        page("Why Bazz", "why-bazz/"),
        spec("Roadmap", "12-roadmap"),
        spec("Stability promise", "19-stability"),
        page("Changelog", "changelog/"),
        page("Distributing on macOS", "guides/distributing-on-macos/"),
        page("Glossary", "compiler/glossary/"),
        { label: "Source on GitHub", href: GITHUB },
      ],
    },
  ];

  // A link to a page that does not exist fails the build, so the bars
  // cannot rot when a page is renamed.
  for (const { href } of [...top, ...second].flatMap((menu) => menu.items)) {
    if (!href.startsWith(`${BASE}/`) && href !== `${BASE}/`) continue;
    const route = normalize(href.slice(BASE.length).split("#")[0]);
    if (route && !routes.has(route)) throw new Error(`nav.ts: ${href} is not a page of the site`);
  }
  return { top, second, download: { label: "Download Bazz", href: `${GITHUB}/releases` } };
}

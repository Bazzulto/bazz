// Gives each page the sidebar of its own section only (astro.config.mjs
// declares one group per section) and pages through that section alone.
import { defineRouteMiddleware } from "@astrojs/starlight/route-data";
import { sectionOf } from "./nav";

type Entry = { type: "link"; href: string; isCurrent: boolean; label: string } | { type: "group"; entries: Entry[]; label: string };

const links = (entries: Entry[]): Extract<Entry, { type: "link" }>[] =>
  entries.flatMap((entry) => (entry.type === "link" ? [entry] : links(entry.entries)));

export const onRequest = defineRouteMiddleware((context) => {
  const route = context.locals.starlightRoute;
  const section = sectionOf(route.id);
  const group = (route.sidebar as Entry[]).find((entry) => entry.type === "group" && entry.label === section);
  if (!group || group.type !== "group") return;
  route.sidebar = group.entries as typeof route.sidebar;

  const flat = links(group.entries);
  const at = flat.findIndex((link) => link.isCurrent);
  const edge = (link?: (typeof flat)[number]) => (link ? { type: "link" as const, label: link.label, href: link.href, isCurrent: false, attrs: {} } : undefined);
  if (at < 0) return;
  route.pagination = { prev: edge(flat[at - 1]), next: edge(flat[at + 1]) } as typeof route.pagination;
});

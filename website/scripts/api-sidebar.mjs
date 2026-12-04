// The sidebar of the API section: one group per namespace, named as the
// .bazz files declare it, with the types of that namespace and nothing else.
import fs from "node:fs";
import path from "node:path";
import { namespacesOf } from "./namespaces.mjs";

// The label a page asks for in its frontmatter, else its title.
function labelOf(file) {
  const text = fs.readFileSync(file, "utf8");
  return (text.match(/^ {2}label: "(.+)"$/m) ?? text.match(/^title: "(.+)"$/m))[1];
}

export function apiSidebar(apiDir) {
  if (!fs.existsSync(path.join(apiDir, "index.md"))) return [];
  const groups = namespacesOf(apiDir).map(({ name, dir }) => {
    const slug = `api/${path.relative(apiDir, dir).split(path.sep).join("/")}`;
    const types = fs
      .readdirSync(dir)
      .filter((file) => file.endsWith(".md") && file !== "index.md")
      .sort()
      .map((file) => ({ label: labelOf(path.join(dir, file)), slug: `${slug}/${file.replace(/\.md$/, "")}` }));
    return { label: name, collapsed: true, items: [{ label: "Overview", slug }, ...types] };
  });
  return [{ label: "API browser", slug: "api" }, ...groups];
}

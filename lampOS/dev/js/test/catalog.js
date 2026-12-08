// The catalog the tests are parametrized by: the kit's one catalog.json (dev/reference/gen.py writes it).
import { readFileSync } from "node:fs";

const here = new URL(".", import.meta.url);
export const CATALOG = JSON.parse(readFileSync(new URL("../../python/src/lamp/catalog.json", here), "utf8"));
export const TOPICS = CATALOG.topics;
export const SERVICES = CATALOG.services;

/** The `### \`name\`` headings of a reference page, before its shared types (as test_catalog.py reads them). */
export function headings(page, mark) {
  const body = readFileSync(new URL(`../../reference/${page}`, here), "utf8").split("\n## Shared types\n")[0];
  return new Set([...body.matchAll(new RegExp(`^${mark} \`([^\`]+)\`$`, "gm"))].map((m) => m[1]));
}

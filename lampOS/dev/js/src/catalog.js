// catalog.json, the kit's one catalog (dev/reference/gen.py writes it here and beside the Python
// library), read as a module in Node and in a browser alike.
import catalog from "./catalog.json" with { type: "json" };

export const CATALOG = catalog;

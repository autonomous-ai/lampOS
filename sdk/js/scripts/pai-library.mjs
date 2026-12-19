// Writes src/pai_library.json: the Python library (pai) and the websockets it runs on, as the files
// a deploy takes along to a robot whose own library is older or of a former name, as the Python kit's
// deploy does (pai/client.py, _library_for). Run by npm pack (prepack) and by the tests: from this
// checkout's sdk/python/src/pai and sdk/python/vendor/websockets, which the bridge builds in too.
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL("..", import.meta.url));
const pai = join(here, "..", "python", "src", "pai");
const version = readFileSync(join(pai, "_version.py"), "utf8").match(/^__version__ = "([^"]+)"$/m)[1];
const pkg = JSON.parse(readFileSync(join(here, "package.json"), "utf8"));
// PEP 440's 1.2.3rc1 is npm's 1.2.3-rc.1, and a development build's 1.2.3rc2.dev0 is 1.2.3-rc.2.dev.0.
const [, base, rc, dev] = /^(\d+\.\d+\.\d+)(?:rc(\d+))?(?:\.dev(\d+))?$/.exec(version);
const tags = [...(rc === undefined ? [] : [`rc.${rc}`]), ...(dev === undefined ? [] : [`dev.${dev}`])];
if (pkg.version !== base + (tags.length ? "-" + tags.join(".") : "")) {
  throw new Error(`package.json says ${pkg.version} and pai says ${version}: one version for both`);
}
const websockets = join(here, "..", "python", "vendor", "websockets");

const files = {};
for (const root of [pai, websockets]) {
  const name = root.split(sep).pop();
  const walk = (folder) => {
    for (const entry of readdirSync(folder).sort()) {
      const path = join(folder, entry);
      if (statSync(path).isDirectory()) {
        if (entry !== "__pycache__") walk(path);
      } else if (entry.endsWith(".py") || entry === "py.typed") {
        files[`${name}/${relative(root, path).split(sep).join("/")}`] = readFileSync(path).toString("base64");
      }
    }
  };
  walk(root);
}
writeFileSync(join(here, "src", "pai_library.json"), JSON.stringify({ version, files }));
console.error(`src/pai_library.json: pai ${version} and websockets, ${Object.keys(files).length} files`);

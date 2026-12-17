// A deploy takes the Python library (pai) along to a robot whose own is older or of a former name, as
// the Python kit's does: build 21233's bridge says lampos-kit 0.1.110 and gives its programs lamp and
// no pai, and a program with `import pai` deployed from here failed there (17 Dec, on a lamp). Here
// against a fake bridge whose apps run with such a library (pai.testing's SimApps), through PAI_PYTHON.
import { test, before } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";

import * as pai from "../src/index.js";

const python = process.env.PAI_PYTHON ?? "python3";
const version = readFileSync(new URL("../../python/src/pai/_version.py", import.meta.url), "utf8").match(/^__version__ = "([^"]+)"$/m)[1];
const PROGRAM = "import pai, os\nprint(pai.__version__, os.path.realpath(pai.__file__).startswith(os.path.realpath('.')), flush=True)\n";

// A fake bridge saying `metadata`, its apps run with a stable lamp's library (lamp, no pai).
const FAKE = `
import json, sys, tempfile, pathlib
from pai.testing import SimApps, lamp_bridge
library = pathlib.Path(tempfile.mkdtemp()) / "lib"
(library / "lamp").mkdir(parents=True)
(library / "lamp" / "__init__.py").write_text("__version__ = '0.1.110'\\n")
bridge = lamp_bridge(fast=True, metadata=json.loads(sys.argv[1]))
SimApps(bridge, library)
print(bridge.port, flush=True)
sys.stdin.read()
bridge.close()
`;

async function fakeLamp(metadata) {
  const child = spawn(python, ["-c", FAKE, JSON.stringify(metadata)], { stdio: ["pipe", "pipe", "inherit"] });
  const port = await new Promise((resolve, reject) => {
    child.once("exit", (code) => reject(new Error(`the fake bridge ended (${code})`)));
    createInterface({ input: child.stdout }).once("line", resolve);
  });
  return { at: `127.0.0.1:${port}`, stop: () => new Promise((resolve) => { child.once("exit", resolve); child.stdin.end(); }) };
}

async function deployed(metadata) {
  const lamp = await fakeLamp(metadata);
  const robot = await pai.connect(lamp.at);
  try {
    await robot.call("apps/deploy", { name: "which", entry: "which.py", files: { "which.py": Buffer.from(PROGRAM).toString("base64") } });
    // Until it says which pai it imported, or that there is none.
    for (let i = 0; ; i++) {
      const lines = (await robot.call("apps/logs", { name: "which" })).lines.map((each) => each.line);
      if (i >= 200 || lines.some((line) => / (True|False)$/.test(line) || /No module named/.test(line))) return lines;
      await new Promise((r) => setTimeout(r, 50));
    }
  } finally {
    robot.close();
    await lamp.stop();
  }
}

before(() => execFileSync(process.execPath, [new URL("../scripts/pai-library.mjs", import.meta.url).pathname]));

test("a stable lamp of the former name gets pai with the program, which imports it", async () => {
  for (const [library, library_version] of [["lampos-kit", "0.1.110"], ["physical-ai-sdk", "0.1.23"]]) {
    const lines = await deployed({ library, library_version });
    assert.ok(lines.includes(`${version} True`), `${library}: ${JSON.stringify(lines)}`);
  }
});

test("a lamp with this library gets the program alone", async () => {
  const lines = await deployed({ library: "physical-ai-sdk", library_version: version });
  assert.ok(lines.some((line) => /No module named 'pai'/.test(line)), JSON.stringify(lines));
});

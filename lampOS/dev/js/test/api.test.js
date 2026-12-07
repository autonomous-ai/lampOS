// lampos-kit's `api`, written by dev/reference/gen.py from the kit's one catalog: every name has its
// entry, each acts on the connection last made, and the package is the wheel's version.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import * as lamp from "../src/index.js";
import { startSim } from "./sim.js";
import { CATALOG } from "./catalog.js";

const apiName = (name) => name.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

test("every name of the catalog has its entry in api, and nothing else is there", () => {
  for (const kind of ["topics", "services"]) {
    const made = Object.values(lamp.api[kind]).map((entry) => entry.name).sort();
    assert.deepEqual(made, Object.keys(CATALOG[kind]).sort());
    for (const name of Object.keys(CATALOG[kind])) assert.equal(lamp.api[kind][apiName(name)].name, name);
  }
});

test("the package's catalog is the kit's one catalog, byte for byte", () => {
  const here = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
  assert.equal(here("../src/catalog.json"), here("../../python/src/lamp/catalog.json"));
  assert.deepEqual(lamp.catalog, CATALOG);
});

test("an entry says what the reference says of it", () => {
  assert.equal(lamp.api.topics.room_presence.info.kind, CATALOG.topics["room/presence"].kind);
  assert.equal(lamp.api.services.voice_say.info.summary, CATALOG.services["voice/say"].summary);
});

test("an entry acts on the connection last made", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    assert.equal(lamp.theLamp(), conn);
    assert.notEqual(await lamp.api.topics.room_presence.latest({ timeout: 3 }), null);
    assert.deepEqual(await lamp.api.services.voice_say.call({ text: "Hello" }), { outcome: "spoken" });
  } finally {
    conn.close();
  }
  assert.throws(() => lamp.api.topics.room_presence.publish({}), lamp.NotConnected);
});

test("the package is the wheel's version", () => {
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  const wheel = readFileSync(new URL("../../python/src/lamp/_version.py", import.meta.url), "utf8").match(/^__version__ = "([^"]+)"$/m)[1];
  assert.equal(pkg.version, wheel);
});

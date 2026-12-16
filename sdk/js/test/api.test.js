// @autonomous-ai/physical-ai's `api`, written by sdk/reference/gen.py from the kit's one catalog: every name has its
// entry, each acts on the connection last made, and the package is the wheel's version.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import * as pai from "../src/index.js";
import { startSim } from "./sim.js";
import { CATALOG } from "./catalog.js";

const apiName = (name) => name.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

test("every name of the catalog has its entry in api, and nothing else is there", () => {
  for (const kind of ["topics", "services"]) {
    const made = [...new Set(Object.values(pai.api[kind]).map((entry) => entry.name))].sort();
    assert.deepEqual(made, Object.keys(CATALOG[kind]).sort());
    for (const name of Object.keys(CATALOG[kind])) assert.equal(pai.api[kind][apiName(name)].name, name);
  }
});

test("the package's catalog is the kit's one catalog, byte for byte", () => {
  const here = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
  assert.equal(here("../src/catalog.json"), here("../../python/src/pai/catalog.json"));
  assert.deepEqual(pai.catalog, CATALOG);
});

test("an entry says what the reference says of it", () => {
  assert.equal(pai.api.topics.room_presence.info.kind, CATALOG.topics["room/presence"].kind);
  assert.equal(pai.api.services.voice_say.info.summary, CATALOG.services["voice/say"].summary);
});

test("an entry acts on the connection last made", async () => {
  const conn = await pai.connect(sim.at);
  try {
    assert.equal(pai.theRobot(), conn);
    assert.notEqual(await pai.api.topics.room_presence.latest({ timeout: 3 }), null);
    assert.deepEqual(await pai.api.services.voice_say.call({ text: "Hello" }), { outcome: "spoken" });
  } finally {
    conn.close();
  }
  assert.throws(() => pai.api.topics.room_presence.publish({}), pai.NotConnected);
});

test("both spellings reach one SDK entry and one service", async () => {
  assert.equal(pai.api.services.robot_socket, pai.api.services.lamp_socket);
  assert.equal(pai.api.topics.robot_health, pai.api.topics.lamp_health);
  const conn = await pai.connect(sim.at);
  try {
    assert.deepEqual(conn.services().filter((s) => s.endsWith("/socket")), ["robot/socket"]);
    for (const name of ["lamp/socket", "robot/socket"]) {
      await assert.rejects(conn.call(name, { path: "/run/other.sock", line: "x" }), /reaches only the kit's sockets/);
    }
    assert.deepEqual(await conn.latest("robot/health"), await conn.latest("lamp/health"));
  } finally {
    conn.close();
  }
});

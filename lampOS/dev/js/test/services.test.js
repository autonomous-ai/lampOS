// Every service of the catalog answers on the simulated lamp, from JavaScript, in the shape of its
// reference example, or refuses as the reference says it does: ten's
// dev/python/tests/test_sim_services.py, here. A fresh simulated lamp for each, as there.
import { test } from "node:test";
import assert from "node:assert/strict";

import * as lamp from "../src/index.js";
import { startSim } from "./sim.js";
import { SERVICES } from "./catalog.js";

const folder = (files) => Object.fromEntries(Object.entries(files).map(([name, text]) => [name, Buffer.from(text).toString("base64")]));
const SKILL = { name: "pep-talk", files: folder({ "skill.toml": 'version = "1.0.0"\n', "SKILL.md": "---\n" }) };
// the reference's example request, but where its files are an ellipsis
const REQUESTS = Object.fromEntries(Object.entries(SERVICES).map(([name, service]) => [name, service.example.request]));
REQUESTS["skills/check"] = REQUESTS["skills/push"] = SKILL;
const ANSWERED = Object.keys(SERVICES).filter((name) => !("refused" in SERVICES[name])).sort();
const REFUSED = Object.keys(SERVICES).filter((name) => "refused" in SERVICES[name]).sort();

async function withSim(fn) {
  const sim = await startSim();
  const conn = await lamp.connect(sim.at);
  try {
    await fn(conn);
  } finally {
    conn.close();
    await sim.stop();
  }
}

async function ready(conn, name) {
  if (name.startsWith("apps/") && name !== "apps/deploy") await conn.call("apps/deploy", REQUESTS["apps/deploy"]);
  if (name === "skills/remove") await conn.call("skills/push", SKILL);
}

const kind = (value) => (value === null ? "null" : Array.isArray(value) ? "array" : typeof value);

/** The answer has the example's kind, and an object every key of the example's and the same `ok`. */
function shaped(answer, example) {
  assert.equal(kind(answer), kind(example), JSON.stringify(answer));
  if (kind(example) === "object") {
    for (const key of Object.keys(example)) assert.ok(key in answer, `${key} missing from ${JSON.stringify(answer)}`);
    assert.equal(answer.ok, example.ok, JSON.stringify(answer));
  }
}

test("the catalog's services split into answered and refused, all of them", () => {
  assert.equal(ANSWERED.length + REFUSED.length, Object.keys(SERVICES).length);
  assert.ok(ANSWERED.length > 0 && REFUSED.length > 0);
});

for (const name of ANSWERED) {
  test(`service ${name} answers in its example's shape`, () => withSim(async (conn) => {
    await ready(conn, name);
    shaped(await conn.call(name, REQUESTS[name]), SERVICES[name].example.response);
  }));
}

for (const name of REFUSED) {
  test(`service ${name} refuses by design, saying why`, () => withSim(async (conn) => {
    const why = SERVICES[name].refused;
    await assert.rejects(conn.call(name, REQUESTS[name]), (error) => error instanceof lamp.ServiceError && error.message.includes(why));
  }));
}

test("a pushed skill is listed and removed", () => withSim(async (conn) => {
  await conn.call("skills/push", SKILL);
  assert.deepEqual((await conn.call("skills/list", {})).skills.map((s) => s.name), ["pep-talk"]);
  assert.ok((await conn.call("skills/remove", { name: "pep-talk" })).ok);
  assert.deepEqual((await conn.call("skills/list", {})).skills, []);
  assert.ok(!(await conn.call("skills/remove", { name: "pep-talk" })).ok);
}));

test("lamp/socket reaches only the kit's sockets", () => withSim(async (conn) => {
  await assert.rejects(conn.call("lamp/socket", { path: "/run/other.sock", line: "x" }), /reaches only the kit's sockets/);
}));

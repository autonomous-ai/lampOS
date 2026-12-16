// Every topic of the reference, by name, from JavaScript against the simulated robot, and what the
// reference names that no client may reach: ten's sdk/python/tests/test_catalog.py, here.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";

import * as pai from "../src/index.js";
import { startSim } from "./sim.js";
import { CATALOG, TOPICS, SERVICES, headings } from "./catalog.js";

let sim, conn;
before(async () => {
  sim = await startSim();
  conn = await pai.connect(sim.at);
});
after(async () => {
  conn?.close();
  await sim?.stop();
});

test("the catalog is the reference but what stays on the robot", () => {
  const named = headings("topics.md", "###");
  const keptHome = [...named].filter((name) => !(name in TOPICS));
  assert.deepEqual(Object.keys(TOPICS).filter((name) => !named.has(name)), []);
  assert.equal(keptHome.length, CATALOG.stays_on_the_robot);
  assert.deepEqual(new Set(Object.keys(SERVICES)), headings("services.md", "##"));
});

test("the sim does not serve what stays on the robot", () => {
  const keptHome = [...headings("topics.md", "###")].filter((name) => !(name in TOPICS));
  const served = new Set(conn.topics().map((t) => t.topic));
  assert.deepEqual(keptHome.filter((name) => served.has(name)), []);
});

for (const name of Object.keys(TOPICS).sort()) {
  test(`topic ${name} is reached by name`, async () => {
    const topic = TOPICS[name];
    if (topic.kind === "latest" && topic.example !== null) {
      assert.notEqual(await conn.latest(name, { timeout: 3 }), null);
      return;
    }
    // Nothing kept: a listener gets what is said from then on. Said again until heard, since a
    // subscription takes effect a moment after it is sent (Python's test waits on the sim's side).
    const said = { heard: name };
    const heard = conn.listen(name, { timeout: 3 });
    const again = setInterval(() => conn.publish(name, said), 100);
    try {
      const { value } = await heard.next();
      assert.deepEqual(value, said);
    } finally {
      clearInterval(again);
      heard.close();
    }
  });
}

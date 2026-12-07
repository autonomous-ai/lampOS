// The two libraries on one simulated lamp: what JavaScript publishes the Python library hears, and
// the other way round, and a service answers both the same.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";

import * as lamp from "../src/index.js";
import { startSim } from "./sim.js";

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

/** Run a Python program with the kit's library, LAMP set to the sim; resolves with its stdout. */
function python(program) {
  const child = spawn(process.env.LAMP_PYTHON ?? "python3", ["-c", program], {
    env: { ...process.env, LAMP: sim.at }, stdio: ["ignore", "pipe", "pipe"],
  });
  let out = "", err = "";
  child.stdout.on("data", (chunk) => { out += chunk; });
  child.stderr.on("data", (chunk) => { err += chunk; });
  const done = new Promise((resolve, reject) => {
    child.once("exit", (code) => (code === 0 ? resolve(out) : reject(new Error(`python ended ${code}: ${err}`))));
  });
  return { done, kill: () => child.kill() };
}

test("what JavaScript publishes, Python hears", async () => {
  const conn = await lamp.connect(sim.at);
  const said = { from: "js", n: 1, words: ["déjà", "vu"] };
  const heard = python(`
import json, lamp
lamp.connect()
with lamp.listen("cross/from_js", timeout=10) as messages:
    print(json.dumps(next(iter(messages))))
`);
  const again = setInterval(() => conn.publish("cross/from_js", said), 100);
  try {
    assert.deepEqual(JSON.parse(await heard.done), said);
  } finally {
    clearInterval(again);
    conn.close();
  }
});

test("what Python publishes, JavaScript hears", async () => {
  const conn = await lamp.connect(sim.at);
  const speaker = python(`
import time, lamp
lamp.connect()
for _ in range(100):
    lamp.publish("cross/from_py", {"from": "py", "n": 2})
    time.sleep(0.1)
`);
  speaker.done.catch(() => {});
  const heard = conn.listen("cross/from_py", { timeout: 10 });
  try {
    const { value } = await heard.next();
    assert.deepEqual(value, { from: "py", n: 2 });
  } finally {
    heard.close();
    speaker.kill();
    conn.close();
  }
});

test("a kept value one library publishes is the other's latest", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    await python(`
import lamp
lamp.connect()
lamp.publish("cross/state", {"mode": "reading"}, latest=True)
lamp.flush()
`).done;
    let got = null;
    for (let i = 0; i < 50 && got === null; i++) {
      got = await conn.latest("cross/state", { timeout: 0.2 }).catch(() => null);
    }
    assert.deepEqual(got, { mode: "reading" });
  } finally {
    conn.close();
  }
});

test("a service answers JavaScript as it answers Python", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    const fromPy = JSON.parse(await python(`
import json, lamp
lamp.connect()
print(json.dumps(lamp.call("voice/say", {"text": "Hello"})))
`).done);
    assert.deepEqual(await conn.call("voice/say", { text: "Hello" }), fromPy);
  } finally {
    conn.close();
  }
});

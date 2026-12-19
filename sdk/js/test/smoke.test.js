// The client against the simulated robot: connect, the lists, a call, a topic of its own read back.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import * as pai from "@autonomous-ai/physical-ai";
import { startSim } from "./sim.js";

const home = mkdtempSync(join(tmpdir(), "pai-js-"));
process.env.XDG_STATE_HOME = process.env.XDG_CONFIG_HOME = home;
process.env.PAI_PYTHON ??= "python3";
let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); rmSync(home, { recursive: true, force: true }); });

test("connect lists the sim's topics and services", async () => {
  const l = await pai.connect(sim.at);
  try {
    assert.ok(l.topics().some((t) => t.topic === "room/presence"));
    assert.ok(l.services().includes("voice/say"));
  } finally {
    l.close();
  }
});

test("voice/say answers spoken", async () => {
  const l = await pai.connect(sim.at);
  try {
    assert.deepEqual(await l.call("voice/say", { text: "Hello" }), { outcome: "spoken" });
  } finally {
    l.close();
  }
});

test("a topic of its own is published and read back", async () => {
  const l = await pai.connect(sim.at);
  try {
    const heard = l.listen("demo/js_hello", { timeout: 5 });
    const got = (async () => { for await (const m of heard) return m; })();
    await new Promise((r) => setTimeout(r, 200));
    l.publish("demo/js_hello", { text: "hi" });
    // the bridge lists the topic at its first message; publish again once it is listened to
    const again = setInterval(() => l.publish("demo/js_hello", { text: "hi" }), 200);
    try {
      assert.deepEqual(await got, { text: "hi" });
    } finally {
      clearInterval(again);
    }
  } finally {
    l.close();
  }
});

test("an unknown service is refused by name, with a near one", async () => {
  const l = await pai.connect(sim.at);
  try {
    await assert.rejects(l.call("voice/sya", {}), (e) => e instanceof pai.UnknownService && /voice\/say/.test(e.message));
  } finally {
    l.close();
  }
});

test("a sole simulator, saved robot, ROBOT and explicit host in increasing priority", async (t) => {
  const { ROBOT, LAMP } = process.env;
  t.after(() => {
    for (const [key, value] of Object.entries({ ROBOT, LAMP })) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  });
  process.env.LAMP = sim.at;
  delete process.env.ROBOT;
  const missing = () => assert.rejects(pai.connect(), (e) => e instanceof pai.RobotError && /ROBOT/.test(e.message));
  process.env.XDG_STATE_HOME = join(home, "empty");
  await missing();
  process.env.XDG_STATE_HOME = home;
  (await pai.connect()).close();
  const other = await startSim();
  try {
    await missing();
    mkdirSync(join(home, "pai"), { recursive: true });
    writeFileSync(join(home, "pai", "robot"), sim.at);
    (await pai.connect()).close();
    writeFileSync(join(home, "pai", "robot"), "127.0.0.1:1");
  } finally {
    await other.stop();
  }

  process.env.ROBOT = sim.at;
  const robot = await pai.connect();
  try {
    assert.ok(robot instanceof pai.Robot);
    assert.equal(pai.theRobot(), robot);
  } finally {
    robot.close();
  }
  assert.throws(() => pai.theRobot(), pai.NotConnected);

  process.env.ROBOT = "127.0.0.1:1";
  (await pai.connect(sim.at)).close();
});

test("a program deployed to a lamp that has not migrated connects with a plain connect()", async (t) => {
  // Such a lamp's bridge (build 21233) gives a program LAMP and LAMP_APP, and no ROBOT.
  const before = { ROBOT: process.env.ROBOT, LAMP: process.env.LAMP, LAMP_APP: process.env.LAMP_APP, XDG_STATE_HOME: process.env.XDG_STATE_HOME, XDG_CONFIG_HOME: process.env.XDG_CONFIG_HOME };
  t.after(() => {
    for (const [key, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  });
  delete process.env.ROBOT;
  process.env.XDG_STATE_HOME = process.env.XDG_CONFIG_HOME = join(home, "nothing-saved");  // no saved robot, no local sim to fall back on
  process.env.LAMP = sim.at;
  delete process.env.LAMP_APP;
  await assert.rejects(pai.connect(), pai.RobotError);  // LAMP alone is not an address
  process.env.LAMP_APP = "hello";
  const robot = await pai.connect();
  assert.equal(robot.url, `ws://${sim.at}`);
  robot.close();
});

test("a program given LAMP and its app's name as PAI_APP connects too", async (t) => {
  const before = { ROBOT: process.env.ROBOT, LAMP: process.env.LAMP, PAI_APP: process.env.PAI_APP, LAMP_APP: process.env.LAMP_APP, XDG_STATE_HOME: process.env.XDG_STATE_HOME, XDG_CONFIG_HOME: process.env.XDG_CONFIG_HOME };
  t.after(() => {
    for (const [key, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  });
  delete process.env.ROBOT;
  delete process.env.LAMP_APP;
  process.env.XDG_STATE_HOME = process.env.XDG_CONFIG_HOME = join(home, "nothing-saved");
  process.env.LAMP = sim.at;
  process.env.PAI_APP = "hello";
  const robot = await pai.connect();
  assert.equal(robot.url, `ws://${sim.at}`);
  robot.close();
});

test("the public API exports only the robot names for connections and errors", () => {
  for (const old of ["Lamp", "theLamp", "LampError"]) assert.ok(!(old in pai));
  assert.equal(new pai.RobotError("example").name, "RobotError");
  assert.ok(new pai.NotConnected("example") instanceof pai.RobotError);
});

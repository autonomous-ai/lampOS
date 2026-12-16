// The client against the simulated robot: connect, the lists, a call, a topic of its own read back.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";

import * as pai from "@autonomous-ai/physical-ai";
import { startSim } from "./sim.js";

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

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

test("ROBOT supplies the default host and an explicit host wins", async (t) => {
  const { ROBOT, LAMP } = process.env;
  t.after(() => {
    for (const [key, value] of Object.entries({ ROBOT, LAMP })) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  });
  process.env.LAMP = sim.at;
  delete process.env.ROBOT;
  await assert.rejects(pai.connect(), (error) => error instanceof pai.RobotError && /ROBOT/.test(error.message));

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

test("the public API exports only the robot names for connections and errors", () => {
  for (const old of ["Lamp", "theLamp", "LampError"]) assert.ok(!(old in pai));
  assert.equal(new pai.RobotError("example").name, "RobotError");
  assert.ok(new pai.NotConnected("example") instanceof pai.RobotError);
});

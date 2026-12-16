// robot.light(): the ring's claim on light/request, until the robot's own clock, given back by release().
import { test, before, after } from "node:test";
import assert from "node:assert/strict";

import * as pai from "@autonomous-ai/physical-ai";
import { startSim } from "./sim.js";

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

test("a light is asked for, shows in light/drawn, and release gives it back", async () => {
  const robot = await pai.connect(sim.at);
  try {
    const glow = await robot.light("blue", 4, 20);
    assert.ok(glow instanceof pai.Glow);
    await new Promise((r) => setTimeout(r, 600));
    const state = await robot.latest("light/drawn", { timeout: 2 });
    assert.equal(state.colour, "blue");
    assert.equal(state.level, 4);
    await glow.release();
    await glow.release(); // twice is nothing
    await new Promise((r) => setTimeout(r, 800));
    const back = await robot.latest("light/drawn", { timeout: 2 });
    assert.notEqual(back.colour, "blue");
  } finally {
    robot.close();
  }
});

test("a colour, a level or seconds that are not allowed are a RangeError, and nothing is asked", async () => {
  const robot = await pai.connect(sim.at);
  try {
    await assert.rejects(robot.light("mauve", 3), RangeError);
    await assert.rejects(robot.light("blue", 0), RangeError);
    await assert.rejects(robot.light("blue", 6), RangeError);
    await assert.rejects(robot.light("blue", 2.5), RangeError);
    await assert.rejects(robot.light("blue", 3, 0), RangeError);
    await assert.rejects(robot.light("blue", 3, -1), RangeError);
    await assert.rejects(robot.light("blue", 3, Number.NaN), RangeError);
    await assert.rejects(robot.light("blue", 3, 5, { source: "" }), RangeError);
    await assert.rejects(robot.light("blue", 3, 5, { source: "x".repeat(65) }), RangeError);
    await assert.rejects(robot.light("blue", 3, 5, { source: "skill:a\nb" }), RangeError);
    await assert.rejects(robot.light("blue", 3, 5, { source: "skill:a\u0085b" }), RangeError);
  } finally {
    robot.close();
  }
});

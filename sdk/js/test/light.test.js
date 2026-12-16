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

function recordingRobot() {
  const robot = Object.create(pai.Robot.prototype);
  const requests = [];
  robot.latest = async () => ({ stamp: { clock_id: "test", at_us: 5 } });
  robot.publish = (_, request) => requests.push(request.claim);
  return { robot, requests };
}

test("a renewal waiting for the clock cannot reclaim a released light", async () => {
  const { robot, requests } = recordingRobot();
  const glow = await robot.light("blue", 4);
  const clock = robot.latest;
  let resume;
  robot.latest = () => new Promise((resolve) => { resume = resolve; });
  const renewal = glow._ask();
  robot.latest = clock;
  await glow.release();
  resume(await clock());
  await renewal;
  assert.deepEqual(requests.map((claim) => claim.until_us), [10000005, 5]);
  assert.equal(glow._timer, null);
});

test("two robots in one process do not reuse the same light claim", async () => {
  const first = recordingRobot();
  const second = recordingRobot();
  await first.robot.light("blue", 4, 1);
  await second.robot.light("blue", 4, 1);
  assert.notEqual(first.requests[0].source, second.requests[0].source);
});

test("browser light claims need no Node globals and fit 64 UTF-8 bytes", async () => {
  const { robot, requests } = recordingRobot();
  const { process, Buffer } = globalThis;
  try {
    globalThis.process = globalThis.Buffer = undefined;
    await robot.light("blue", 4, 1);
    await robot.light("blue", 4, 1, { source: "🌙".repeat(16) });
    await assert.rejects(robot.light("blue", 4, 1, { source: "🌙".repeat(17) }), RangeError);
  } finally {
    globalThis.process = process;
    globalThis.Buffer = Buffer;
  }
  assert.equal(requests.length, 2);
  assert.ok(requests[0].source.startsWith("skill:pai-js#"));
  assert.match(requests[1].source, /^(?:🌙)+#/u);
  assert.ok(new TextEncoder().encode(requests[1].source).length <= 64);
});

// How the client fails: by the Python library's error names, at once where it can tell.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:net";

import * as lamp from "../src/index.js";
import { startSim } from "./sim.js";
import { TOPICS } from "./catalog.js";

let sim;
before(async () => { sim = await startSim(); });
after(async () => { await sim?.stop(); });

test("a name no topic can have is refused at once", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    assert.throws(() => conn.listen("Bad Topic"), RangeError);
    await assert.rejects(conn.latest("room presence"), RangeError);
    assert.throws(() => conn.publish("demo/Hello", {}), /is not a topic: tokens of/);
    assert.throws(() => conn.publish("demo/latest", {}), /none of them subs, latest, pubs or declaration/);
  } finally {
    conn.close();
  }
});

test("an event topic keeps nothing: latest is null at once", async () => {
  const name = Object.keys(TOPICS).find((topic) => TOPICS[topic].kind === "event");
  const conn = await lamp.connect(sim.at);
  try {
    const began = Date.now();
    assert.equal(await conn.latest(name, { timeout: 3 }), null);
    assert.ok(Date.now() - began < 500);
  } finally {
    conn.close();
  }
});

test("a topic not there in time is UnknownTopic, with a near name", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    await assert.rejects(conn.latest("room/presenc", { timeout: 0.3 }), (e) => e instanceof lamp.UnknownTopic && /room\/presence/.test(e.message));
    const heard = conn.listen("nobody/says_this", { timeout: 0.3 });
    await assert.rejects(heard.next(), lamp.UnknownTopic);
  } finally {
    conn.close();
  }
});

test("listening with a timeout ends in Timeout when nothing comes; seconds ends it quietly", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    conn.publish("demo/quiet", { once: true });
    const heard = conn.listen("demo/quiet", { timeout: 0.5 });
    await assert.rejects((async () => { for (;;) await heard.next(); })(), lamp.Timeout);
    const brief = conn.listen("demo/quiet", { seconds: 0.3 });
    const got = [];
    for await (const message of brief) got.push(message);
    assert.deepEqual(got, []);
  } finally {
    conn.close();
  }
});

test("closing the connection rejects a call under way with NotConnected, and ends a listener", async () => {
  const conn = await lamp.connect(sim.at);
  const heard = conn.listen("demo/never");
  const waiting = heard.next();
  const calling = conn.call("think/slow", { prompt: "take your time" }, { timeout: 30 });
  conn.close();
  await assert.rejects(calling, lamp.NotConnected);
  assert.deepEqual(await waiting, { done: true, value: undefined });
  assert.throws(() => conn.publish("demo/after", {}), lamp.NotConnected);
});

test("close() during a call rejects it, naming the service and the line that called", async () => {
  const conn = await lamp.connect(sim.at);
  const said = conn.call("voice/say", { text: "hi" });
  conn.close();
  await assert.rejects(said, (e) => e instanceof lamp.NotConnected
    && e.message === "this connection was closed before voice/say answered" && /errors\.test\.js/.test(e.stack));
});

test("close() while a loop listens ends the loop, for a topic that is there and one that is not", async () => {
  const conn = await lamp.connect(sim.at);
  const loop = async (topic, options) => {
    for await (const message of conn.listen(topic, options));
    return "ended";
  };
  const loops = [loop("room/presence"), loop("demo/never", { timeout: 30 })];
  setTimeout(() => conn.close(), 200);
  assert.deepEqual(await Promise.all(loops), ["ended", "ended"]);
});

test("a call request that is not an object is a TypeError", async () => {
  const conn = await lamp.connect(sim.at);
  try {
    await assert.rejects(conn.call("voice/say", "Hello"), TypeError);
  } finally {
    conn.close();
  }
});

test("nothing listening on the port is NotConnected; something not a bridge is Timeout", async () => {
  const unused = await new Promise((resolve) => { const s = createServer().listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => resolve(port)); }); });
  await assert.rejects(lamp.connect(`127.0.0.1:${unused}`, { timeout: 2 }), lamp.NotConnected);
  const silent = createServer((socket) => socket.on("error", () => {})).listen(0, "127.0.0.1");
  await new Promise((resolve) => silent.once("listening", resolve));
  try {
    await assert.rejects(lamp.connect(`127.0.0.1:${silent.address().port}`, { timeout: 0.5 }), lamp.Timeout);
  } finally {
    silent.close();
  }
});

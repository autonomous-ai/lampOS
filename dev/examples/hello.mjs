// A robot program without the library: Node 22 or newer, no packages.
//   ROBOT=lamp-xxxx.local node hello.mjs
// It lists topics and services, reads room/presence, says hello, nods, and
// publishes its own topic and reads it back: exit 0 once all of that is done,
// else 1 and why, a connection closed first included. The wire is in
// ../reference/wire.md.
const robot = process.env.ROBOT ?? "lamp-xxxx.local";
const url = `ws://${/:\d+$/.test(robot) ? robot : robot + ":8765"}`;
const ws = new WebSocket(url, "foxglove.websocket.v1");
ws.binaryType = "arraybuffer";

const utf8 = new TextEncoder(), text = new TextDecoder();
const topics = new Map(), services = new Map();   // name -> the bridge's id
const listeners = new Map();                      // my subscription id -> function
const calls = new Map();                          // my call id -> {resolve, reject}
let ids = 0, opened = false, finished = false;

const send = (message) => ws.send(JSON.stringify(message));

function listen(topic, heard) {
  if (!topics.has(topic)) throw new Error(`no topic ${topic} on this robot`);
  const id = ++ids;
  listeners.set(id, heard);
  send({ op: "subscribe", subscriptions: [{ id, channelId: topics.get(topic) }] });
}

function call(service, request) {
  if (!services.has(service)) throw new Error(`no service ${service} on this robot`);
  const encoding = utf8.encode("json"), body = utf8.encode(JSON.stringify(request));
  const frame = new Uint8Array(13 + encoding.length + body.length);
  const view = new DataView(frame.buffer), callId = ++ids;
  view.setUint8(0, 2);                            // 2: a service call
  view.setUint32(1, services.get(service), true); // every integer little-endian
  view.setUint32(5, callId, true);
  view.setUint32(9, encoding.length, true);
  frame.set(encoding, 13);
  frame.set(body, 13 + encoding.length);
  ws.send(frame);
  return new Promise((resolve, reject) => calls.set(callId, { resolve, reject }));
}

function advertise(topic, kind = "event") {       // "latest": the bridge keeps the newest
  const id = ++ids;
  send({ op: "advertise", channels: [{ id, topic, encoding: "json", schemaName: "json", lamp_kind: kind }] });
  return (message) => {
    const body = utf8.encode(JSON.stringify(message)), frame = new Uint8Array(5 + body.length);
    frame[0] = 1;                                 // 1: a message on my channel
    new DataView(frame.buffer).setUint32(1, id, true);
    frame.set(body, 5);
    ws.send(frame);
  };
}

async function main() {
  console.log("topics:", [...topics.keys()].sort().join(" "));
  console.log("services:", [...services.keys()].sort().join(" "));

  listen("room/presence", (presence) => console.log("room/presence:", JSON.stringify(presence)));
  console.log("voice/say:", JSON.stringify(await call("voice/say", { text: "Hello from Node" })));

  // A nod is asked of the service body/mood, which answers at once; what became
  // of it comes on the topic body/gesture, so listen there before asking.
  // listen() checks body/gesture is there before the nod is asked, so a robot without it moves not at all.
  // Only an "over" after this nod's own "began" counts: a nod already playing may end first.
  // The topic names no caller, so a nod another program asks at the same moment can't be told apart.
  let nod, began = false;
  const nodded = new Promise((played, notPlayed) => (nod = { played, notPlayed }));
  nodded.catch(() => {});                         // a drop may be told before the call below is answered
  listen("body/gesture", (gesture) => {
    if (gesture.name !== "nod") return;           // the body's own idle and shifts come here too
    console.log("body/gesture:", JSON.stringify(gesture));
    if (gesture.state === "began") began = true;
    else if (gesture.state === "over") { if (began) nod.played(); }  // it played
    else {                                        // dropped: it didn't, and why
      nod.notPlayed(new Error(`the nod was not played: ${gesture.state}${gesture.why ? `, ${gesture.why}` : ""}`));
    }
  });
  console.log("body/mood:", JSON.stringify(await call("body/mood", { gesture: "nod" })));
  await nodded;

  const publish = advertise("demo/hello", "latest");
  publish({ text: "hi", from: "node" });
  // The bridge lists a new topic at its first message: wait for it, then read it back.
  while (!topics.has("demo/hello")) await new Promise((told) => (topics.onNew = told));
  await new Promise((heard) => listen("demo/hello", (message) => {
    console.log("demo/hello:", JSON.stringify(message));
    heard();
  }));
  finished = true;                                // its own close, all done: exit 0
  ws.close();
}

let started = false;
ws.onmessage = ({ data }) => {
  if (typeof data === "string") {
    const message = JSON.parse(data);
    if (message.op === "advertise") {
      for (const channel of message.channels) {
        topics.set(channel.topic, channel.id);
      }
      topics.onNew?.();
    } else if (message.op === "unadvertise") {
      for (const [topic, id] of topics) if (message.channelIds.includes(id)) topics.delete(topic);
    } else if (message.op === "advertiseServices") {
      for (const service of message.services) services.set(service.name, service.id);
    } else if (message.op === "serviceCallFailure") {
      calls.get(message.callId)?.reject(new Error(message.message));
      calls.delete(message.callId);
    } else if (message.op === "status" && message.level > 0) {
      console.error("the bridge:", message.message);
    }
    // The bridge tells its topics, then its services, once each at the start.
    if (!started && topics.size && services.size) {
      started = true;
      main().catch((error) => { console.error(error.message); process.exit(1); });
    }
    return;
  }
  const view = new DataView(data), op = view.getUint8(0);
  if (op === 1) {                                 // 1: a message: my subscription id, its time, JSON
    listeners.get(view.getUint32(1, true))?.(JSON.parse(text.decode(new Uint8Array(data, 13))));
  } else if (op === 3) {                          // 3: a service's answer: service, call, encoding, JSON
    const callId = view.getUint32(5, true), at = 13 + view.getUint32(9, true);
    calls.get(callId)?.resolve(JSON.parse(text.decode(new Uint8Array(data, at))));
    calls.delete(callId);
  }
};
ws.onopen = () => (opened = true);
ws.onerror = () => {                              // never opened: no robot answers there
  if (!opened) { console.error(`no robot at ${url}: run pai doctor`); process.exit(1); }
};
ws.onclose = ({ code, reason }) => {              // closed before it was done: what it waited for never comes
  if (finished) return;
  console.error(`the connection closed before the program was done: ${reason || `code ${code}`}`);
  process.exit(1);
};

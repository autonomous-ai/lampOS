// ROS hello: the kit's hello-nod and see-you as one program with the bus layer (`lampos/ros`), the JavaScript twin of sdk/examples/ros-hello.
//
// Back at your desk after a minute or more away, the lamp gives a warm glow and a small nod. When you stand up and leave after a long sitting, it
// turns your way, nods up a little and says one short goodbye. Both are a skill's: they give way the moment someone talks to the lamp, and a lamp
// that twitches at every move reads as a machine, so each waits its turn (a long absence, a long sitting, hours between goodbyes).
//
// A program on your computer (paired, `bus` ticked): the lamp runs no JavaScript today, so this is not an installed app. It never waits on a
// person: a refusal (asleep, someone talking, private) is printed and the program carries on.
import { pathToFileURL } from 'node:url';
import { RosError, connect } from 'lampos/ros';

export const AWAY_MIN_S = 60;                 // hello-nod: nobody at the desk for this long, then back
export const SITTING_MIN_S = 30 * 60;         // see-you: a sitting this long, then standing up to leave
export const GOODBYE_EVERY_S = 2 * 3600;      // see-you: at most one goodbye in this time
export const GOODBYE = 'See you later.';
export const SIDES = { left: -12, right: 12 };   // base yaw, degrees, toward the side they went
const SOURCE = 'skill:ros-hello';

// room/presence says about once a second who is there; remember how long the desk was empty.
export class HelloNod {
  constructor(ros, log = console.log) { this.ros = ros; this.log = log; this.awayS = null; }

  async onPresence(presence) {
    if (!presence.someone) { this.awayS = presence.nobody_s ?? null; return; }
    const awayS = this.awayS;
    this.awayS = null;
    if (!(awayS && awayS >= AWAY_MIN_S && presence.by === 'face')) return;     // back, after a minute or more
    try {
      await this.ros.light('warm', 3, { seconds: 10, wait: false });             // a warm glow that gives the light back, and a small nod
      await this.ros.gesture('nod', { source: SOURCE, priority: 'skill' });
      this.log(`welcome back, after ${awayS} s away`);
    } catch (refused) {
      if (!(refused instanceof RosError)) throw refused;
      this.log(`no nod: ${refused.why ?? refused.message}`);                     // asleep, someone talking, private: said on purpose
    }
  }
}

// room/stood_up says someone left the desk, how long they sat and which way they went.
export class SeeYou {
  constructor(ros, { goodbyeEveryS = GOODBYE_EVERY_S, log = console.log } = {}) {
    this.ros = ros; this.goodbyeEveryS = goodbyeEveryS; this.log = log; this.saidAt = null;
  }

  async onStoodUp(left) {
    if ((left.sitting_s ?? 0) < SITTING_MIN_S) return;
    const now = performance.now() / 1000;
    if (this.saidAt !== null && now - this.saidAt < this.goodbyeEveryS) return;
    this.saidAt = now;
    // It turns their way as it says goodbye, a quiet one, begun within 8 s or not at all.
    const looking = this.lookTheirWay(SIDES[left.side] ?? 0);
    let said;
    try {
      said = await this.ros.call('voice/say', { text: GOODBYE, exact: true, quiet: true, expires_in_ms: 8000 });
    } catch (refused) {
      if (!(refused instanceof RosError)) throw refused;
      said = { outcome: 'not said', why: refused.why ?? refused.message };         // the voice did not answer, or is not there
    }
    this.log(GOODBYE, JSON.stringify(said));
    await looking;
  }

  // A look toward the side they went and a small nod up, as a skill's.
  async lookTheirWay(yaw) {
    const frames = [[0, 0, 0, 0, 0], [0, 0, yaw, 0, 0], [6, 0, yaw, 0, 0], [0, 0, yaw, 0, 0], [0, 0, 0, 0, 0]];
    try {
      await this.ros.move(frames, { stepMs: 800, name: 'ros-hello', source: SOURCE, priority: 'skill' });
    } catch (refused) {
      if (!(refused instanceof RosError)) throw refused;
      this.log(`no look: ${refused.why ?? refused.message}`);
    }
  }
}

// Listens on `ros` until `signal` (an AbortSignal) aborts, then lets go of both topics.
export async function run(ros, { signal, goodbyeEveryS = GOODBYE_EVERY_S, log = console.log } = {}) {
  const hello = new HelloNod(ros, log);
  const seeYou = new SeeYou(ros, { goodbyeEveryS, log });
  const subscriptions = [
    await ros.subscribe('room/presence', (presence) => hello.onPresence(presence)),
    await ros.subscribe('room/stood_up', (left) => seeYou.onStoodUp(left)),
  ];
  try {
    if (signal) await new Promise((resolve) => { if (signal.aborted) resolve(); else signal.addEventListener('abort', resolve, { once: true }); });
    else await new Promise(() => {});
  } finally {
    for (const subscription of subscriptions) await subscription.close();
  }
}

async function main() {
  const abort = new AbortController();
  process.on('SIGINT', () => abort.abort());                         // Ctrl-C: a quiet end
  const ros = await connect();
  try { await run(ros, { signal: abort.signal }); } finally { await ros.close(); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();

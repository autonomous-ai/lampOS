// Small and loaded with the page (not with the lazy head camera), so it hears the simulator's announcement of who
// holds the camera from the first message on, even while the renderer is still loading.
type Publish = (topic: string, message: unknown) => boolean;

/** The head camera's turn on the simulator's one camera (sim/camera). The simulator gives a turn to the tab that
    claims it and takes it back after 3 s without a frame, announcing the camera's source on sim/camera/source.
    So: claim only when a frame is ready to go; if our own turn lapsed (a slow first frame, a pause in rendering),
    claim again with the next frame; if another tab took the camera, let it keep it until it lets go or `reset`
    (the person switched this tab's camera on again, or the link reconnected). */
/** The start of every head camera claim's id. */
export const HEAD_ID = 'head:';

export class CameraTurn {
  private turn = '';
  private mine = new Set<string>();
  private yielded = false;
  private publish: Publish;
  private newId: () => string;

  // Ids start with HEAD_ID so any tab can tell the robot's own camera from someone's webcam: the simulator announces
  // every claim as 'webcam' with the claimer's id (cameraSource.ts labels it).
  constructor(publish: Publish, newId: () => string = () => HEAD_ID + (crypto.randomUUID?.() ?? Math.random().toString(36).slice(2) + Date.now().toString(36))) {
    this.publish = publish;
    this.newId = newId;
  }

  /** Whether another tab has the camera, so this one keeps quiet. */
  get away() { return this.yielded; }
  /** Whether a claim's id is one of this tab's head camera turns. */
  owns(id: string) { return this.mine.has(id); }
  get held() { return this.turn !== ''; }

  /** A frame is ready: claim the turn first if this tab doesn't hold it, then send. False if it wasn't sent. */
  frame(message: unknown) {
    if (this.yielded) return false;
    if (!this.turn) {
      // Known as ours before the claim goes out, however soon the simulator's announcement comes back.
      const id = this.newId();
      this.mine.add(id);
      this.turn = id;
      if (!this.publish('sim/camera', { on: true, id, source: 'head' })) { this.turn = ''; return false; }
    }
    return this.publish('camera/jpeg', message);
  }

  /** The simulator's announcement of who has the camera. */
  source(message: unknown) {
    const { id, source } = (message ?? {}) as { id?: string; source?: string };
    if (id && this.mine.has(id)) return;           // our own turn (or an older one of ours)
    // Any claim with someone else's id (a webcam, another tab's head camera, whatever the simulator names it) is
    // theirs; only an announcement with no id (test-card, off) means nobody holds the camera.
    if (id && source !== 'test-card' && source !== 'off') {
      this.turn = '';
      this.yielded = true;
    } else {                                        // idle: our turn lapsed (or the other tab let go)
      this.turn = '';                               // the next frame claims again
      this.yielded = false;
    }
  }

  /** This tab stops sending (camera off, Live, hidden, disconnected): give the turn back. */
  stop() {
    if (this.turn) this.publish('sim/camera', { on: false });
    this.turn = '';
  }

  /** The person asked for this tab's camera again, or a new connection: another tab's old claim no longer counts. */
  reset() { this.yielded = false; }
}

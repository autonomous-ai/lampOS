// The robot's own camera in a simulated room: a small picture rendered from its head, published on camera/jpeg
// through the simulator, so programs and vision skills see the room (and a person at the desk) as the robot would.
// Only the Live room uses this computer's webcam; there the head camera stays released.
import * as T from 'three';
import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js';

export const HEAD_FRAME = { width: 320, height: 240, everyMs: 500, fov: 66, quality: 0.72 } as const;

/** The JSON camera/jpeg message, as the robot's camera sends it (foxglove.CompressedImage). */
export function cameraMessage(data: string, now = Date.now()) {
  return { timestamp: { sec: Math.floor(now / 1000), nsec: (now % 1000) * 1e6 }, frame_id: 'head', data, format: 'jpeg' };
}

/** WebGL reads rows from the bottom up; a picture is written from the top down. */
export function flipRows(pixels: Uint8Array, width: number, height: number) {
  const out = new Uint8ClampedArray(new ArrayBuffer(pixels.length));
  const row = width * 4;
  for (let y = 0; y < height; y++) out.set(pixels.subarray(y * row, (y + 1) * row), (height - 1 - y) * row);
  return out;
}

const base64 = (bytes: Uint8Array) => {
  let text = '';
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
};

type Sender = (message: ReturnType<typeof cameraMessage>) => void;

/** Renders from `mount`, an object on the robot's head that looks out along its local +Y (as lamp-school's face
    does), at most every HEAD_FRAME.everyMs while running. The robot's own head is hidden from its camera. */
export class HeadCamera {
  readonly camera = new T.PerspectiveCamera(HEAD_FRAME.fov, HEAD_FRAME.width / HEAD_FRAME.height, 0.02, 12);
  private running = false;
  private busy = false;
  private last = 0;
  private hdr?: T.WebGLRenderTarget;
  private ldr?: T.WebGLRenderTarget;
  private output?: OutputPass;
  private pixels = new Uint8Array(HEAD_FRAME.width * HEAD_FRAME.height * 4);
  private canvas?: OffscreenCanvas;
  frames = 0;
  /** While true (another tab has the simulator's camera), no picture is drawn at all. */
  quiet?: () => boolean;
  private element?: HTMLCanvasElement;

  private send: Sender;

  constructor(send: Sender) {
    this.send = send;
    // Look along the mount's +Y with its +Z up in the picture.
    this.camera.rotation.set(Math.PI / 2, 0, Math.PI);
    this.camera.position.set(0, 0.012, 0);
  }

  get active() { return this.running; }

  attach(mount: T.Object3D | null | undefined) {
    if (mount && this.camera.parent !== mount) mount.add(this.camera);
  }

  /** Counts starts and stops: a picture finishing after a stop (or a stop and a new start) belongs to no one. */
  private run = 0;
  start() { this.running = true; this.last = 0; this.run++; }
  stop() { this.running = false; this.run++; }

  /** Call right after the room's own frame. Cheap when no picture is due. */
  render(renderer: T.WebGLRenderer, scene: T.Scene, now = performance.now()) {
    this.element = renderer.domElement;
    renderer.domElement.dataset.headCamera = !this.running ? 'off' : this.camera.parent ? 'on' : 'waiting';
    if (!this.running || this.busy || !this.camera.parent || now - this.last < HEAD_FRAME.everyMs || this.quiet?.()) return;
    // Never a picture of a room on its way out: none while another room loads (the office marks the canvas).
    const canvas = renderer.domElement;
    if (canvas.dataset.loading) return;
    const place = canvas.dataset.place;
    this.last = now;
    this.busy = true;
    const { width, height } = HEAD_FRAME;
    this.hdr ??= new T.WebGLRenderTarget(width, height, { type: T.HalfFloatType, samples: 4 });
    this.ldr ??= new T.WebGLRenderTarget(width, height);
    this.output ??= new OutputPass();
    const head = this.camera.parent.parent ?? this.camera.parent;
    const hidden: T.Object3D[] = [];
    head.traverse(node => {
      if (node.visible && (node instanceof T.Mesh || node instanceof T.Sprite || node instanceof T.Points)) {
        node.visible = false;
        hidden.push(node);
      }
    });
    const previous = renderer.getRenderTarget();
    const autoUpdate = renderer.shadowMap.autoUpdate;
    try {
      renderer.shadowMap.autoUpdate = false;  // the room's frame just drew this instant's shadows
      this.camera.updateMatrixWorld();
      renderer.setRenderTarget(this.hdr);
      renderer.render(scene, this.camera);
      // The room's tone mapping and exposure: a render target skips them, so OutputPass applies them here.
      this.output.render(renderer, this.ldr, this.hdr, 0, false);
    } finally {
      renderer.setRenderTarget(previous);
      renderer.shadowMap.autoUpdate = autoUpdate;
      for (const node of hidden) node.visible = true;
    }
    const run = this.run;
    void renderer.readRenderTargetPixelsAsync(this.ldr, 0, 0, width, height, this.pixels)
      .then(() => this.encode(() => !canvas.dataset.loading && canvas.dataset.place === place, run))
      .catch(error => console.warn('Head camera frame failed', error))
      .finally(() => { this.busy = false; });
  }

  /** `still` says whether the room the picture was drawn in is still the one shown, and `run` which start it
      belongs to. Every await comes first; the last check and the send happen together, so a stop or a room change
      during encoding always drops the picture. */
  private async encode(still: () => boolean = () => true, run = this.run) {
    const current = () => this.running && this.run === run && still();
    if (!current()) return;
    const { width, height, quality } = HEAD_FRAME;
    this.canvas ??= new OffscreenCanvas(width, height);
    this.canvas.getContext('2d')!.putImageData(new ImageData(flipRows(this.pixels, width, height), width, height), 0, 0);
    const blob = await this.canvas.convertToBlob({ type: 'image/jpeg', quality });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    if (!current()) return;
    this.send(cameraMessage(base64(bytes)));
    this.frames += 1;
    if (this.element) this.element.dataset.headFrames = String(this.frames);
  }

  dispose() {
    this.stop();
    this.camera.removeFromParent();
    this.hdr?.dispose();
    this.ldr?.dispose();
    this.output?.dispose();
  }
}

export { CameraTurn } from './cameraturn.ts';

// The stage by itself (stage-test.html), for looking at it and for a browser test to photograph. Not part of the page.
//
// What its address takes:
//   ?pose=up                  hold one of body.ts AIMS (center, desk, wall, left, right, up, down, user), or home
//   ?pose=40,29.8,27.1,-26,8  hold a pose: the five joints in body.ts JOINTS' order
//   ?skill=lamp:nod           play one of the lamp's own skills (skills.ts) as soon as the lamp is there
//   ?light=%23ff3d7a,pulse,1  with ?pose: the ring's colour, effect and speed while it is held
//   ?room=0,416,0,150         what the page's panels would cover: left, right, top, bottom, in px (drawn as dashed boxes)
//   ?quiet                    nothing written over the picture
// Keys, once it is up: 1 to 9 and 0 play the lamp's first ten skills, s stops, m switches the sound.
// For a test: window.lampTest has `ready` (a promise), `facts()` (what was measured of the model), `fps(seconds)`,
// `hold(pose)`, `play(id)` and the stage itself.

import { Vector3, type Object3D } from 'three';
import { AIMS, HOME, JOINTS, type Joint, type Pose } from './body.ts';
import { EFFECTS, type Effect, type LightKey } from './led.ts';
import type { Move } from './moves.ts';
import { lampsOwn } from './skills.ts';
import { LampStage } from './stage.ts';

const asked = new URLSearchParams(window.location.search);
const canvas = document.querySelector<HTMLCanvasElement>('#stage')!;
const says = document.querySelector<HTMLElement>('#says')!;
const lines: string[] = [];
const say = (line: string) => {
  lines.push(line);
  if (!asked.has('quiet')) says.textContent = lines.slice(-14).join('\n');
};

let playing: string | null = null;
const stage = new LampStage(canvas, {
  onPlaying: (id) => { playing = id; say(id ? `playing ${id}` : 'sitting'); },
  onError: (message) => say(`error: ${message}`),
});
type Inner = { bones: Partial<Record<Joint, { getWorldPosition: (v: Vector3) => Vector3 }>>; face: Object3D | null;
  lit: unknown[]; pose: Pose; fit: number; spot: { intensity: number } | null };
const inner = stage as unknown as Inner;

/** A move that is one pose, held for a long while: for looking at a pose. */
const still = (pose: Pose, light?: LightKey): Move => ({ fps: 30, frames: Array.from({ length: 30 * 120 }, () => [...pose]), light: light ? [light] : [{ t: 0, color: '#ffd9a8', effect: 'solid', speed: 1 }], sounds: [] });
const poseOf = (text: string): Pose | null => {
  if (text === 'home') return [...HOME];
  if (AIMS[text]) return [...AIMS[text]];
  const numbers = text.split(',').map(Number);
  return numbers.length === JOINTS.length && numbers.every(Number.isFinite) ? numbers : null;
};
const lightOf = (text: string | null): LightKey | undefined => {
  if (!text) return undefined;
  const [color, effect, speed] = text.split(',');
  return { t: 0, color, effect: EFFECTS.includes(effect as Effect) ? (effect as Effect) : 'solid', speed: Number(speed) || 1 };
};

const room = (asked.get('room') || '').split(',').map(Number);
if (room.length === 4 && room.every(Number.isFinite)) {
  const [left, right, top, bottom] = room;
  stage.setRoom({ left, right, top, bottom });
  const boxes = document.querySelector<HTMLElement>('#room')!;
  const box = (css: string) => { const one = document.createElement('i'); one.style.cssText = css; boxes.append(one); };
  if (left) box(`left:0;top:0;bottom:0;width:${left}px`);
  if (right) box(`right:0;top:0;bottom:0;width:${right}px`);
  if (top) box(`left:0;right:0;top:0;height:${top}px`);
  if (bottom) box(`left:0;right:0;bottom:0;height:${bottom}px`);
}

const where = (joint: Joint) => {
  const at = new Vector3();
  inner.bones[joint]?.getWorldPosition(at);
  return [at.x, at.y, at.z].map((value) => Math.round(value * 1000) / 1000);
};
const test = {
  stage,
  ready: stage.load().then(() => {
    const gl = canvas.getContext('webgl2');
    const name = gl?.getExtension('WEBGL_debug_renderer_info');
    say(`drawn by ${gl && name ? gl.getParameter(name.UNMASKED_RENDERER_WEBGL) : 'unknown'}`);
    say(`face at ${inner.face?.position.toArray().map((value) => Math.round(value * 1000)).join(', ')} mm in the head's frame, ${inner.lit.length} lit parts`);
    const pose = poseOf(asked.get('pose') || '');
    if (pose) void stage.play(still(pose, lightOf(asked.get('light'))), `pose ${asked.get('pose')}`);
    const skill = lampsOwn().find((one) => one.id === asked.get('skill'));
    if (skill) void stage.play(skill.move, skill.id);
    return true;
  }),
  /** What was found of the model, and where the head is now (m: x right, y up, z towards whoever looks). */
  facts: () => ({ face: inner.face?.position.y ?? null, lit: inner.lit.length, pose: inner.pose.map((value) => Math.round(value * 10) / 10), fit: inner.fit,
    base: where('base_yaw'), head: where('wrist_roll'), spot: inner.spot?.intensity ?? null, playing,
    // (the middle of the shade's face, and which way it looks)
    faceAt: inner.face ? inner.face.getWorldPosition(new Vector3()).toArray().map((value) => Math.round(value * 1000) / 1000) : null,
    looks: inner.face ? new Vector3(0, 1, 0).transformDirection(inner.face.matrixWorld).toArray().map((value) => Math.round(value * 1000) / 1000) : null }),
  /** Frames a second the page draws at, over this many seconds. */
  fps: (over = 3) => new Promise<number>((done) => {
    let frames = 0;
    const from = performance.now();
    const count = (now: number) => {
      frames += 1;
      if (now - from >= over * 1000) done(Math.round((frames / (now - from)) * 10000) / 10);
      else requestAnimationFrame(count);
    };
    requestAnimationFrame(count);
  }),
  hold: (pose: Pose, light?: LightKey) => { void stage.play(still(pose, light), 'held'); },
  play: (id: string) => {
    const skill = lampsOwn().find((one) => one.id === id);
    return skill ? stage.play(skill.move, skill.id) : Promise.resolve('stopped' as const);
  },
};
(window as unknown as { lampTest: typeof test }).lampTest = test;

let sound = true;
window.addEventListener('keydown', (event) => {
  const n = '1234567890'.indexOf(event.key);
  if (n >= 0) void test.play(lampsOwn()[n].id);
  else if (event.key === 's') stage.stop();
  else if (event.key === 'm') { sound = !sound; stage.setSound(sound); say(`sound ${sound ? 'on' : 'off'}`); }
});

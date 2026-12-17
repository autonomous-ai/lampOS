// The open office: the robot on a team desk, a felt divider behind it, a coding agent at work on
// the monitor, more of the team's desks beyond, and a wall of windows onto the city. Daylight from
// the windows is the key light; LED panels and a desk pendant fill. Metres, desk top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { runWatcher } from './runs.ts';
import { box, footprint, pack, part, place, release, surface } from './kit.ts';
import { FONT, MONO, canvasTexture, ceilingPanel, keyboard, monitor, mug, skyline, tiled } from './office-kit.ts';

const FLOOR = -0.73;
const CEILING = 2.0;

/** The coding agent's terminal on the robot's own desk. The cursor blinks; nothing scrolls. */
function agentScreen() {
  let cursor = true;
  const lines: [string, string][] = [
    ['#8ab4f8', '● coding agent · Move sign-in to the new auth service'],
    ['#9aa3ad', ''],
    ['#7ee2a8', '✓ POST /login         moved'],
    ['#7ee2a8', '✓ POST /logout        moved'],
    ['#7ee2a8', '✓ POST /refresh       moved'],
    ['#7ee2a8', '✓ GET  /session       moved'],
    ['#e9c46a', '… POST /password      next'],
    ['#9aa3ad', '· POST /verify        waiting'],
    ['#9aa3ad', ''],
    ['#cfd6dd', '$ pytest tests/session -q'],
    ['#cfd6dd', '..........................  41 passed'],
    ['#cfd6dd', '..............'],
  ];
  const texture = canvasTexture(1024, 576, () => {});
  let done = false;
  let notice: [string, string] | null = null;
  let docs: { source?: string; pages?: { title?: string; text?: string }[] } | null = null;
  const finished: [string, string][] = [
    ['#8ab4f8', '● coding agent · Move sign-in to the new auth service'],
    ['#9aa3ad', ''],
    ['#7ee2a8', '✓ POST /login         moved'],
    ['#7ee2a8', '✓ POST /logout        moved'],
    ['#7ee2a8', '✓ POST /refresh       moved'],
    ['#7ee2a8', '✓ GET  /session       moved'],
    ['#7ee2a8', '✓ POST /password      moved'],
    ['#7ee2a8', '✓ POST /verify        moved'],
    ['#9aa3ad', ''],
    ['#cfd6dd', '$ pytest -q'],
    ['#7ee2a8', '128 passed · pull request #231 ready for review'],
    ['#cfd6dd', ''],
  ];
  const draw = () => {
    const ctx = (texture.image as HTMLCanvasElement).getContext('2d')!;
    ctx.fillStyle = '#0f141b';
    ctx.fillRect(0, 0, 1024, 576);
    ctx.fillStyle = '#18202a';
    ctx.fillRect(0, 0, 1024, 40);
    for (const [i, c] of ['#ff6b6b', '#ffd166', '#06d6a0'].entries()) {
      ctx.fillStyle = c;
      ctx.beginPath();
      ctx.arc(26 + i * 24, 20, 7, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.font = `500 18px ${FONT}`;
    ctx.fillStyle = '#9aa3ad';
    ctx.fillText(docs ? 'Team handbook — wiki' : 'agent — sign-in-migration', 120, 26);
    ctx.font = `25px ${MONO}`;
    if (docs) {
      // The team handbook open in a document window, the pages the robot answers from.
      ctx.fillStyle = '#f7f5f0';
      ctx.fillRect(0, 40, 1024, 536);
      ctx.font = `700 34px ${FONT}`;
      ctx.fillStyle = '#2a2f36';
      ctx.fillText(docs.source ?? 'Handbook', 40, 100);
      let y = 150;
      for (const page of docs.pages ?? []) {
        ctx.font = `600 24px ${FONT}`;
        ctx.fillStyle = '#7d4a12';
        ctx.fillText(page.title ?? '', 40, y);
        y += 32;
        ctx.font = `400 21px ${FONT}`;
        ctx.fillStyle = '#3d434b';
        let line = '';
        for (const word of (page.text ?? '').split(' ')) {
          if (ctx.measureText(line + word).width > 930) { ctx.fillText(line, 40, y); y += 28; line = ''; }
          line += word + ' ';
        }
        ctx.fillText(line, 40, y);
        y += 44;
      }
    } else (done ? finished : lines).forEach(([colour, text], i) => {
      ctx.fillStyle = colour;
      ctx.fillText(text, 34, 92 + i * 38);
    });
    if (!docs) {
    ctx.fillStyle = '#18202a';
    ctx.fillRect(34, 520, 956, 14);
    ctx.fillStyle = '#8ab4f8';
    ctx.fillStyle = done ? '#7ee2a8' : '#8ab4f8';
    ctx.fillRect(34, 520, done ? 956 : 956 * 4 / 6, 14);
    if (cursor) {
      ctx.fillStyle = '#cfd6dd';
      ctx.fillRect(34 + 14 * 15.1, 92 + 11 * 38 - 22, 14, 28);
    }
    }
    if (notice) {
      // The camera crops the right side of the monitor when the panes are hidden.
      // Keep the notification on the left and bound long requests to the card.
      ctx.fillStyle = 'rgba(0,0,0,0.35)';
      ctx.beginPath();
      ctx.roundRect(40, 60, 460, 94, 14);
      ctx.fill();
      ctx.fillStyle = '#2a2f38';
      ctx.beginPath();
      ctx.roundRect(34, 54, 460, 94, 14);
      ctx.fill();
      ctx.fillStyle = '#ffb547';
      ctx.beginPath();
      ctx.arc(66, 86, 12, 0, Math.PI * 2);
      ctx.fill();
      ctx.font = `600 22px ${FONT}`;
      ctx.fillStyle = '#f4efe6';
      ctx.fillText(notice[0], 92, 93, 382);
      ctx.font = `400 20px ${FONT}`;
      ctx.fillStyle = '#c4bbad';
      ctx.fillText(notice[1], 66, 128, 408);
    }
    texture.needsUpdate = true;
  };
  draw();
  return {
    texture,
    blink(on: boolean) { if (on !== cursor) { cursor = on; draw(); } },
    finish(now: boolean) { if (now !== done) { done = now; draw(); } },
    notify(next: [string, string] | null) { notice = next; draw(); },
    handbook(next: typeof docs) { docs = next; draw(); },
  };
}

/** Code in an editor, for the neighbours' monitors. */
function editorScreen(seed: number) {
  return canvasTexture(512, 288, ctx => {
    ctx.fillStyle = seed % 2 ? '#1e1f24' : '#f6f7f9';
    ctx.fillRect(0, 0, 512, 288);
    ctx.fillStyle = seed % 2 ? '#2a2c33' : '#e6e8ec';
    ctx.fillRect(0, 0, 90, 288);
    const palette = seed % 2 ? ['#c792ea', '#82aaff', '#c3e88d', '#89ddff', '#a6accd'] : ['#7c4dff', '#1565c0', '#2e7d32', '#00838f', '#5f6368'];
    let s = seed * 97 + 13;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (let y = 16; y < 280; y += 16) {
      let x = 104 + Math.floor(rand() * 3) * 18;
      for (let k = 0; k < 4 && x < 490; k++) {
        const w = 20 + rand() * 90;
        ctx.fillStyle = palette[Math.floor(rand() * palette.length)];
        ctx.fillRect(x, y, w, 7);
        x += w + 8;
      }
    }
  });
}

/** A sprint board on the wall: columns of sticky notes. */
function sprintBoard() {
  return canvasTexture(1024, 640, ctx => {
    ctx.fillStyle = '#fbfbf8';
    ctx.fillRect(0, 0, 1024, 640);
    ctx.font = `600 34px ${FONT}`;
    ctx.fillStyle = '#2a2f36';
    ctx.fillText('Sprint 14 · Sign-in', 40, 58);
    const cols = ['To do', 'Doing', 'Review', 'Done'];
    const notes = ['#ffe28a', '#ffc6a5', '#b9e4c9', '#a8d8f0', '#e5c8f2'];
    cols.forEach((name, c) => {
      const x = 40 + c * 245;
      ctx.font = `600 24px ${FONT}`;
      ctx.fillStyle = '#59606b';
      ctx.fillText(name, x, 112);
      ctx.fillStyle = '#d7d9dc';
      ctx.fillRect(x, 124, 220, 3);
      for (let i = 0; i < 4 - (c === 1 ? 1 : 0); i++) {
        ctx.fillStyle = notes[(c * 3 + i) % notes.length];
        ctx.save();
        ctx.translate(x + 10 + (i % 2) * 104, 150 + Math.floor(i / 2) * 118);
        ctx.rotate(((c + i) % 3 - 1) * 0.03);
        ctx.fillRect(0, 0, 96, 96);
        ctx.fillStyle = 'rgba(40,40,40,0.55)';
        for (let l = 0; l < 3; l++) ctx.fillRect(10, 18 + l * 20, 60 + ((c + i + l) % 3) * 8, 5);
        ctx.restore();
      }
    });
  });
}

/** One bench desk: oak top, white steel frame, and an acoustic felt divider along its back. */
function benchDesk(parent: T.Object3D, oak: T.Material, steel: T.Material, felt: T.Material | null, x: number, z: number, turn = 0) {
  const desk = new T.Group();
  desk.position.set(x, 0, z);
  desk.rotation.y = turn;
  box(desk, oak, 1.56, 0.025, 0.76, 0, -0.0125, 0, 0.004);
  for (const dx of [-0.72, 0.72]) {
    box(desk, steel, 0.04, 0.03, 0.7, dx, -0.04, 0, 0.005);
    box(desk, steel, 0.04, 0.68, 0.04, dx, -0.39, -0.3, 0.006);
    box(desk, steel, 0.04, 0.68, 0.04, dx, -0.39, 0.3, 0.006);
    box(desk, steel, 0.04, 0.03, 0.72, dx, FLOOR + 0.015, 0, 0.005);
  }
  box(desk, steel, 1.44, 0.05, 0.03, 0, -0.06, -0.33, 0.004);
  if (felt) {
    box(desk, felt, 1.56, 0.42, 0.03, 0, 0.21, -0.395, 0.012);
    box(desk, steel, 0.02, 0.03, 0.06, -0.6, 0.01, -0.395);
    box(desk, steel, 0.02, 0.03, 0.06, 0.6, 0.01, -0.395);
  }
  parent.add(desk);
  return desk;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'open-office';
  const props = await pack(ctx, 'rooms/open-office.glb');
  // Clone the chair for the team before the robot's own chair takes the original.
  const chair = props.getObjectByName('modern_arm_chair_01_prop')!.clone();

  const oak = tiled('oak', [1.4, 0.7], { roughness: 0.5, normal: 0.35 });
  const carpet = tiled('carpet', [7, 5], { color: '#8f96a0', roughness: 0.95, normal: 0.9 });
  const plaster = tiled('plaster', [5, 2], { color: '#f2f1ee', roughness: 0.92, normal: 0.4 });
  const steel = surface('#f2f2f0', 0.42, 0.55);
  const felt = new T.MeshPhysicalMaterial({ color: '#6f8f7d', roughness: 1, sheen: 1, sheenColor: new T.Color('#a9c4b3'), sheenRoughness: 0.8 });
  const feltBlue = new T.MeshPhysicalMaterial({ color: '#4f6a8a', roughness: 1, sheen: 1, sheenColor: new T.Color('#9ab2cf'), sheenRoughness: 0.8 });

  // Shell: carpet, a white ceiling, the window wall behind the desks and a plain wall to the right.
  const floor = part(root, new T.PlaneGeometry(14, 10), carpet, 0, FLOOR, -1);
  floor.rotation.x = -Math.PI / 2;
  floor.castShadow = false;
  const ceiling = part(root, new T.PlaneGeometry(14, 10), surface('#f4f4f2', 0.95), 0, CEILING, -1);
  ceiling.rotation.x = Math.PI / 2;
  ceiling.castShadow = false;
  const back = -3.7;
  const view = new T.MeshBasicMaterial({ map: skyline(7), color: new T.Color(1.35, 1.38, 1.42) });
  const glass = part(root, new T.PlaneGeometry(12, CEILING - FLOOR - 0.3), view, 0, (CEILING + FLOOR) / 2 + 0.05, back - 0.05);
  glass.castShadow = glass.receiveShadow = false;
  const mullion = surface('#2b2e33', 0.4, 0.6);
  for (let x = -6; x <= 6; x += 1.5) box(root, mullion, 0.06, CEILING - FLOOR, 0.08, x, (CEILING + FLOOR) / 2, back);
  box(root, mullion, 12, 0.08, 0.1, 0, FLOOR + 0.08, back);
  box(root, mullion, 12, 0.12, 0.1, 0, CEILING - 0.1, back);
  box(root, plaster, 0.1, CEILING - FLOOR, 10, 5.6, (CEILING + FLOOR) / 2, -0.5).castShadow = false;
  box(root, plaster, 0.1, CEILING - FLOOR, 10, -5.6, (CEILING + FLOOR) / 2, -0.5).castShadow = false;
  const pillar = box(root, plaster, 0.5, CEILING - FLOOR, 0.5, 3.1, (CEILING + FLOOR) / 2, -2.6);
  pillar.castShadow = false;

  // The robot's own desk, with the coding agent's terminal on its monitor.
  benchDesk(root, oak, steel, felt, 0, 0);
  const terminal = agentScreen();
  const screen = monitor(root, terminal.texture, 0.22, -0.2, -0.16, 0.6, ctx.hdr ? 1.5 : 0.9);
  footprint(screen.group, 0.24, 0.24, true, 0.35);
  keyboard(root, 0.3, 0.1, -0.1);
  mug(root, 0.62, -0.02, '#2f4858');
  place(props, root, 'office_notepads', -0.08, 0, 0.2, 0.6, 0.35);
  place(props, root, 'potted_plant_04', 0.66, 0, -0.26, 0.9, 1.1);
  place(props, root, 'binder_notebook', 0.52, 0, 0.22, 0.9, -0.25);
  place(props, root, 'book_encyclopedia_set_01', -0.6, 0, -0.32, 0.55, 0);
  // The simulator's 'chair' spot: [0.5, 0.82] facing 194°, where its person sits.
  place(props, root, 'modern_arm_chair_01', 0.5, FLOOR, 0.82, 0.92, T.MathUtils.degToRad(194));

  // The team: the bench continues both ways, and a second row stands beyond the aisle. The gap behind
  // the divider is the simulator's 'across' spot, where visitors stop to talk over it, and the aisle
  // at z = -1.7 stays clear for people walking through.
  const seats: [number, number, number][] = [];
  const team: [number, number, number, boolean][] = [
    [-1.62, 0, 0, true], [1.62, 0, 0, true],
    [-1.62, -3.0, 0, true], [0, -3.0, 0, true], [1.62, -3.0, 0, true],
  ];
  team.forEach(([x, z, turn, divider], i) => {
    benchDesk(root, oak, steel, divider ? (i % 2 ? feltBlue : felt) : null, x, z, turn);
    const facing = turn ? -1 : 1;
    monitor(root, editorScreen(i), x + 0.18 * facing, z - 0.2 * facing, turn - 0.1 * facing, 0.6, ctx.hdr ? 1.2 : 0.8);
    keyboard(root, x + 0.18 * facing, z + 0.1 * facing, turn);
    if (i % 3 === 1) mug(root, x - 0.4 * facing, z + 0.05 * facing, ['#c44536', '#f1ede6', '#e9c46a'][i % 3]);
    seats.push([x + 0.2 * facing, z + 0.78 * facing, turn + Math.PI + (i % 2 ? 0.3 : -0.2)]);
  });
  for (const [x, z, turn] of seats) {
    const seat = chair.clone();
    seat.position.set(x, FLOOR, z);
    seat.rotation.y = turn;
    seat.scale.setScalar(0.92);
    root.add(seat);
  }

  // Plants, shelves, the coffee corner, the sprint board and a clock on the pillar.
  place(props, root, 'pachira_aquatica_01', -3.4, FLOOR, -3.1, 1.25, 0.6);
  place(props, root, 'potted_plant_02', 3.6, FLOOR, -1.1, 1.3, 2.2);
  place(props, root, 'steel_frame_shelves_03', 5.15, FLOOR, -2.6, 0.8, -Math.PI / 2);
  place(props, root, 'CoffeeCart_01', -4.6, FLOOR, -1.6, 0.9, Math.PI / 2);
  const board = new T.MeshPhysicalMaterial({ map: sprintBoard(), roughness: 0.35, clearcoat: 0.6 });
  const sprint = part(root, new T.PlaneGeometry(1.6, 1.0), board, 5.54, 0.75, -0.6);
  sprint.rotation.y = -Math.PI / 2;
  sprint.castShadow = false;
  box(root, surface('#c7c9cc', 0.3, 0.8), 0.03, 1.04, 1.64, 5.56, 0.75, -0.6);
  place(props, root, 'wall_clock', 3.1, 1.35, -2.34, 0.9, 0);
  const clock = props.getObjectByName('wall_clock_prop');
  if (clock) clock.rotation.x = Math.PI / 2;

  // Light: LED panels you can see, a pendant over the team desk, and fill from the ceiling.
  for (let x = -3; x <= 3; x += 2) for (const z of [-2.6, -0.6, 1.2]) ceilingPanel(root, x, CEILING - 0.005, z, 0.6, 1.2, ctx.hdr ? 3 : 1.6);
  const fills: T.PointLight[] = [];
  for (const [x, z] of [[-1.6, -0.2], [1.6, -0.2], [0, -2.3]]) {
    const fill = new T.PointLight('#fff4e6', ctx.hdr ? 2.4 : 1.6, 7, 1.6);
    fill.position.set(x, CEILING - 0.15, z);
    fills.push(fill);
    root.add(fill);
  }
  const bounce = new T.HemisphereLight('#eef2f8', '#6d6a66', ctx.hdr ? 0.35 : 0.6);
  root.add(bounce);

  let blinkAt = 0;
  const newRun = runWatcher();
  return {
    root,
    sky: '#cfdbe6',
    exposure: 1,
    environment: { url: 'rooms/open-office.hdr', intensity: 0.55, rotation: 1.2 },
    // Daylight from the window wall, behind the robot and to its left.
    sun: { color: '#e9f0ff', intensity: 9, position: [-1.9, 2.6, -4.6], target: [-0.2, 0, 0.1], angle: 0.42, penumbra: 0.85 },
    // The agent's terminal follows the moment's work/agent: progress while working, all done when finished.
    // A review request shows as a notification on it (work/review). A new simulator run (sim/stage) clears both.
    topics: ['work/agent', 'work/review', 'work/docs', 'sim/stage'],
    onTopic(topic, message) {
      const m = message as { state?: string; by?: string; title?: string; number?: number; run?: unknown; moment?: string };
      if (topic === 'work/agent') terminal.finish(m?.state === 'finished');
      if (topic === 'work/review' && m?.state === 'requested') {
        terminal.notify([`${m.by ?? 'Someone'} requested a review`, `#${m.number ?? ''} ${m.title ?? ''}`.trim()]);
      }
      if (topic === 'work/docs' && m) terminal.handbook(message as Parameters<typeof terminal.handbook>[0]);
      if (topic === 'sim/stage' && newRun(m)) {
        terminal.finish(false);
        terminal.notify(null);
        // The handbook stays open only for the moment that brings it.
        if (m?.moment !== 'ask-the-handbook') terminal.handbook(null);
      }
    },
    update(t) {
      if (t - blinkAt < 0.53) return;
      blinkAt = t;
      terminal.blink(Math.floor(t / 0.53) % 2 === 0);
    },
    quality(level) {
      for (const fill of fills) fill.visible = level !== 'low' || fill === fills[0];
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

// A home gym corner in the morning. The robot stands on a low oak console against the wall, beside a big mirror,
// and coaches whoever works out on the mat in front of it: dumbbells on a steel rack, a kettlebell and a foam roller on
// the rubber floor, a boombox and a water bottle on the console, the sun coming in from the window on the left.
// Metres, the console's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.73;
const BACK = -0.6;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// A green garden and a fence in the morning sun, soft through the glass.
function garden() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 512;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 512);
  sky.addColorStop(0, '#9fcbe8');
  sky.addColorStop(0.65, '#f7f3e3');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, 512);
  ctx.filter = 'blur(8px)';
  for (let i = 0; i < 16; i++) {
    ctx.fillStyle = ['#6f9f62', '#8bb874', '#55804f'][i % 3];
    ctx.beginPath();
    ctx.ellipse(i * 36, 300 + 40 * Math.sin(i * 1.3), 54, 100, 0, 0, 2 * Math.PI);
    ctx.fill();
  }
  ctx.fillStyle = '#c9b597';
  for (let x = 0; x < 512; x += 26) ctx.fillRect(x, 380, 20, 132);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// A hex dumbbell: two rubber heads on a knurled steel handle, lying along x.
function dumbbell(parent: T.Object3D, rubber: T.Material, steel: T.Material, x: number, y: number, z: number, size = 1, turn = 0) {
  const group = new T.Group();
  group.position.set(x, y, z);
  group.rotation.y = turn;
  group.scale.setScalar(size);
  const handle = part(group, new T.CylinderGeometry(0.016, 0.016, 0.16, 16), steel, 0, 0.055, 0);
  handle.rotation.z = Math.PI / 2;
  for (const s of [-1, 1]) {
    const head = part(group, new T.CylinderGeometry(0.055, 0.055, 0.07, 6), rubber, s * 0.115, 0.055, 0);
    head.rotation.z = Math.PI / 2;
    const cap = part(group, new T.CylinderGeometry(0.03, 0.03, 0.074, 24), steel, s * 0.115, 0.055, 0);
    cap.rotation.z = Math.PI / 2;
  }
  parent.add(group);
  return group;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'home-gym';
  const props = await pack(ctx, 'rooms/home-gym.glb');

  // Rubber tiles on the floor, white plaster walls, one terracotta wall to the right of the mirror.
  const rubberFloor = new T.MeshPhysicalMaterial({ map: texture('rooms/home-gym-floor.webp', [6, 6]), color: '#5b5a57', roughness: 0.85 });
  box(root, rubberFloor, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  const plaster = surface('#eeebe4', 0.95);
  box(root, plaster, 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  box(root, surface('#c8643f', 0.9), 1.5, 3.2, 0.03, 2.1, FLOOR + 1.6, BACK + 0.0).castShadow = false;
  box(root, plaster, 0.06, 4, 6, -2.2, FLOOR + 2, BACK + 3).castShadow = false;
  const glass = panel(root, garden(), 1.6, 1.7, -2.16, 0.45, 0.35, { glow: 1.25, roughness: 1 });
  glass.rotation.y = Math.PI / 2;
  const frame = surface('#f2f2f0', 0.5);
  for (const dz of [-0.8, 0, 0.8]) box(root, frame, 0.06, 1.76, 0.05, -2.15, 0.45, 0.35 + dz);
  box(root, frame, 0.07, 0.06, 1.7, -2.14, 0.45 - 0.88, 0.35);

  // The mirror: a tall sheet of silvered glass in a thin black frame, reflecting the room's light.
  const silver = new T.MeshPhysicalMaterial({ color: '#c9d6de', metalness: 1, roughness: 0.03, envMapIntensity: 1.6 });
  box(root, silver, 1.0, 1.9, 0.012, 0.8, FLOOR + 1.15 + 0.15, BACK + 0.012).castShadow = false;
  const black = surface('#1a1a1a', 0.4, 0.3);
  for (const [w, h, x, y] of [[1.04, 0.02, 0.8, FLOOR + 0.24], [1.04, 0.02, 0.8, FLOOR + 2.26], [0.02, 2.04, 0.29, FLOOR + 1.25], [0.02, 2.04, 1.31, FLOOR + 1.25]]) {
    box(root, black, w, h, 0.02, x, y, BACK + 0.02).castShadow = false;
  }

  // The low oak console the robot stands on.
  const oak = new T.MeshPhysicalMaterial({ map: texture('rooms/home-gym-top.webp', [2, 0.6]), roughness: 0.45, clearcoat: 0.35, clearcoatRoughness: 0.35 });
  box(root, oak, 1.9, 0.04, 0.56, -0.4, -0.02, -0.18, 0.008);
  const cabinet = new T.MeshPhysicalMaterial({ map: texture('rooms/home-gym-top.webp', [0.4, 1.2]), color: '#e2d6c6', roughness: 0.6 });
  box(root, cabinet, 1.84, -FLOOR - 0.12, 0.5, -0.4, (FLOOR - 0.04) / 2 + 0.04, -0.2);
  for (const x of [-1.29, 0.49]) for (const z of [-0.4, 0.02]) part(root, new T.CylinderGeometry(0.012, 0.01, 0.08, 10), black, x, FLOOR + 0.04, z);
  for (const x of [-0.85, 0.05]) box(root, surface('#b8aa98', 0.5, 0.2), 0.16, 0.012, 0.01, x, FLOOR / 2 + 0.05, 0.055, 0.004);

  // On the console: the boombox, a water bottle, a folded towel, a phone with a workout timer.
  const boombox = place(props, root, 'boombox', 0.0, 0, -0.32, 0.5, -0.2);
  if (boombox) footprint(boombox, 0.3, 0.12);
  const bottle = new T.Group();
  bottle.position.set(-0.78, 0, -0.34);
  const clear = new T.MeshPhysicalMaterial({ color: '#cfe9ff', roughness: 0.08, transmission: 0.85, thickness: 0.02, ior: 1.4 });
  part(bottle, new T.CylinderGeometry(0.035, 0.035, 0.2, 24), clear, 0, 0.1, 0);
  part(bottle, new T.CylinderGeometry(0.02, 0.02, 0.03, 16), surface('#2b6cb0', 0.4), 0, 0.215, 0);
  root.add(bottle);
  footprint(bottle, 0.07, 0.07, true);
  const towel = new T.MeshPhysicalMaterial({ color: '#2f6f73', roughness: 0.95, sheen: 1, sheenColor: new T.Color('#9fd3d0') });
  for (let i = 0; i < 3; i++) box(root, towel, 0.32, 0.025, 0.2, -1.0 + i * 0.004, 0.0125 + i * 0.025, -0.33, 0.012).rotation.y = 0.08;
  const phone = new T.Group();
  phone.position.set(-0.08, 0, 0.06);
  phone.rotation.y = 0.3;
  box(phone, surface('#111', 0.3, 0.3), 0.075, 0.008, 0.15, 0, 0.004, 0, 0.008);
  const timer = sign([
    { text: 'PLANK', size: 0.012, weight: 700, color: '#ffb871' },
    { text: '0:30', size: 0.03, weight: 300, color: '#ffffff' },
    { text: 'Squats  5 × 1', size: 0.009, color: '#c7d0da' },
  ], { width: 0.07, height: 0.14, background: '#16202b', padding: 0.008, radius: 0.006, align: 'center' });
  const screen = panel(phone, timer, 0.068, 0.142, 0, 0.0085, 0, { glow: 0.9, roughness: 0.2 });
  screen.rotation.x = -Math.PI / 2;
  root.add(phone);

  // The floor: a yoga mat in front of the console, the rack of dumbbells, a kettlebell, a foam roller.
  const mat = new T.MeshPhysicalMaterial({ color: '#3f6f8f', roughness: 0.92, sheen: 0.4, sheenColor: new T.Color('#9cc6e0') });
  // It lies to the side, along the line to the robot, so the room's camera and the robot's own both see you on it.
  const yoga = box(root, mat, 0.62, 0.006, 1.75, 0.9, FLOOR + 0.003, 1.4, 0.003);
  yoga.castShadow = false;
  yoga.rotation.y = (215 * Math.PI) / 180;
  const rubber = surface('#1e1f22', 0.75);
  const steel = surface('#c9ccd1', 0.28, 1);
  const rack = place(props, root, 'steel_frame_shelves_01', 1.55, FLOOR, -0.25, 1, 0);
  if (rack) {
    rack.scale.set(0.9, 0.55, 0.9);
    for (let i = 0; i < 3; i++) dumbbell(root, rubber, steel, 1.45 + (i - 1) * 0.0, FLOOR + 0.33 + i * 0.0, -0.32 + (i - 1) * 0.18, 0.8 + i * 0.12, Math.PI / 2);
  }
  dumbbell(root, rubber, steel, 0.3, 0, -0.02, 0.6, 0.25);
  dumbbell(root, rubber, steel, 0.33, 0, 0.1, 0.6, 0.15);
  dumbbell(root, rubber, steel, 0.25, FLOOR, 0.7, 1.1, 0.4);
  dumbbell(root, rubber, steel, 0.02, FLOOR, 0.86, 1.1, 0.5);
  const bell = new T.Group();
  bell.position.set(0.42, 0, -0.32);
  bell.scale.setScalar(0.85);
  const iron = new T.MeshPhysicalMaterial({ color: '#2a2b2e', roughness: 0.55, metalness: 0.6, clearcoat: 0.2 });
  part(bell, new T.SphereGeometry(0.11, 32, 24), iron, 0, 0.1, 0).scale.y = 0.95;
  const grip = part(bell, new T.TorusGeometry(0.075, 0.016, 12, 32, Math.PI), iron, 0, 0.19, 0);
  grip.scale.y = 1.1;
  part(bell, new T.CylinderGeometry(0.11, 0.1, 0.02, 32), surface('#d0603c', 0.6), 0, 0.012, 0);
  root.add(bell);
  footprint(bell, 0.2, 0.2, true);
  const roller = part(root, new T.CylinderGeometry(0.075, 0.075, 0.45, 32), surface('#e07b39', 0.8), -0.95, FLOOR + 0.075, 0.95);
  roller.rotation.set(0, 0.6, Math.PI / 2);
  place(props, root, 'wooden_stool_02', 1.15, FLOOR, 0.75, 0.9, 0.4);
  place(props, root, 'potted_plant_04', -1.75, FLOOR, -0.25, 1.1);

  // A hand-written plan taped to the wall.
  const plan = sign([
    { text: 'This week', size: 0.03, weight: 700, color: '#26211b', font: '"Comic Sans MS", "Marker Felt", cursive' },
    { text: 'Mon  squats  5 × 3', size: 0.02, color: '#3b332a', font: '"Marker Felt", cursive' },
    { text: 'Wed  plank  30 s', size: 0.02, color: '#3b332a', font: '"Marker Felt", cursive' },
    { text: 'Fri  both!  ✓', size: 0.02, color: '#c0392b', font: '"Marker Felt", cursive' },
  ], { width: 0.3, height: 0.22, background: '#fffdf4', padding: 0.022, radius: 0.004 });
  const note = panel(root, plan, 0.26, 0.19, -0.02, 0.33, BACK + 0.005, { roughness: 0.95 });
  note.rotation.z = 0.03;
  for (const [dx, dy] of [[-0.13, 0.1], [0.13, 0.1]]) box(root, surface('#e8d9a8', 0.8), 0.06, 0.02, 0.002, -0.02 + dx * 0.85, 0.33 + dy * 0.85, BACK + 0.008).rotation.z = 0.5;

  // Daylight bounces off the floor; a cool fill from the window keeps the mirror side lively.
  const bounce = new T.PointLight('#ffe7c4', ctx.hdr ? 0.9 : 0.5, 4, 2);
  bounce.position.set(-0.6, FLOOR + 0.6, 1.4);
  const fill = new T.DirectionalLight('#cfe3ff', 0.35);
  fill.position.set(-3, 1.5, 1.5);
  root.add(bounce, fill, fill.target);

  merge(root);
  return {
    root,
    sky: '#dfe7ec',
    exposure: 1.05,
    environment: { url: 'rooms/home-gym.hdr', intensity: 0.6, rotation: 1.2 },
    sun: { color: '#fff1dc', intensity: 18, position: [-4.2, 2.4, 1.2], target: [-0.2, -0.3, 0.2], angle: 0.3, penumbra: 0.45, panes: true },
    quality(level) {
      bounce.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

// A child's study desk by a sunny window in the afternoon. The robot stands at the back of the desk and helps with
// homework: an open maths workbook and a picture book lie in front of it, pencils in a cup, a stack of books, a
// globe and a rubber duck, drawings pinned to the wall, a bookshelf on the right and the child's chair at the front.
// Metres, the desk's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, fit, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.73;
const BACK = -0.52;

/** The problem on the open workbook page: the Maths hint moment's eyes/read sends the same text. */
export const PROBLEM = ['3.  Sam has 4 bags.', 'Each bag holds', '6 apples.', 'How many apples', 'does Sam have?'];
/** The picture book's page: the Reading buddy moment's lines. */
export const STORY = ['The little fox ran', 'up the hill.', 'It saw a big,', 'round moon.', 'The moon was', 'so enormous!'];

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// Trees and a blue afternoon sky.
function outside() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 512;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 512);
  sky.addColorStop(0, '#8ec3ea');
  sky.addColorStop(0.75, '#fdf5df');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, 512);
  ctx.filter = 'blur(9px)';
  for (let i = 0; i < 12; i++) {
    ctx.fillStyle = ['#79a86b', '#9cc27d', '#618f59'][i % 3];
    ctx.beginPath();
    ctx.ellipse(i * 48, 340 + 30 * Math.cos(i * 1.9), 70, 120, 0, 0, 2 * Math.PI);
    ctx.fill();
  }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// Blue seas with soft green and sand continents, for the globe.
function continents() {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 128;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#3f88c5';
  ctx.fillRect(0, 0, 256, 128);
  ctx.filter = 'blur(2px)';
  for (const [x, y, w, h, c] of [[40, 40, 30, 22, '#7dbb5a'], [60, 80, 16, 28, '#9cc77a'], [130, 38, 40, 18, '#c9b27a'],
    [140, 72, 18, 26, '#7dbb5a'], [200, 46, 34, 20, '#8dc06a'], [215, 92, 14, 10, '#c9b27a']] as const) {
    ctx.fillStyle = c;
    ctx.beginPath();
    ctx.ellipse(x, y, w, h, 0.3, 0, 2 * Math.PI);
    ctx.fill();
  }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// A child's crayon drawing: a sun, a house and a cat.
function drawing(seed: number) {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 192;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#fffdf6';
  ctx.fillRect(0, 0, 256, 192);
  ctx.lineWidth = 5;
  ctx.lineCap = 'round';
  ctx.strokeStyle = '#f2b632';
  ctx.beginPath();
  ctx.arc(40 + seed * 150, 42, 22, 0, 2 * Math.PI);
  ctx.stroke();
  for (let i = 0; i < 8; i++) {
    const a = (i * Math.PI) / 4;
    ctx.beginPath();
    ctx.moveTo(40 + seed * 150 + 28 * Math.cos(a), 42 + 28 * Math.sin(a));
    ctx.lineTo(40 + seed * 150 + 38 * Math.cos(a), 42 + 38 * Math.sin(a));
    ctx.stroke();
  }
  ctx.strokeStyle = seed ? '#3d7fc4' : '#d0453a';
  ctx.strokeRect(90 - seed * 50, 90, 80, 70);
  ctx.beginPath();
  ctx.moveTo(80 - seed * 50, 92);
  ctx.lineTo(130 - seed * 50, 50);
  ctx.lineTo(180 - seed * 50, 92);
  ctx.stroke();
  ctx.strokeStyle = '#5fa74e';
  ctx.beginPath();
  ctx.moveTo(0, 170);
  for (let x = 0; x <= 256; x += 16) ctx.lineTo(x, 166 + 6 * Math.sin(x / 9 + seed));
  ctx.stroke();
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// An open book or workbook: two pages on a cover, lying on the desk, text drawn on each page.
function book(parent: T.Object3D, left: T.Texture, right: T.Texture, cover: string, x: number, z: number, turn: number, w = 0.3, d = 0.21) {
  const group = new T.Group();
  group.position.set(x, 0, z);
  group.rotation.y = turn;
  box(group, surface(cover, 0.7), w + 0.012, 0.004, d + 0.01, 0, 0.002, 0, 0.002);
  for (const [s, map] of [[-1, left], [1, right]] as const) {
    const page = new T.Group();
    page.position.set(s * w / 4, 0.006, 0);
    page.rotation.z = -s * 0.035;
    box(page, surface('#f6f1e4', 0.92), w / 2 - 0.004, 0.006, d, 0, 0, 0);
    const face = panel(page, map, w / 2 - 0.012, d - 0.012, 0, 0.0032, 0, { roughness: 0.95 });
    face.rotation.x = -Math.PI / 2;
    face.castShadow = false;
    group.add(page);
  }
  parent.add(group);
  footprint(group, w, d);
  return group;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'study-desk';
  const props = await pack(ctx, 'rooms/study-desk.glb');

  // Oak planks on the floor, a soft yellow wall, a white window frame on the left.
  const floor = new T.MeshPhysicalMaterial({ map: texture('rooms/study-desk-floor.webp', [4, 4]), roughness: 0.55, clearcoat: 0.2 });
  box(root, floor, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  const wall = surface('#f5e8c6', 0.95);
  box(root, wall, 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  box(root, wall, 0.06, 4, 6, -1.9, FLOOR + 2, BACK + 3).castShadow = false;
  const glass = panel(root, outside(), 1.4, 1.3, -1.86, 0.55, 0.2, { glow: 1.25, roughness: 1 });
  glass.rotation.y = Math.PI / 2;
  const white = surface('#f7f6f2', 0.5);
  for (const dz of [-0.7, 0, 0.7]) box(root, white, 0.06, 1.36, 0.05, -1.85, 0.55, 0.2 + dz);
  for (const dy of [-0.66, 0.66]) box(root, white, 0.08, 0.05, 1.46, -1.85, 0.55 + dy, 0.2);

  // The desk: a pale oak top on white legs, with a drawer.
  const oak = new T.MeshPhysicalMaterial({ map: texture('rooms/study-desk-top.webp', [1.6, 0.6]), roughness: 0.42, clearcoat: 0.3, clearcoatRoughness: 0.3 });
  box(root, oak, 1.6, 0.032, 0.72, -0.15, -0.016, -0.12, 0.008);
  for (const x of [-0.9, 0.6]) for (const z of [-0.44, 0.2]) box(root, white, 0.045, -FLOOR - 0.032, 0.045, x, (FLOOR - 0.032) / 2, z, 0.006);
  box(root, white, 0.5, 0.09, 0.6, 0.33, -0.08, -0.13, 0.008);
  box(root, surface('#5f8fb8', 0.4), 0.1, 0.016, 0.012, 0.33, -0.08, 0.175, 0.005);

  // The open maths workbook in front of the robot and a picture book to its right.
  const lines = (title: string, items: string[], color: string) => sign([
    { text: title, size: 0.016, weight: 700, color },
    ...items.map(text => ({ text, size: 0.0105, color: '#2b2722' })),
  ], { width: 0.138, height: 0.198, background: '#fbf8ef', padding: 0.012 });
  book(root, lines('Multiplying', ['1.  2 × 5 = 10  ✓', '2.  3 × 3 = 9  ✓', '', PROBLEM[0]], '#3d6fb0'),
    lines('', [...PROBLEM.slice(1), '', 'Answer: ______'], '#3d6fb0'), '#3d6fb0', -0.05, 0.14, 0.18);
  const picture = drawing(1);
  const story = lines('The Little Fox', STORY, '#b5562a');
  book(root, picture, story, '#d27b3b', 0.34, -0.02, -0.28, 0.26, 0.19);

  // Pencils, books, the globe, the duck and a clock.
  place(props, root, 'stationery_supplies', -0.72, 0, 0.0, 0.85, 0.4);
  const books = place(props, root, 'book_encyclopedia_set_01', 0.42, 0, -0.38, 0.7, 0.1);
  if (books) footprint(books, 0.18, 0.16);
  fit(place(props, root, 'rubber_duck_toy', 0.6, 0, 0.06, 1, -0.9), 0.08);
  place(props, root, 'alarm_clock_01', 0.58, 0, -0.12, 0.6, -0.5);
  const globe = new T.Group();
  globe.position.set(-0.82, 0, -0.34);
  part(globe, new T.CylinderGeometry(0.05, 0.06, 0.015, 24), surface('#2c3e50', 0.4, 0.4), 0, 0.007, 0);
  part(globe, new T.CylinderGeometry(0.006, 0.006, 0.08, 8), surface('#c9a24e', 0.3, 1), 0, 0.05, 0);
  const sea = new T.MeshPhysicalMaterial({ color: '#3f88c5', roughness: 0.35, clearcoat: 0.6 });
  const earth = part(globe, new T.SphereGeometry(0.075, 32, 24), sea, 0, 0.16, 0);
  sea.map = continents();
  sea.color.set('#ffffff');
  const ring = part(globe, new T.TorusGeometry(0.084, 0.003, 8, 48, Math.PI * 1.2), surface('#c9a24e', 0.3, 1), 0, 0.16, 0);
  ring.rotation.set(0, Math.PI / 2, 0.4);
  earth.rotation.z = 0.41;
  root.add(globe);
  footprint(globe, 0.1, 0.1, true);

  // A cork board with drawings and a times table above the desk; a bookshelf on the right; the child's chair.
  const cork = new T.MeshPhysicalMaterial({ color: '#b98b5b', roughness: 0.98 });
  box(root, cork, 0.8, 0.42, 0.02, 0.2, 0.34, BACK + 0.01, 0.006).castShadow = false;
  panel(root, drawing(0), 0.22, 0.165, -0.04, 0.38, BACK + 0.024, { roughness: 0.95 }).rotation.z = -0.05;
  const table = sign([
    { text: 'Times tables', size: 0.022, weight: 700, color: '#2d5a8c' },
    ...[2, 3, 4, 5].map(n => ({ text: `${n} × 6 = ${n * 6}`, size: 0.017, color: '#33302a' })),
  ], { width: 0.2, height: 0.2, background: '#fffef8', padding: 0.016 });
  panel(root, table, 0.19, 0.19, 0.28, 0.34, BACK + 0.024, { roughness: 0.95 }).rotation.z = 0.04;
  const star = sign([{ text: '★ Great reading!', size: 0.03, weight: 700, color: '#c0392b' }], { width: 0.24, height: 0.07, background: '#fff3a8', padding: 0.014, radius: 0.006 });
  panel(root, star, 0.16, 0.046, 0.5, 0.45, BACK + 0.024, { roughness: 0.9 }).rotation.z = -0.06;
  for (const [x, y] of [[-0.04, 0.46], [0.28, 0.43], [0.5, 0.47]]) part(root, new T.SphereGeometry(0.008, 10, 8), surface('#d64545', 0.4), x, y, BACK + 0.03);
  place(props, root, 'wooden_bookshelf_worn', 1.35, FLOOR, -0.25, 0.85, 0);
  place(props, root, 'SchoolChair_01', 0.3, FLOOR, 0.62, 0.92, Math.PI + 0.35);
  place(props, root, 'potted_plant_01', -1.45, FLOOR, -0.1, 0.9);

  // The sun from the window lands on the desk; a warm bounce from the wall.
  const bounce = new T.PointLight('#ffe6b8', ctx.hdr ? 0.8 : 0.45, 3, 2);
  bounce.position.set(0.2, 0.6, 0.6);
  root.add(bounce);

  merge(root, [earth]);
  return {
    root,
    sky: '#f2ead6',
    exposure: 1.05,
    environment: { url: 'rooms/study-desk.hdr', intensity: 0.65, rotation: 0.8 },
    sun: { color: '#fff0d6', intensity: 17, position: [-3.8, 2.1, 0.9], target: [0, 0, 0], angle: 0.3, penumbra: 0.5, panes: true },
    update(t) {
      earth.rotation.y = 0.05 * t;
    },
    quality(level) {
      bounce.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

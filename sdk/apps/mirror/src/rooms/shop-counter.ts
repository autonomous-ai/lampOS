// A small electronics repair shop, seen from the customer's side of the counter. The robot stands on the counter
// by the till; shelves of things for sale and the repair board are behind it, daylight comes through the shop
// window on the left and two warm pendants hang over the counter. Metres, the counter's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, copy, footprint, merge, pack, panel, part, pendant, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.95;
/** The repair prices on the counter's chalkboard, as the moments' starter code knows them. */
export const REPAIRS = [['Screen · Pantalla', '$79'], ['Battery · Batería', '$49'], ['Check-up · Revisión', 'free']];
const BACK = -1.05;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// A street seen through the glass: shopfronts across the road, soft with distance.
function street() {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = 384;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 384);
  sky.addColorStop(0, '#a9cbe0');
  sky.addColorStop(0.6, '#f6efe2');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, 384);
  ctx.filter = 'blur(6px)';
  const fronts = ['#c9826b', '#e2d3b8', '#8fa7a0', '#d9b56f', '#b7b9c4'];
  for (let i = 0; i < 6; i++) {
    ctx.fillStyle = fronts[i % fronts.length];
    ctx.fillRect(i * 92 - 20, 70 + (i % 2) * 24, 96, 260);
    ctx.fillStyle = '#fff6dc';
    for (let j = 0; j < 6; j++) ctx.fillRect(i * 92 - 8 + (j % 2) * 40, 100 + (i % 2) * 24 + Math.floor(j / 2) * 52, 26, 30);
  }
  ctx.fillStyle = '#6d6a66';
  ctx.fillRect(0, 330, 512, 54);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// Pegboard: a painted board with a grid of holes.
function pegboard() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#c8a77c';
  ctx.fillRect(0, 0, 256, 256);
  ctx.fillStyle = '#5a4330';
  for (let x = 8; x < 256; x += 16) for (let y = 8; y < 256; y += 16) {
    ctx.beginPath();
    ctx.arc(x, y, 2.6, 0, 2 * Math.PI);
    ctx.fill();
  }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(4, 2);
  return map;
}

// A folded price card, standing on the counter and facing the customer.
function tag(parent: T.Object3D, price: string, what: string, x: number, z: number, turn = 0) {
  const map = sign([
    { text: price, size: 0.022, weight: 700, color: '#1d2a33' },
    { text: what, size: 0.0115, color: '#4b5a63' },
  ], { width: 0.075, height: 0.05, background: '#fbf7ee', padding: 0.006, radius: 0.003 });
  const card = new T.Group();
  card.position.set(x, 0, z);
  card.rotation.y = turn;
  const face = panel(card, map, 0.075, 0.05, 0, 0.024, 0.006);
  face.rotation.x = -0.28;
  const back = part(card, new T.PlaneGeometry(0.075, 0.05), surface('#efe8d8', 0.9), 0, 0.024, -0.006);
  back.rotation.x = Math.PI + 0.28;
  back.castShadow = false;
  parent.add(card);
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'shop-counter';
  const props = await pack(ctx, 'rooms/shop-counter.glb');

  // The room: a chequered floor, a deep teal back wall, a warm plaster side wall with the shop window.
  const floor = new T.MeshPhysicalMaterial({ map: texture('rooms/shop-counter-floor.webp', [6, 6]), roughness: 0.42, clearcoat: 0.3, clearcoatRoughness: 0.4 });
  box(root, floor, 9, 0.04, 9, 0, FLOOR - 0.02, 0).castShadow = false;
  const teal = surface('#2f5b5e', 0.85);
  box(root, teal, 9, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  const plaster = surface('#efe4d2', 0.9);
  const side = box(root, plaster, 0.06, 4, 6, -2.2, FLOOR + 2, BACK + 3);
  side.castShadow = false;
  // The shop window cut into the side wall, its glass showing the street.
  const glass = panel(root, street(), 1.9, 1.5, -2.165, 0.55, 0.15, { glow: 1.25, roughness: 1 });
  glass.rotation.y = Math.PI / 2;
  const frame = surface('#1f2a2c', 0.5, 0.4);
  for (const dz of [-0.95, 0, 0.95]) box(root, frame, 0.07, 1.56, 0.05, -2.15, 0.55, 0.15 + dz);
  for (const y of [-0.2, 1.3]) box(root, frame, 0.08, 0.06, 1.96, -2.15, y, 0.15);
  const open = sign([{ text: 'OPEN · ABIERTO', size: 0.07, weight: 800, color: '#fff1d6' }],
    { width: 0.7, height: 0.14, background: '#c2412d', padding: 0.035, align: 'center', radius: 0.02 });
  panel(root, open, 0.42, 0.084, -2.12, 0.95, -0.35, { glow: 1.6 }).rotation.y = Math.PI / 2;

  // The counter: dark planks on top, painted boards in front, a brass kick rail.
  const top = new T.MeshPhysicalMaterial({ map: texture('rooms/shop-counter-top.webp', [2, 0.7]), roughness: 0.38, clearcoat: 0.6, clearcoatRoughness: 0.25 });
  box(root, top, 2.3, 0.045, 0.74, 0.05, -0.0225, 0, 0.008);
  const body = surface('#24474a', 0.7);
  box(root, body, 2.2, -FLOOR - 0.05, 0.66, 0.05, (FLOOR - 0.05) / 2, -0.02);
  const boards = surface('#2b5357', 0.66);
  for (let i = 0; i < 18; i++) box(root, boards, 0.11, -FLOOR - 0.17, 0.012, -1.0 + i * 0.12, (FLOOR - 0.05) / 2 + 0.03, 0.315, 0.004);
  const brass = surface('#c79a4b', 0.28, 1);
  part(root, new T.CylinderGeometry(0.014, 0.014, 2.2, 16), brass, 0.05, FLOOR + 0.16, 0.42).rotation.z = Math.PI / 2;

  // Behind the counter, at the height a customer looks: shelves of things for sale on the left, the pegboard on the
  // right, the shop's name above.
  const shelf = surface('#7a5233', 0.55);
  for (const y of [0.13, 0.45]) {
    box(root, shelf, 1.45, 0.03, 0.24, -0.55, y, BACK + 0.12, 0.004);
    for (const x of [-1.2, 0.1]) box(root, surface('#2a2a2a', 0.4, 0.8), 0.02, 0.05, 0.2, x, y - 0.04, BACK + 0.1);
  }
  const peg = new T.MeshPhysicalMaterial({ map: pegboard(), roughness: 0.85 });
  box(root, peg, 1.0, 0.66, 0.02, 0.82, 0.33, BACK + 0.01).castShadow = false;
  const header = sign([
    { text: 'FIX & FIND', size: 0.12, weight: 800, color: '#ffd9a0' },
    { text: 'Repairs · Reparaciones', size: 0.055, weight: 500, color: '#f4efe6' },
  ], { width: 1.1, height: 0.3, padding: 0.03, align: 'center' });
  panel(root, header, 0.9, 0.245, -0.55, 0.74, BACK + 0.01, { glow: 1.4, transparent: true });
  copy(props, root, 'screwdrivers_02', 0.48, 0.3, BACK + 0.04, 1, 0)?.rotateX(Math.PI / 2);
  copy(props, root, 'magnifying_glass_01', 0.62, 0.18, BACK + 0.035, 1, 0);

  // Things for sale on the shelves, the till on the counter.
  place(props, root, 'boombox', -0.98, 0.145, BACK + 0.13, 0.5);
  copy(props, root, 'boombox', -0.5, 0.145, BACK + 0.13, 0.32, 0.3);
  copy(props, root, 'alarm_clock_01', -0.32, 0.145, BACK + 0.12, 1, -0.3);
  copy(props, root, 'Camera_01', -1.0, 0.465, BACK + 0.12, 0.9, 0.3);
  copy(props, root, 'portable_cassette_player', -0.72, 0.465, BACK + 0.12, 1.1, 0);
  place(props, root, 'alarm_clock_01', -0.5, 0.465, BACK + 0.12, 0.8, 0.4);
  copy(props, root, 'Camera_01', -0.2, 0.465, BACK + 0.12, 0.9, -0.4);
  const till = place(props, root, 'CashRegister_01', 0.7, 0, -0.08, 0.62, -0.4);
  if (till) footprint(till, 0.5, 0.5);
  // The bench end of the counter: a meter, screwdrivers and a loupe beside a phone mid-repair.
  const meter = place(props, root, 'retro_multimeter', -0.02, 0, -0.3, 0.55, 0.25);
  if (meter) footprint(meter, 0.17, 0.16);
  place(props, root, 'screwdrivers_02', -0.86, 0, 0.12, 1, 1.2);
  place(props, root, 'magnifying_glass_01', -0.95, 0, -0.12, 1, 0.4)?.rotateX(-Math.PI / 2 + 0.02);
  const phone = new T.Group();
  phone.position.set(-0.72, 0.004, 0.02);
  phone.rotation.y = 0.5;
  box(phone, surface('#121417', 0.25, 0.3), 0.075, 0.008, 0.155, 0, 0, 0, 0.006);
  const cracked = sign([{ text: '', size: 0.01 }], { width: 0.068, height: 0.146, background: '#2c3d52' });
  panel(phone, cracked, 0.066, 0.144, 0, 0.0045, 0, { glow: 0.5, roughness: 0.2 }).rotation.x = -Math.PI / 2;
  root.add(phone);
  const mat = box(root, surface('#2d6b4f', 0.9), 0.34, 0.003, 0.26, -0.8, 0.0015, 0.0);
  mat.castShadow = false;
  // Things for sale at the front with their price cards: what a customer asks about.
  place(props, root, 'portable_cassette_player', 0.2, 0, 0.1, 1.0, -0.25);
  tag(root, '$39', 'Cassette player', 0.3, 0.2, -0.15);
  place(props, root, 'Camera_01', -0.12, 0, 0.08, 0.8, 0.35);
  tag(root, '$129', 'Film camera', 0.0, 0.2, 0.05);
  // The repair prices on a little chalkboard by the till, in both languages, facing the customer.
  const chalk = document.createElement('canvas');
  chalk.width = 420;
  chalk.height = 300;
  const c = chalk.getContext('2d')!;
  c.fillStyle = '#1f2725';
  c.fillRect(0, 0, 420, 300);
  c.fillStyle = '#f7f2e6';
  c.font = '700 30px Inter, "Helvetica Neue", Arial, sans-serif';
  c.fillText('Repairs · Reparaciones', 22, 48);
  REPAIRS.forEach(([what, price], i) => {
    c.font = '500 26px Inter, "Helvetica Neue", Arial, sans-serif';
    c.fillStyle = '#e9e4d8';
    c.fillText(what, 22, 112 + i * 62);
    c.font = '700 28px Inter, "Helvetica Neue", Arial, sans-serif';
    c.fillStyle = '#ffd28a';
    c.textAlign = 'right';
    c.fillText(price, 398, 112 + i * 62);
    c.textAlign = 'left';
  });
  const board = new T.CanvasTexture(chalk);
  board.colorSpace = T.SRGBColorSpace;
  const easel = new T.Group();
  easel.position.set(0.3, 0, -0.3);
  easel.rotation.y = -0.25;
  const wood = surface('#8a5a35', 0.6);
  const face = new T.Group();
  face.position.set(0, 0.15, 0);
  face.rotation.x = -0.18;
  box(face, wood, 0.31, 0.23, 0.012, 0, 0, 0, 0.004);
  panel(face, board, 0.28, 0.2, 0, 0, 0.007, { roughness: 0.9, glow: 0.12 });
  easel.add(face);
  const leg = box(easel, wood, 0.015, 0.29, 0.015, 0, 0.13, -0.09);
  leg.rotation.x = 0.35;
  root.add(easel);
  footprint(easel, 0.3, 0.16);
  const bell = new T.Group();
  bell.position.set(0.4, 0, 0.0);
  part(bell, new T.CylinderGeometry(0.035, 0.04, 0.008, 32), surface('#1b1b1b', 0.4), 0, 0.004, 0);
  part(bell, new T.SphereGeometry(0.032, 32, 16, 0, Math.PI * 2, 0, Math.PI / 2), brass, 0, 0.008, 0);
  root.add(bell);

  // Two pendants over the counter whose warm bulbs really light the top.
  const shades: T.Object3D[] = [];
  const lights: T.PointLight[] = [];
  for (const x of [-0.25, 0.75]) {
    const { group, light } = pendant(root, x, 0.66, -0.05, { shade: '#24474a', power: ctx.hdr ? 1.6 : 0.9 });
    shades.push(group);
    lights.push(light);
  }
  // A cool fill from the street, so the teal wall keeps its colour in shade.
  const fill = new T.DirectionalLight('#d6e6f2', 0.35);
  fill.position.set(-3, 1.5, 0.5);
  root.add(fill, fill.target);

  merge(root, shades);
  return {
    root,
    sky: '#cfe0ea',
    exposure: 1,
    environment: { url: 'rooms/shop-counter.hdr', intensity: 0.5, rotation: 1.2 },
    sun: { color: '#fff0da', intensity: 26, position: [-3.6, 2.0, 0.6], target: [0.1, 0, -0.35], angle: 0.3, penumbra: 0.35, panes: true },
    update(t) {
      // The pendants hang still but for a breath of air from the door.
      shades.forEach((shade, i) => { shade.rotation.z = 0.012 * Math.sin(0.7 * t + i * 1.7); });
    },
    quality(level) {
      for (const light of lights) light.visible = level !== 'low' || light === lights[0];
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

// A practice corner at home in the evening. The robot stands on the desk beside a keyboard and a ticking metronome;
// a guitar hangs on a wall of felt panels, records lean on the shelf and string lights glow above. The instruments are
// built here in code, so the pack stays light. Metres, the desk's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.75;
const BACK = -0.95;
/** The metronome's tempo, the same as the moments' starter code. */
export const BPM = 90;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// An acoustic guitar, facing +z, its body's centre at the origin and the neck up +y.
function guitar() {
  const group = new T.Group();
  const outline = new T.Shape();
  outline.moveTo(0, -0.24);
  outline.bezierCurveTo(0.2, -0.24, 0.21, -0.05, 0.13, 0.01);
  outline.bezierCurveTo(0.09, 0.04, 0.16, 0.13, 0.1, 0.2);
  outline.bezierCurveTo(0.06, 0.25, 0.02, 0.24, 0, 0.24);
  outline.bezierCurveTo(-0.02, 0.24, -0.06, 0.25, -0.1, 0.2);
  outline.bezierCurveTo(-0.16, 0.13, -0.09, 0.04, -0.13, 0.01);
  outline.bezierCurveTo(-0.21, -0.05, -0.2, -0.24, 0, -0.24);
  const body = new T.ExtrudeGeometry(outline, { depth: 0.07, bevelEnabled: true, bevelSize: 0.006, bevelThickness: 0.006, bevelSegments: 3, curveSegments: 32 });
  body.translate(0, 0, -0.035);
  // A sunburst top: amber in the middle, dark at the rim.
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  const ctx = canvas.getContext('2d')!;
  const burst = ctx.createRadialGradient(128, 140, 20, 128, 140, 150);
  burst.addColorStop(0, '#f0b45c');
  burst.addColorStop(0.55, '#c8742b');
  burst.addColorStop(1, '#3a1a0c');
  ctx.fillStyle = burst;
  ctx.fillRect(0, 0, 256, 256);
  const top = new T.CanvasTexture(canvas);
  top.colorSpace = T.SRGBColorSpace;
  // The extrusion's caps take UVs in metres: map the 0.42 m body onto the picture.
  top.repeat.set(1 / 0.44, 1 / 0.5);
  top.offset.set(0.5, 0.48);
  part(group, body, new T.MeshPhysicalMaterial({ map: top, roughness: 0.3, clearcoat: 1, clearcoatRoughness: 0.08 }), 0, 0, 0);
  const dark = surface('#16100c', 0.35);
  part(group, new T.CircleGeometry(0.045, 40), dark, 0, 0.08, 0.042);
  part(group, new T.RingGeometry(0.047, 0.054, 40), surface('#e9dcc2', 0.4), 0, 0.08, 0.0425);
  box(group, dark, 0.11, 0.022, 0.01, 0, -0.12, 0.043, 0.004);
  // Neck, fretboard, headstock and six strings.
  const neck = surface('#6b3f1f', 0.45);
  box(group, neck, 0.05, 0.46, 0.028, 0, 0.45, 0.012, 0.006);
  box(group, surface('#2a1a12', 0.5), 0.046, 0.44, 0.008, 0, 0.45, 0.03, 0.002);
  for (let i = 1; i < 14; i++) box(group, surface('#c9c2b6', 0.3, 1), 0.046, 0.002, 0.003, 0, 0.24 + i * 0.028 * (1 - i * 0.02), 0.035);
  box(group, neck, 0.075, 0.13, 0.02, 0, 0.73, 0.008, 0.008);
  const chrome = surface('#d8d8d8', 0.25, 1);
  for (let i = 0; i < 6; i++) {
    const x = (i % 3 - 1) * 0.022, y = 0.69 + Math.floor(i / 3) * 0.05;
    part(group, new T.CylinderGeometry(0.006, 0.006, 0.02, 10), chrome, x < 0 ? -0.045 : x > 0 ? 0.045 : (i < 3 ? -0.045 : 0.045), y, 0.008).rotation.z = Math.PI / 2;
  }
  for (let i = 0; i < 6; i++) {
    const string = part(group, new T.CylinderGeometry(0.0008, 0.0008, 0.88, 4), chrome, -0.016 + i * 0.0064, 0.29, 0.046);
    string.castShadow = false;
  }
  return group;
}

// A 61-key keyboard, its keys along x, the player on the +z side.
function keyboard() {
  const group = new T.Group();
  box(group, surface('#1c1d21', 0.4, 0.2), 0.94, 0.06, 0.28, 0, 0.03, 0, 0.012);
  box(group, surface('#2a2c31', 0.3, 0.3), 0.94, 0.012, 0.07, 0, 0.066, -0.1, 0.004);
  const ivory = surface('#f4f1ea', 0.35);
  const ebony = surface('#111214', 0.3);
  const whites = 36, width = 0.86 / whites;
  for (let i = 0; i < whites; i++) box(group, ivory, width * 0.94, 0.014, 0.15, -0.43 + width * (i + 0.5), 0.066, 0.05, 0.002);
  for (let i = 0; i < whites - 1; i++) {
    if ([2, 6].includes(i % 7)) continue;
    box(group, ebony, width * 0.58, 0.016, 0.09, -0.43 + width * (i + 1), 0.078, 0.02, 0.002);
  }
  const lights = sign([{ text: '♪  90 BPM', size: 0.02, weight: 700, color: '#9be7ff' }],
    { width: 0.12, height: 0.035, background: '#0d1418', padding: 0.008 });
  panel(group, lights, 0.12, 0.035, 0.2, 0.073, -0.1, { glow: 1.4, roughness: 0.2 }).rotation.x = -Math.PI / 2;
  return group;
}

// A wooden metronome whose arm swings at the moments' tempo.
function metronome() {
  const group = new T.Group();
  const wood = surface('#7a3f1d', 0.35);
  const body = part(group, new T.CylinderGeometry(0.02, 0.055, 0.2, 4, 1), wood, 0, 0.1, 0);
  body.rotation.y = Math.PI / 4;
  const face = sign([{ text: 'ALLEGRO', size: 0.012, weight: 700, color: '#f6e6c8' }], { width: 0.06, height: 0.11, background: '#e9d7b0', padding: 0.02, align: 'center' });
  const front = panel(group, face, 0.045, 0.13, 0, 0.09, 0.033, { roughness: 0.6 });
  front.rotation.x = -0.18;
  const arm = new T.Group();
  arm.position.set(0, 0.035, 0.045);
  const rod = part(arm, new T.CylinderGeometry(0.0018, 0.0018, 0.17, 6), surface('#d8d8d8', 0.25, 1), 0, 0.085, 0);
  rod.castShadow = false;
  box(arm, surface('#c79a4b', 0.3, 1), 0.016, 0.012, 0.008, 0, 0.12, 0, 0.002);
  group.add(arm);
  return { group, arm };
}

// A record sleeve with a simple cover of rings and bands.
function sleeve(i: number) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext('2d')!;
  const palette = ['#e4572e', '#29335c', '#f3a712', '#a8c686', '#669bbc', '#c06c84', '#f2e2d2', '#355070'];
  ctx.fillStyle = palette[i % palette.length];
  ctx.fillRect(0, 0, 128, 128);
  ctx.fillStyle = palette[(i * 3 + 2) % palette.length];
  if (i % 3 === 0) { ctx.beginPath(); ctx.arc(64, 64, 34 + (i % 4) * 6, 0, 2 * Math.PI); ctx.fill(); }
  else if (i % 3 === 1) for (let b = 0; b < 5; b++) ctx.fillRect(0, 12 + b * 24, 128, 9);
  else { ctx.beginPath(); ctx.moveTo(0, 128); ctx.lineTo(64, 20 + i * 3); ctx.lineTo(128, 128); ctx.fill(); }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return new T.MeshPhysicalMaterial({ map, roughness: 0.55 });
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'music-corner';
  const props = await pack(ctx, 'rooms/music-corner.glb');

  // Oak floor, a deep blue wall, felt panels in three colours.
  const oak = new T.MeshPhysicalMaterial({ map: texture('rooms/music-corner-floor.webp', [5, 5]), roughness: 0.5 });
  box(root, oak, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  box(root, surface('#283046', 0.9), 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  box(root, surface('#d9cfc2', 0.92), 0.06, 4, 6, -2.3, FLOOR + 2, BACK + 3).castShadow = false;
  const felts = ['#3b4a6b', '#c7624b', '#d9a441'].map(color => surface(color, 0.98));
  const hex = new T.CylinderGeometry(0.066, 0.066, 0.035, 6);
  hex.rotateX(Math.PI / 2);
  for (let row = 0; row < 5; row++) for (let col = 0; col < 9; col++) {
    const x = -0.2 + col * 0.135 + (row % 2) * 0.0675, y = 0.06 + row * 0.117;
    const tile = new T.Mesh(hex, felts[(row * 7 + col * 3) % 5 < 3 ? 0 : (row + col) % 2 + 1]);
    tile.position.set(x, y, BACK + 0.018);
    tile.rotation.z = Math.PI / 6;
    tile.receiveShadow = true;
    root.add(tile);
  }

  // The guitar on its wall hanger, left of the panels.
  const axe = guitar();
  axe.position.set(-0.95, 0.12, BACK + 0.09);
  axe.rotation.z = 0.04;
  root.add(axe);
  box(root, surface('#1b1b1b', 0.4, 0.5), 0.06, 0.02, 0.06, -0.95, 0.88, BACK + 0.03, 0.004);

  // The record shelf on the right, sleeves leaning on it.
  const shelf = surface('#6b4528', 0.55);
  box(root, shelf, 0.9, 0.025, 0.2, 0.95, 0.06, BACK + 0.1, 0.004);
  for (let i = 0; i < 14; i++) {
    const record = box(root, sleeve(i), 0.004, 0.31, 0.31, 0.56 + i * 0.03, 0.23, BACK + 0.12);
    record.rotation.z = -0.12 + (i % 4) * 0.02;
  }

  // String lights in a loose curve above it all.
  const bulbs: T.Mesh[] = [];
  const glow = new T.MeshBasicMaterial({ color: new T.Color('#ffcf8a').multiplyScalar(ctx.hdr ? 6 : 2.5) });
  for (let i = 0; i <= 28; i++) {
    const u = i / 28;
    const bulb = part(root, new T.SphereGeometry(0.011, 10, 8), glow, -1.6 + u * 2.6, 0.6 - 0.1 * Math.sin(Math.PI * u), BACK + 0.07);
    bulb.castShadow = false;
    bulbs.push(bulb);
  }
  const neon = sign([{ text: 'practice', size: 0.1, weight: 700, color: '#ff9ec0', font: '"Brush Script MT", "Segoe Script", cursive' }],
    { width: 0.42, height: 0.14, padding: 0.015, align: 'center' });
  const sign_ = panel(root, neon, 0.48, 0.16, -0.5, 0.3, BACK + 0.04, { glow: 3.5, transparent: true });
  const pink = new T.PointLight('#ff7aa8', ctx.hdr ? 0.5 : 0.3, 1.2, 2);
  pink.position.set(-0.5, 0.3, BACK + 0.2);
  root.add(pink);

  // The desk: walnut on a black frame.
  const walnut = new T.MeshPhysicalMaterial({ map: texture('rooms/music-corner-top.webp', [2, 0.6]), color: '#a0714f', roughness: 0.4, clearcoat: 0.5 });
  box(root, walnut, 2.0, 0.04, 0.74, 0, -0.02, 0, 0.008);
  const frame = surface('#181818', 0.4, 0.6);
  for (const x of [-0.95, 0.95]) for (const z of [-0.33, 0.33]) box(root, frame, 0.035, -FLOOR - 0.04, 0.035, x, (FLOOR - 0.04) / 2, z);

  // On the desk: the keyboard with its sheet music, the metronome, headphones, books, the tape player and a plant.
  const keys = keyboard();
  keys.position.set(0.5, 0, -0.02);
  keys.scale.setScalar(0.85);
  keys.rotation.y = -0.12;
  root.add(keys);
  footprint(keys, 0.95, 0.3);
  const staves = document.createElement('canvas');
  staves.width = 256;
  staves.height = 340;
  const sc = staves.getContext('2d')!;
  sc.fillStyle = '#fbf8f0';
  sc.fillRect(0, 0, 256, 340);
  sc.strokeStyle = '#3a3a3a';
  sc.fillStyle = '#2a2a2a';
  for (let staff = 0; staff < 6; staff++) {
    for (let line = 0; line < 5; line++) { sc.beginPath(); sc.moveTo(16, 40 + staff * 50 + line * 5); sc.lineTo(240, 40 + staff * 50 + line * 5); sc.stroke(); }
    for (let n = 0; n < 9; n++) { sc.beginPath(); sc.ellipse(34 + n * 23, 44 + staff * 50 + ((n * 5 + staff) % 7) * 2.5, 4, 3, -0.4, 0, 2 * Math.PI); sc.fill(); }
  }
  sc.font = '600 15px Georgia, serif';
  sc.fillText('Étude in A minor', 60, 22);
  const music = new T.CanvasTexture(staves);
  music.colorSpace = T.SRGBColorSpace;
  const sheet = panel(keys, music, 0.16, 0.21, -0.05, 0.175, -0.115, { roughness: 0.9 });
  sheet.rotation.x = -0.22;
  const beat = metronome();
  beat.group.position.set(-0.08, 0, -0.18);
  beat.group.rotation.y = 0.2;
  root.add(beat.group);
  footprint(beat.group, 0.1, 0.1);
  const phones = new T.Group();
  phones.position.set(-0.78, 0.03, 0.12);
  phones.rotation.set(-Math.PI / 2 + 0.15, 0, 0.6);
  const black = surface('#202226', 0.35);
  part(phones, new T.TorusGeometry(0.085, 0.009, 10, 40, Math.PI), black, 0, 0, 0);
  for (const x of [-0.085, 0.085]) {
    const cup = part(phones, new T.CylinderGeometry(0.038, 0.038, 0.03, 28), black, x, 0, 0);
    cup.rotation.z = Math.PI / 2;
    part(phones, new T.CylinderGeometry(0.03, 0.03, 0.032, 28), surface('#c46a3b', 0.9), x, 0, 0).rotation.z = Math.PI / 2;
  }
  root.add(phones);
  footprint(phones, 0.2, 0.1, true, 0.3);
  place(props, root, 'book_encyclopedia_set_01', -0.72, 0, -0.2, 0.9, 0.15);
  place(props, root, 'portable_cassette_player', -0.55, 0, 0.18, 1, 0.5);
  place(props, root, 'potted_plant_02', -0.88, 0, -0.18, 0.36, 0.3);

  // The player's stool at the keyboard (the scene's chair spot), its seat at a chair's height.
  const stool = new T.Group();
  stool.position.set(0.45, FLOOR, 0.72);
  part(stool, new T.CylinderGeometry(0.17, 0.16, 0.05, 32), walnut, 0, 0.425, 0);
  for (let i = 0; i < 4; i++) {
    const a = i * Math.PI / 2 + Math.PI / 4;
    const leg = part(stool, new T.CylinderGeometry(0.014, 0.012, 0.42, 10), frame, Math.cos(a) * 0.1, 0.2, Math.sin(a) * 0.1);
    leg.rotation.set(Math.sin(a) * 0.12, 0, -Math.cos(a) * 0.12);
  }
  root.add(stool);

  // A warm lamp in the corner of the room stands in for the sun; the string lights fill the shadows.
  const fill = new T.PointLight('#ffc98a', ctx.hdr ? 0.9 : 0.5, 3, 2);
  fill.position.set(-0.2, 0.75, BACK + 0.35);
  root.add(fill);

  merge(root, [beat.arm, ...bulbs]);
  return {
    root,
    sky: '#141824',
    exposure: 0.95,
    environment: { url: 'rooms/music-corner.hdr', intensity: 0.3, rotation: 0.8 },
    sun: { color: '#ffd2a1', intensity: 9, position: [1.6, 2.4, 1.6], target: [-0.1, 0, -0.2], angle: 0.4, penumbra: 0.65 },
    update(t) {
      // The arm ticks at the tempo, slowing at each end as a pendulum does.
      beat.arm.rotation.z = 0.42 * Math.sin(Math.PI * t * BPM / 60);
      // The string lights shimmer a little, each on its own.
      bulbs.forEach((bulb, i) => bulb.scale.setScalar(0.9 + 0.12 * Math.sin(t * 1.3 + i * 2.4)));
      (sign_.material as T.MeshPhysicalMaterial).emissiveIntensity = 3.4 + 0.25 * Math.sin(t * 9) * Math.sin(t * 0.7);
    },
    quality(level) {
      pink.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

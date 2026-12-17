// The bedside table at night: the robot on a nightstand beside an upholstered bed, a moonlit window
// with curtains, a print of the night sky and a rug. Moonlight is the key light and the robot's ring
// is the warmest light in the room. Metres, nightstand top at y = 0, floor at -0.70.
import * as T from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, pack, part, place, release, surface } from './kit.ts';
import { canvasTexture, seeThrough, tiled } from './office-kit.ts';

const FLOOR = -0.7;
const CEILING = 1.9;
const WALL = -0.36;
const BED = { x: 0.88, w: 1.7, z0: WALL + 0.03, length: 2.1 };

/** The night outside: deep blue sky, a moon, stars and a few lit windows far away. */
function night() {
  return canvasTexture(768, 1024, ctx => {
    const sky = ctx.createLinearGradient(0, 0, 0, 1024);
    sky.addColorStop(0, '#0b1430');
    sky.addColorStop(0.7, '#1c2a52');
    sky.addColorStop(1, '#2b3560');
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 768, 1024);
    let s = 3;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (let i = 0; i < 160; i++) {
      ctx.fillStyle = `rgba(255,255,255,${0.3 + rand() * 0.6})`;
      ctx.fillRect(rand() * 768, rand() * 640, 1.6, 1.6);
    }
    const glow = ctx.createRadialGradient(520, 230, 20, 520, 230, 170);
    glow.addColorStop(0, 'rgba(230,236,255,0.55)');
    glow.addColorStop(1, 'rgba(230,236,255,0)');
    ctx.fillStyle = glow;
    ctx.fillRect(300, 40, 440, 400);
    ctx.fillStyle = '#f3f1e6';
    ctx.beginPath();
    ctx.arc(520, 230, 54, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#0d1733';
    for (let x = 0; x < 768;) {
      const w = 50 + rand() * 90, h = 120 + rand() * 220;
      ctx.fillRect(x, 1024 - h, w, h);
      ctx.fillStyle = 'rgba(255,214,140,0.85)';
      for (let wy = 1024 - h + 14; wy < 1010; wy += 22) for (let wx = x + 8; wx < x + w - 10; wx += 16) if (rand() > 0.82) ctx.fillRect(wx, wy, 7, 9);
      ctx.fillStyle = '#0d1733';
      x += w + rand() * 12;
    }
  });
}

/** The same window at dawn: a pale gold sky over the rooftops. */
function dawn() {
  return canvasTexture(768, 1024, ctx => {
    const sky = ctx.createLinearGradient(0, 0, 0, 1024);
    sky.addColorStop(0, '#8fb0d9');
    sky.addColorStop(0.6, '#f4c79a');
    sky.addColorStop(1, '#ffd9a6');
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 768, 1024);
    ctx.fillStyle = '#5b5368';
    let s = 3;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (let x = 0; x < 768;) {
      const w = 50 + rand() * 90, h = 120 + rand() * 220;
      ctx.fillRect(x, 1024 - h, w, h);
      x += w + rand() * 12;
    }
  });
}

/** A print over the bed: a crescent moon and stars on navy paper. */
function print() {
  return canvasTexture(512, 384, ctx => {
    ctx.fillStyle = '#efe8da';
    ctx.fillRect(0, 0, 512, 384);
    ctx.fillStyle = '#1f2b4d';
    ctx.fillRect(36, 36, 440, 312);
    ctx.fillStyle = '#e9c46a';
    ctx.beginPath();
    ctx.arc(256, 192, 74, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#1f2b4d';
    ctx.beginPath();
    ctx.arc(286, 172, 70, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#e9c46a';
    for (const [x, y, r] of [[120, 90, 4], [380, 110, 3], [400, 270, 4], [150, 290, 3], [330, 300, 2], [90, 200, 2]]) {
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fill();
    }
  });
}

/** A soft wool rug with a border. */
function rug() {
  return canvasTexture(512, 768, ctx => {
    ctx.fillStyle = '#b9a58c';
    ctx.fillRect(0, 0, 512, 768);
    ctx.strokeStyle = '#7f6a55';
    ctx.lineWidth = 18;
    ctx.strokeRect(30, 30, 452, 708);
    ctx.lineWidth = 4;
    ctx.strokeRect(62, 62, 388, 644);
    ctx.fillStyle = 'rgba(120,100,80,0.18)';
    for (let y = 0; y < 768; y += 6) ctx.fillRect(0, y, 512, 2);
  });
}

/** A gathered curtain: a vertical strip with soft folds, hung from a rail. */
function curtain(parent: T.Object3D, material: T.Material, x: number, z: number, width: number, height: number) {
  const geo = new T.PlaneGeometry(width, height, 48, 1);
  const position = geo.getAttribute('position');
  for (let i = 0; i < position.count; i++) {
    const u = position.getX(i) / width + 0.5;
    position.setZ(i, Math.sin(u * Math.PI * 9) * 0.035);
  }
  geo.computeVertexNormals();
  const mesh = part(parent, geo, material, x, CEILING - 0.12 - height / 2, z);
  mesh.rotation.y = Math.PI / 2;
  return mesh;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'bedside-table';
  const props = await pack(ctx, 'rooms/bedside-table.glb');

  const planks = tiled('planks', [3, 3], { color: '#8c6f57', roughness: 0.55, normal: 0.5 });
  const wall = tiled('plaster', [4, 2], { color: '#566078', roughness: 0.95, normal: 0.5 });
  const fabric = tiled('fabric', [7, 4], { color: '#7d88a3', roughness: 1, normal: 0.8 });
  fabric.sheen = 1;
  fabric.sheenColor = new T.Color('#c7d0e6');
  fabric.sheenRoughness = 0.7;
  const duvet = tiled('fabric', [4, 4], { color: '#d9cdb8', roughness: 1, normal: 0.6 });
  duvet.sheen = 0.8;
  duvet.sheenColor = new T.Color('#fff4e0');
  const linen = new T.MeshPhysicalMaterial({ color: '#f1ede4', roughness: 0.95, sheen: 0.6, sheenColor: new T.Color('#ffffff') });
  const walnut = surface('#4a3426', 0.55);

  // Shell: plank floor, blue-grey walls (behind the bed and to the left, with the window), a ceiling.
  const floor = part(root, new T.PlaneGeometry(8, 8), planks, 0, FLOOR, 0.5);
  floor.rotation.x = -Math.PI / 2;
  floor.castShadow = false;
  const ceiling = part(root, new T.PlaneGeometry(8, 8), surface('#2c2f38', 0.95), 0, CEILING, 0.5);
  ceiling.rotation.x = Math.PI / 2;
  ceiling.castShadow = false;
  box(root, wall, 8, CEILING - FLOOR, 0.1, 0, (CEILING + FLOOR) / 2, WALL - 0.05).castShadow = false;
  box(root, wall, 0.1, CEILING - FLOOR, 8, -1.65, (CEILING + FLOOR) / 2, 0.5).castShadow = false;

  // The nightstand and what's on it: a clock, a few books, a small framed photo and a glass of water.
  place(props, root, 'ClassicNightstand_01', -0.35, FLOOR, -0.12, 1, 0);
  place(props, root, 'alarm_clock_01', -0.2, 0, -0.24, 0.9, -0.35);
  // Two hardcovers lying flat, the top one a little turned.
  let y = 0;
  for (const [w, d, h, colour, turn] of [[0.21, 0.15, 0.03, '#7a2e2e', 0.12], [0.18, 0.13, 0.024, '#2f4858', -0.1]] as const) {
    const book = new T.Group();
    book.position.set(-0.17, y, 0.02);
    book.rotation.y = turn;
    box(book, surface(colour, 0.6), w, h, d, 0, h / 2, 0, 0.003);
    box(book, surface('#efe6d2', 0.9), w - 0.012, h - 0.006, d - 0.004, 0.004, h / 2, 0);
    root.add(book);
    y += h;
  }
  place(props, root, 'standing_picture_frame_01', -0.58, 0, -0.24, 0.8, 0.45);
  const glass = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.04, transmission: 1, thickness: 0.004, ior: 1.5, transparent: true, opacity: 0.55 });
  const water = new T.MeshPhysicalMaterial({ color: '#dceaf2', roughness: 0.02, transmission: 1, thickness: 0.05, ior: 1.33, transparent: true, opacity: 0.45 });
  const cup = new T.Group();
  cup.position.set(-0.13, 0, -0.06);
  part(cup, new T.CylinderGeometry(0.032, 0.028, 0.11, 28, 1, true), glass, 0, 0.055, 0);
  part(cup, new T.CylinderGeometry(0.029, 0.027, 0.07, 28), water, 0, 0.036, 0);
  footprint(cup, 0.06, 0.06, true, 0.25);
  root.add(cup);

  // The bed: a walnut base, an upholstered headboard, a mattress, a duvet folded back, two pillows.
  const bed = new T.Group();
  bed.name = 'bed';
  bed.position.set(BED.x, FLOOR, BED.z0);
  const L = BED.length, W = BED.w;
  box(bed, walnut, W + 0.06, 0.26, L, 0, 0.17, L / 2, 0.02);
  box(bed, surface('#1a1512', 0.8), W - 0.1, 0.04, L - 0.1, 0, 0.02, L / 2);
  box(bed, fabric, W + 0.14, 1.02, 0.1, 0, 0.6, 0.02, 0.04);
  part(bed, new RoundedBoxGeometry(W - 0.02, 0.22, L - 0.08, 4, 0.06), linen, 0, 0.41, L / 2 + 0.02);
  const cover = part(bed, new RoundedBoxGeometry(W + 0.04, 0.07, L - 0.62, 4, 0.03), duvet, 0, 0.535, L / 2 + 0.3);
  cover.scale.set(1, 1, 1);
  part(bed, new RoundedBoxGeometry(W + 0.05, 0.075, 0.28, 4, 0.035), linen, 0, 0.545, 0.62);
  for (const dx of [-0.42, 0.42]) {
    const pillow = part(bed, new RoundedBoxGeometry(0.66, 0.14, 0.42, 5, 0.065), linen, dx, 0.6, 0.3);
    pillow.rotation.x = -0.35;
  }
  root.add(bed);
  place(props, root, 'throw_pillows_01', BED.x, FLOOR + 0.52, BED.z0 + 0.42, 0.8, 0);

  // Over the bed, a print; on the floor, a rug.
  const art = part(root, new T.PlaneGeometry(0.72, 0.54), new T.MeshPhysicalMaterial({ map: print(), roughness: 0.6 }), BED.x, 0.95, WALL + 0.012);
  art.castShadow = false;
  box(root, surface('#c9a46a', 0.35, 0.8), 0.78, 0.6, 0.02, BED.x, 0.95, WALL + 0.002);
  const carpet = part(root, new T.PlaneGeometry(1.4, 2.0), new T.MeshPhysicalMaterial({ map: rug(), roughness: 1, sheen: 0.5 }), -0.55, FLOOR + 0.004, 1.1);
  carpet.rotation.x = -Math.PI / 2;
  carpet.castShadow = false;

  // The window on the left wall: the night outside, a slim frame, curtains drawn back, a sill plant.
  const wz = 0.55, ww = 1.1, wy = 0.75, wh = 1.3;
  const view = new T.MeshBasicMaterial({ map: night(), color: new T.Color(ctx.hdr ? 1.2 : 0.9, ctx.hdr ? 1.2 : 0.9, ctx.hdr ? 1.3 : 1) });
  const pane = part(root, new T.PlaneGeometry(ww, wh), view, -1.596, wy, wz);
  pane.rotation.y = Math.PI / 2;
  pane.castShadow = pane.receiveShadow = false;
  // Dawn fades in over the night when the alarm comes near (home/alarm).
  const sunrise = new T.MeshBasicMaterial({ map: dawn(), transparent: true, opacity: 0, color: new T.Color(ctx.hdr ? 1.5 : 1.05, ctx.hdr ? 1.45 : 1, ctx.hdr ? 1.4 : 1) });
  const dawnPane = part(root, new T.PlaneGeometry(ww, wh), sunrise, -1.594, wy, wz);
  dawnPane.rotation.y = Math.PI / 2;
  dawnPane.castShadow = dawnPane.receiveShadow = false;
  const frame = surface('#d8d2c6', 0.5);
  for (const dz of [-ww / 2, 0, ww / 2]) box(root, frame, 0.06, wh + 0.05, 0.04, -1.585, wy, wz + dz);
  for (const dy of [-wh / 2, 0, wh / 2]) box(root, frame, 0.06, 0.04, ww + 0.05, -1.585, wy + dy, wz);
  box(root, frame, 0.16, 0.03, ww + 0.2, -1.54, wy - wh / 2 - 0.02, wz, 0.004);
  place(props, root, 'potted_plant_04', -1.53, wy - wh / 2 - 0.005, wz + 0.35, 0.8, 0.3);
  const drape = new T.MeshPhysicalMaterial({ color: '#7e8aa6', roughness: 1, sheen: 1, sheenColor: new T.Color('#b8c3dc'), side: T.DoubleSide });
  curtain(root, drape, -1.5, wz - ww / 2 - 0.22, 0.42, CEILING - FLOOR - 0.2);
  curtain(root, drape, -1.5, wz + ww / 2 + 0.22, 0.42, CEILING - FLOOR - 0.2);
  box(root, surface('#1f2026', 0.4, 0.7), 0.03, 0.03, ww + 1.1, -1.5, CEILING - 0.1, wz);

  // Light: cool moonlight through the window, a faint city glow, and almost no ambient light,
  // so the robot's warm ring is what lights the bedside.
  const moonGlow = new T.PointLight('#8ea6d6', ctx.hdr ? 0.7 : 0.5, 4, 1.6);
  moonGlow.position.set(-1.3, 0.9, wz);
  const ambient = new T.HemisphereLight('#3a4767', '#1a1410', ctx.hdr ? 0.12 : 0.25);
  root.add(moonGlow, ambient);
  const dark = { glow: moonGlow.color.clone(), glowI: moonGlow.intensity, sky: ambient.color.clone(), skyI: ambient.intensity };
  const morning = { glow: new T.Color('#ffc58a'), sky: new T.Color('#c9b8a4') };
  let day = 0, dayTarget = 0;

  return {
    root,
    sky: '#0b1020',
    exposure: 0.95,
    environment: { url: 'rooms/bedside-table.hdr', intensity: 0.12, rotation: 1.6 },
    // Moonlight: low, cool and soft, through the window on the left.
    sun: { color: '#9fb4e0', intensity: 3.2, position: [-3.4, 1.9, 0.9], target: [0.1, -0.2, 0.1], angle: 0.3, penumbra: 0.7 },
    topics: ['home/alarm'],
    onTopic(_topic, message) {
      const state = (message as { state?: string })?.state;
      dayTarget = state === 'due' ? 1 : state === 'soon' ? 0.45 : 0;
    },
    update(_t, dt) {
      if (Math.abs(dayTarget - day) < 0.001) return;
      day += (dayTarget - day) * Math.min(1, dt * 0.6);
      sunrise.opacity = day;
      moonGlow.color.copy(dark.glow).lerp(morning.glow, day);
      moonGlow.intensity = dark.glowI * (1 + 3 * day);
      ambient.color.copy(dark.sky).lerp(morning.sky, day);
      ambient.intensity = dark.skyI * (1 + 4 * day);
    },
    quality(level) {
      moonGlow.visible = level !== 'low';
      seeThrough(root, level);
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

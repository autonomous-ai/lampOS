// The front desk of a small hotel in Tokyo, late in the evening. The robot stands on the counter where guests check
// in; behind it are the key cubbies and the hotel's backlit name, paper lanterns glow over the desk and the street
// outside is lit for the night. Metres, the counter's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -1.0;
const BACK = -1.0;

/** What the desk card says: the moments' starter code uses the same network and password. */
export const WIFI = { network: 'TSUKI-GUEST', password: 'moonlight24' };

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// The street at night through the glass: lit windows, a ramen shop's red lantern, a blur of signs.
function night() {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = 512;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 512);
  sky.addColorStop(0, '#0d1424');
  sky.addColorStop(0.7, '#2a2c44');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, 512);
  ctx.filter = 'blur(3px)';
  for (let i = 0; i < 7; i++) {
    ctx.fillStyle = ['#1b2030', '#232838', '#191c29'][i % 3];
    const top = 80 + (i * 53) % 140;
    ctx.fillRect(i * 78 - 10, top, 74, 512);
    for (let j = 0; j < 24; j++) {
      if ((i * 7 + j * 3) % 5 > 1) continue;
      ctx.fillStyle = j % 4 ? '#ffd79a' : '#cfe6ff';
      ctx.fillRect(i * 78 - 2 + (j % 4) * 16, top + 14 + Math.floor(j / 4) * 30, 9, 13);
    }
  }
  ctx.filter = 'blur(6px)';
  for (const [x, y, c] of [[110, 400, '#ff5a3c'], [300, 380, '#ffb347'], [420, 420, '#6fd3ff']] as const) {
    ctx.fillStyle = c;
    ctx.beginPath();
    ctx.ellipse(x, y, 26, 34, 0, 0, 2 * Math.PI);
    ctx.fill();
  }
  ctx.fillStyle = '#121212';
  ctx.fillRect(0, 470, 512, 42);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// A washi lantern: a glowing paper globe with a warm bulb that lights the desk.
function lantern(parent: T.Object3D, x: number, y: number, z: number, hdr: boolean) {
  const group = new T.Group();
  group.position.set(x, y, z);
  const paper = new T.MeshPhysicalMaterial({
    color: '#fff1da', emissive: '#ffcf8a', emissiveIntensity: hdr ? 1.6 : 0.9, roughness: 0.9,
  });
  const globe = part(group, new T.SphereGeometry(0.11, 32, 20), paper, 0, 0, 0);
  globe.scale.y = 1.2;
  globe.castShadow = false;
  const rib = surface('#3a2a1c', 0.6);
  for (const dy of [-0.13, 0.13]) part(group, new T.CylinderGeometry(0.05, 0.05, 0.012, 24), rib, 0, dy, 0).castShadow = false;
  part(group, new T.CylinderGeometry(0.003, 0.003, 1, 6), rib, 0, 0.64, 0).castShadow = false;
  const light = new T.PointLight('#ffc47a', hdr ? 1.5 : 0.85, 3.2, 2);
  group.add(light);
  parent.add(group);
  return { group, light };
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'hotel-front-desk';
  const props = await pack(ctx, 'rooms/hotel-front-desk.glb');

  // Stone floor, a wall of dark wooden slats behind the desk, plaster elsewhere, the window on the left.
  const stone = new T.MeshPhysicalMaterial({ map: texture('rooms/hotel-front-desk-floor.webp', [5, 5]), roughness: 0.35, clearcoat: 0.4 });
  box(root, stone, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  const plaster = surface('#e8dfd0', 0.92);
  box(root, surface('#2a2019', 0.9), 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.06).castShadow = false;
  const slat = new T.MeshPhysicalMaterial({ map: texture('rooms/hotel-front-desk-top.webp', [0.15, 2]), color: '#8a6a50', roughness: 0.6 });
  for (let i = 0; i < 42; i++) box(root, slat, 0.048, 2.9, 0.03, -1.75 + i * 0.058, FLOOR + 1.45, BACK - 0.015, 0.006).castShadow = false;
  box(root, plaster, 0.06, 4, 6, -2.3, FLOOR + 2, BACK + 3).castShadow = false;
  const glass = panel(root, night(), 2.0, 2.0, -2.26, 0.35, 0.1, { glow: 1.0, roughness: 1 });
  glass.rotation.y = Math.PI / 2;
  const frame = surface('#1c1c1c', 0.5, 0.4);
  for (const dz of [-1.0, 0, 1.0]) box(root, frame, 0.06, 2.06, 0.04, -2.24, 0.35, 0.1 + dz);

  // The hotel's name, backlit, and the key cubbies under it.
  const name = sign([
    { text: 'HOTEL TSUKI', size: 0.11, weight: 300, color: '#fff1d8', font: 'Georgia, "Times New Roman", serif' },
    { text: 'ホテル 月  ·  Reception  ·  フロント', size: 0.042, weight: 500, color: '#f3d7ae' },
  ], { width: 1.0, height: 0.26, padding: 0.02, align: 'center' });
  panel(root, name, 0.64, 0.166, 0.02, 0.36, BACK + 0.02, { glow: 1.5, transparent: true });
  const cubby = surface('#3b2a1e', 0.55);
  const brass = surface('#caa25a', 0.3, 1);
  const cubbies = new T.Group();
  cubbies.position.set(-1.25, 0.06, BACK + 0.08);
  for (let r = 0; r < 3; r++) for (let c = 0; c < 5; c++) {
    const x = c * 0.11, y = r * 0.1;
    box(cubbies, cubby, 0.1, 0.006, 0.12, x, y, 0);
    box(cubbies, cubby, 0.006, 0.09, 0.12, x - 0.05, y + 0.045, 0);
    if ((r * 5 + c) % 3 !== 1) {
      const key = part(cubbies, new T.CylinderGeometry(0.009, 0.009, 0.05, 8), brass, x, y + 0.035, 0.05);
      key.rotation.z = 0.2;
    }
  }
  box(cubbies, cubby, 0.56, 0.006, 0.12, 0.22, 0.3, 0);
  box(cubbies, cubby, 0.006, 0.3, 0.12, 0.5, 0.15, 0);
  root.add(cubbies);

  // The desk: a dark plank top on a pale wooden front.
  const top = new T.MeshPhysicalMaterial({ map: texture('rooms/hotel-front-desk-top.webp', [2, 0.6]), roughness: 0.36, clearcoat: 0.6, clearcoatRoughness: 0.2 });
  box(root, top, 2.3, 0.05, 0.72, 0, -0.025, 0, 0.01);
  const front = surface('#cdb89a', 0.7);
  box(root, front, 2.2, -FLOOR - 0.05, 0.62, 0, (FLOOR - 0.05) / 2, -0.03);
  for (let i = 0; i < 26; i++) box(root, slat, 0.06, -FLOOR - 0.12, 0.015, -1.05 + i * 0.084, (FLOOR - 0.05) / 2 + 0.02, 0.29, 0.005);

  // On the desk: the service bell, key cards, the Wi-Fi card, a branch in a vase, a little clock.
  const bell = new T.Group();
  bell.position.set(0.3, 0, -0.08);
  part(bell, new T.CylinderGeometry(0.035, 0.04, 0.008, 32), surface('#1b1b1b', 0.4), 0, 0.004, 0);
  part(bell, new T.SphereGeometry(0.032, 32, 16, 0, Math.PI * 2, 0, Math.PI / 2), brass, 0, 0.008, 0);
  root.add(bell);
  footprint(bell, 0.07, 0.07, true);
  const card = sign([
    { text: 'Wi-Fi', size: 0.016, weight: 700, color: '#2b2219' },
    { text: WIFI.network, size: 0.011, color: '#3b3026' },
    { text: 'Password  ·  パスワード', size: 0.008, color: '#6b5a49' },
    { text: WIFI.password, size: 0.011, weight: 700, color: '#3b3026' },
  ], { width: 0.1, height: 0.075, background: '#f5ecdc', padding: 0.008, radius: 0.004 });
  const stand = new T.Group();
  stand.position.set(0.12, 0, 0.16);
  stand.rotation.y = -0.15;
  const face = panel(stand, card, 0.1, 0.075, 0, 0.042, 0);
  face.rotation.x = -0.22;
  box(stand, brass, 0.105, 0.008, 0.03, 0, 0.004, -0.005, 0.002);
  root.add(stand);
  footprint(stand, 0.1, 0.04);
  const keycard = surface('#1f2a3a', 0.35, 0.2);
  for (let i = 0; i < 3; i++) {
    const k = box(root, keycard, 0.054, 0.002, 0.086, -0.08 + i * 0.012, 0.001 + i * 0.002, 0.08 + i * 0.004, 0.003);
    k.rotation.y = 0.3 + i * 0.12;
  }
  const vase = place(props, root, 'ceramic_vase_03', 0.34, 0, -0.42, 0.5);
  if (vase) footprint(vase, 0.1, 0.1, true);
  const branch = new T.Group();
  branch.position.set(0.34, 0.2, -0.42);
  branch.scale.setScalar(0.6);
  const twig = surface('#3a2a1f', 0.8);
  const blossom = new T.MeshPhysicalMaterial({ color: '#f6c6cf', roughness: 0.7, sheen: 1, sheenColor: new T.Color('#ffe3ea') });
  for (let i = 0; i < 5; i++) {
    const stem = part(branch, new T.CylinderGeometry(0.003, 0.004, 0.22, 5), twig, 0, 0.1, 0);
    stem.rotation.set(0.25 * Math.sin(i * 2.1), i * 1.3, 0.3 * Math.cos(i * 1.7));
    for (let j = 0; j < 6; j++) {
      const bud = part(branch, new T.SphereGeometry(0.012, 8, 6), blossom, 0, 0, 0);
      bud.position.set(Math.sin(i * 1.3) * 0.05 * (j / 3) + 0.02 * Math.sin(j * 3 + i),
        0.05 + j * 0.03, Math.cos(i * 1.3) * 0.05 * (j / 3) + 0.02 * Math.cos(j * 2 + i));
      bud.castShadow = false;
    }
  }
  root.add(branch);
  place(props, root, 'alarm_clock_01', -0.72, 0, -0.22, 0.7, 0.5);
  place(props, root, 'potted_plant_02', -0.95, 0, -0.2, 0.32, 0.5);
  place(props, root, 'vintage_stapler', -0.15, 0, -0.18, 0.75, 0.5);
  const map = sign([
    { text: 'Near the hotel  ·  近く', size: 0.012, weight: 700, color: '#2b2219' },
    { text: 'Ramen  ·  ラーメン  →', size: 0.01, color: '#b2301f' },
  ], { width: 0.13, height: 0.05, background: '#fbf5ea', padding: 0.008, radius: 0.003 });
  const leaflet = panel(root, map, 0.13, 0.05, -0.32, 0.0015, 0.2, { roughness: 0.9 });
  leaflet.rotation.set(-Math.PI / 2, 0, 0.25);

  // Two paper lanterns over the desk and a cool spill from the street.
  const lanterns = [lantern(root, -0.62, 0.5, -0.66, ctx.hdr), lantern(root, 0.5, 0.56, -0.78, ctx.hdr)];
  const street = new T.DirectionalLight('#9fb6ff', 0.25);
  street.position.set(-3, 1.2, 0.5);
  root.add(street, street.target);

  merge(root, [lanterns[0].group, lanterns[1].group]);
  return {
    root,
    sky: '#141a28',
    exposure: 0.95,
    environment: { url: 'rooms/hotel-front-desk.hdr', intensity: 0.32, rotation: 2.2 },
    // A warm downlight over the desk stands in for the sun at night.
    sun: { color: '#ffd9a8', intensity: 7, position: [0.6, 2.8, 1.4], target: [-0.2, 0, -0.2], angle: 0.42, penumbra: 0.7 },
    update(t) {
      lanterns.forEach(({ group }, i) => { group.rotation.y = 0.15 * Math.sin(0.3 * t + i * 2); });
    },
    quality(level) {
      lanterns[1].light.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

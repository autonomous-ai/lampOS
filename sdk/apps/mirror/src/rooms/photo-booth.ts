// A party photo booth. The robot is the cameraman on a round table in front of a sequin backdrop: balloons on both
// sides, a ring light, a basket of props and the last photo strip on the table. Metres, the table's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.75;
const BACK = -0.9;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// Sequins: a deep teal cloth sewn with small gold discs that catch the light.
function sequins() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#0f3b40';
  ctx.fillRect(0, 0, 256, 256);
  for (let y = 0; y < 256; y += 8) for (let x = 0; x < 256; x += 8) {
    const r = T.MathUtils.seededRandom(x * 31 + y * 7 + 3);
    ctx.fillStyle = r > 0.7 ? `hsl(${40 + r * 8}, 70%, ${42 + r * 28}%)` : `hsl(185, 40%, ${14 + r * 14}%)`;
    ctx.beginPath();
    ctx.arc(x + 4 + (y % 16 ? 4 : 0), y + 4, 3.6, 0, 2 * Math.PI);
    ctx.fill();
  }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(16, 8);
  return map;
}

// A strip of four photos from earlier in the night.
function strip() {
  const canvas = document.createElement('canvas');
  canvas.width = 96;
  canvas.height = 288;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#fbfaf6';
  ctx.fillRect(0, 0, 96, 288);
  const skins = ['#e9c3a0', '#a8724d', '#f1d1b5', '#6e4630'];
  for (let i = 0; i < 4; i++) {
    const y = 6 + i * 68;
    ctx.fillStyle = '#16484d';
    ctx.fillRect(6, y, 84, 62);
    for (let p = 0; p < 3; p++) {
      ctx.fillStyle = ['#d9694f', '#f2b134', '#7b6cf6'][(p + i) % 3];
      ctx.fillRect(14 + p * 26, y + 34, 18, 28);
      ctx.fillStyle = skins[(p + i) % 4];
      ctx.beginPath();
      ctx.arc(23 + p * 26, y + 26 - (i === 2 && p === 1 ? 6 : 0), 8, 0, 2 * Math.PI);
      ctx.fill();
    }
  }
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

function balloon(parent: T.Object3D, colour: string, x: number, y: number, z: number, r: number, hdr: boolean) {
  const mat = new T.MeshPhysicalMaterial({ color: colour, roughness: 0.18, clearcoat: 1, clearcoatRoughness: 0.05, sheen: 0.3, envMapIntensity: hdr ? 1.2 : 1 });
  const ball = part(parent, new T.SphereGeometry(r, 32, 24), mat, x, y, z);
  ball.scale.y = 1.12;
  ball.userData.y = y;
  return ball;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'photo-booth';
  const props = await pack(ctx, 'rooms/photo-booth.glb');

  const tiles = new T.MeshPhysicalMaterial({ map: texture('rooms/photo-booth-floor.webp', [5, 5]), roughness: 0.4, clearcoat: 0.3 });
  box(root, tiles, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  box(root, surface('#2b2230', 0.9), 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.25).castShadow = false;
  // The backdrop: sequin cloth on a frame, slightly curved round the booth.
  const cloth = new T.MeshPhysicalMaterial({ map: sequins(), roughness: 0.35, metalness: 0.55, side: T.DoubleSide });
  const curve = new T.CylinderGeometry(3.2, 3.2, 2.6, 48, 1, true, -0.55, 1.1);
  const backdrop = new T.Mesh(curve, cloth);
  backdrop.rotation.y = Math.PI;
  backdrop.position.set(-0.3, FLOOR + 1.3, BACK + 3.2 - 0.02);
  backdrop.receiveShadow = true;
  root.add(backdrop);
  const smile = sign([{ text: 'smile!', size: 0.12, weight: 700, color: '#ffe08a', font: '"Brush Script MT", "Segoe Script", cursive' }],
    { width: 0.45, height: 0.16, padding: 0.015, align: 'center' });
  const neon = panel(root, smile, 0.42, 0.15, -0.3, 0.36, BACK + 0.06, { glow: 3.2, transparent: true });

  // Balloon clusters on both sides.
  const balloons: T.Mesh[] = [];
  const colours = ['#ff6f91', '#ffc75f', '#f9f871', '#ffffff', '#c493ff'];
  for (const [cx, cz] of [[-1.45, BACK + 0.12], [0.7, BACK + 0.12]] as const) {
    for (let i = 0; i < 9; i++) {
      const a = i * 2.39, h = i * 0.07;
      balloons.push(balloon(root, colours[(i + (cx > 0 ? 2 : 0)) % colours.length],
        cx + 0.16 * Math.cos(a) * (1 - h), 0.05 + h * 1.1 + 0.08 * Math.sin(a * 1.7), cz + 0.12 * Math.sin(a), 0.085 - (i % 3) * 0.01, ctx.hdr));
    }
  }

  // A ring light on its stand, to the right.
  const ring = new T.Group();
  ring.position.set(0.95, 0.3, -0.25);
  ring.rotation.y = -0.7;
  const glow = new T.MeshBasicMaterial({ color: new T.Color('#fff6ea').multiplyScalar(ctx.hdr ? 3.5 : 1.6) });
  part(ring, new T.TorusGeometry(0.2, 0.022, 16, 64), glow, 0, 0, 0).castShadow = false;
  part(ring, new T.TorusGeometry(0.2, 0.028, 12, 64), surface('#1b1b1b', 0.4), 0, 0, -0.01);
  part(ring, new T.CylinderGeometry(0.01, 0.01, 1.3, 8), surface('#1b1b1b', 0.4, 0.6), 0, -0.85, -0.02);
  const ringLight = new T.PointLight('#fff2e0', ctx.hdr ? 1.2 : 0.7, 3, 2);
  ringLight.position.set(0, 0, 0.1);
  ring.add(ringLight);
  root.add(ring);

  // The round table the robot stands on.
  const oak = new T.MeshPhysicalMaterial({ map: texture('rooms/photo-booth-top.webp', [1, 1]), color: '#b89470', roughness: 0.42, clearcoat: 0.4 });
  part(root, new T.CylinderGeometry(0.62, 0.62, 0.04, 64), oak, -0.2, -0.02, -0.05);
  part(root, new T.CylinderGeometry(0.04, 0.05, -FLOOR - 0.04, 16), surface('#d2b06a', 0.3, 1), -0.2, (FLOOR - 0.04) / 2, -0.05);
  part(root, new T.CylinderGeometry(0.25, 0.28, 0.02, 32), surface('#d2b06a', 0.3, 1), -0.2, FLOOR + 0.01, -0.05);

  // On the table: the strip, a camera, a basket of party props and a sign.
  const photos = panel(root, strip(), 0.06, 0.18, 0.1, 0.002, 0.18, { roughness: 0.5 });
  photos.rotation.set(-Math.PI / 2, 0, -0.3);
  place(props, root, 'Camera_01', 0.18, 0, -0.12, 0.8, -0.6);
  const basket = new T.Group();
  basket.position.set(-0.7, 0, 0.05);
  part(basket, new T.CylinderGeometry(0.12, 0.1, 0.09, 24, 1, true), new T.MeshPhysicalMaterial({ color: '#b88a4e', roughness: 0.8, side: T.DoubleSide }), 0, 0.045, 0);
  const hat = new T.MeshPhysicalMaterial({ color: '#ff6f91', roughness: 0.5 });
  for (let i = 0; i < 3; i++) {
    const cone = part(basket, new T.ConeGeometry(0.035, 0.12, 20), i === 1 ? new T.MeshPhysicalMaterial({ color: '#ffc75f', roughness: 0.5 }) : hat, -0.04 + i * 0.04, 0.12, 0.01 * i);
    cone.rotation.z = -0.4 + i * 0.4;
  }
  const glasses = part(basket, new T.TorusGeometry(0.03, 0.006, 8, 24), surface('#ff3d7f', 0.4), 0.05, 0.11, 0.05);
  glasses.rotation.x = -0.6;
  part(basket, new T.TorusGeometry(0.03, 0.006, 8, 24), surface('#ff3d7f', 0.4), 0.11, 0.11, 0.05).rotation.x = -0.6;
  root.add(basket);
  footprint(basket, 0.24, 0.24, true);
  const card = sign([
    { text: 'Photo booth', size: 0.018, weight: 700, color: '#2b2230' },
    { text: 'Ask the robot', size: 0.012, color: '#5b4b63' },
    { text: 'to take your picture', size: 0.012, color: '#5b4b63' },
  ], { width: 0.13, height: 0.09, background: '#fbf3e4', padding: 0.01, radius: 0.004 });
  const stand = new T.Group();
  stand.position.set(-0.12, 0, 0.3);
  stand.rotation.y = 0.15;
  panel(stand, card, 0.13, 0.09, 0, 0.05, 0).rotation.x = -0.2;
  box(stand, surface('#d2b06a', 0.3, 1), 0.135, 0.008, 0.03, 0, 0.004, -0.005, 0.002);
  root.add(stand);

  let flash = 0;
  merge(root, balloons);
  return {
    root,
    sky: '#1b1620',
    exposure: 1,
    environment: { url: 'rooms/photo-booth.hdr', intensity: 0.45, rotation: 1.6 },
    sun: { color: '#ffe6c4', intensity: 11, position: [1.8, 2.2, 1.8], target: [-0.2, 0, -0.3], angle: 0.45, penumbra: 0.6 },
    // A photo taken in the moment flashes the ring light and the room.
    topics: ['photo/take'],
    onTopic() { flash = 1; },
    update(t, dt) {
      flash = Math.max(0, flash - dt * 3);
      ringLight.intensity = (ctx.hdr ? 1.2 : 0.7) + flash * 12;
      glow.color.set('#fff6ea').multiplyScalar((ctx.hdr ? 3.5 : 1.6) * (1 + flash * 2));
      // The balloons drift on the air from the party.
      balloons.forEach((b, i) => { b.position.y = b.userData.y + 0.012 * Math.sin(t * 0.9 + i); b.rotation.z = 0.05 * Math.sin(t * 0.6 + i * 1.3); });
      (neon.material as T.MeshPhysicalMaterial).emissiveIntensity = 3.1 + 0.2 * Math.sin(t * 7) * Math.sin(t * 0.5);
    },
    quality(level) {
      ringLight.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

// A house party, late: the robot is the DJ on a walnut sideboard by the speaker and the records. String lights
// sag across the wall, a mirror ball turns, coloured washes drift over the plaster, candles flicker and the sofa
// waits by the coffee table. sdk/scenes/house-party.json puts the guests in front of the sideboard.
// Metres, the sideboard's top at y = 0, the robot at (-0.42, 0, -0.1).
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, copy, fit, footprint, glass as seeThrough, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.86;
const WALL = -0.46;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

function sleeve(colours: string[], seed: number) {
  const c = document.createElement('canvas');
  c.width = c.height = 128;
  const ctx = c.getContext('2d')!;
  ctx.fillStyle = colours[0];
  ctx.fillRect(0, 0, 128, 128);
  for (let i = 0; i < 4; i++) {
    ctx.fillStyle = colours[1 + i % (colours.length - 1)];
    ctx.globalAlpha = 0.85;
    ctx.beginPath();
    ctx.arc(20 + ((seed * 37 + i * 53) % 90), 20 + ((seed * 59 + i * 41) % 90), 14 + ((seed + i) % 4) * 10, 0, Math.PI * 2);
    ctx.fill();
  }
  const map = new T.CanvasTexture(c);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

// A string of warm bulbs hanging in a curve between two hooks.
function stringLights(parent: T.Object3D, from: T.Vector3, to: T.Vector3, sag: number, n: number, hdr: boolean) {
  const group = new T.Group();
  const points: T.Vector3[] = [];
  for (let i = 0; i <= 40; i++) {
    const f = i / 40;
    points.push(from.clone().lerp(to, f).add(new T.Vector3(0, -sag * 4 * f * (1 - f), 0)));
  }
  const curve = new T.CatmullRomCurve3(points);
  const wire = part(group, new T.TubeGeometry(curve, 80, 0.0018, 5), surface('#1a1a1a', 0.6), 0, 0, 0);
  wire.castShadow = false;
  // The bulbs are one instanced mesh, each with its own colour for the twinkle: one draw instead of one a bulb.
  const geo = new T.SphereGeometry(0.014, 12, 8);
  const bulbs = new T.InstancedMesh(geo, new T.MeshBasicMaterial({ color: '#ffffff' }), n - 1);
  const m = new T.Matrix4(), q = new T.Quaternion(), stretch = new T.Vector3(1, 1.3, 1);
  const tint = new T.Color('#ffc66e'), colour = new T.Color();
  for (let i = 1; i < n; i++) {
    const at = curve.getPoint(i / n);
    bulbs.setMatrixAt(i - 1, m.compose(new T.Vector3(at.x, at.y - 0.02, at.z), q, stretch));
    bulbs.setColorAt(i - 1, colour.copy(tint).multiplyScalar(hdr ? 5 : 1.5));
  }
  bulbs.castShadow = bulbs.receiveShadow = false;
  bulbs.computeBoundingSphere();
  group.add(bulbs);
  const twinkle = (t: number) => {
    for (let i = 0; i < n - 1; i++) bulbs.setColorAt(i, colour.copy(tint).multiplyScalar((hdr ? 5 : 1.5) * (0.85 + 0.15 * Math.sin(1.3 * t + i * 1.7))));
    bulbs.instanceColor!.needsUpdate = true;
  };
  // A few real lights along the string so the wall below it is warm.
  const lights: T.PointLight[] = [];
  for (const f of [0.2, 0.5, 0.8]) {
    const at = curve.getPoint(f);
    const light = new T.PointLight('#ffb760', hdr ? 0.5 : 0.3, 1.6, 2);
    light.position.copy(at).add(new T.Vector3(0, -0.05, 0.08));
    group.add(light);
    lights.push(light);
  }
  parent.add(group);
  return { twinkle, lights };
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'house-party';
  const props = await pack(ctx, 'rooms/house-party.glb');

  // Parquet, a plum plaster wall behind the sideboard, the side wall in deep teal.
  const floor = new T.MeshPhysicalMaterial({ map: texture('rooms/house-party-floor.webp', [5, 5]), roughness: 0.45, clearcoat: 0.3 });
  box(root, floor, 12, 0.04, 12, 0, FLOOR - 0.02, 0).castShadow = false;
  const plaster = new T.MeshPhysicalMaterial({ map: texture('rooms/house-party-wall.webp', [3, 1.5]), color: '#7a5a74', roughness: 0.92 });
  box(root, plaster, 9, 3.2, 0.06, 0, FLOOR + 1.6, WALL - 0.03).castShadow = false;
  const teal = new T.MeshPhysicalMaterial({ map: texture('rooms/house-party-wall.webp', [3, 1.5]), color: '#2f5a5c', roughness: 0.92 });
  box(root, teal, 0.06, 3.2, 7, -2.7, FLOOR + 1.6, 2.5).castShadow = false;
  const rug = new T.Mesh(new T.PlaneGeometry(2.6, 1.8), new T.MeshPhysicalMaterial({ color: '#d9c7a8', roughness: 1, sheen: 0.8, sheenColor: new T.Color('#fff1d6') }));
  rug.rotation.x = -Math.PI / 2;
  rug.position.set(0.3, FLOOR + 0.003, 1.2);
  rug.receiveShadow = true;
  root.add(rug);

  // The sideboard: a walnut top over ribbed doors on slim legs.
  const walnut = new T.MeshPhysicalMaterial({ map: texture('rooms/house-party-top.webp', [2, 0.5]), color: '#7a4b2c', roughness: 0.38, clearcoat: 0.7, clearcoatRoughness: 0.25 });
  box(root, walnut, 1.9, 0.035, 0.46, -0.35, -0.0175, -0.2, 0.006);
  const body = surface('#3a2416', 0.5);
  box(root, body, 1.84, 0.5, 0.42, -0.35, -0.285, -0.21, 0.004);
  const rib = new T.MeshPhysicalMaterial({ map: texture('rooms/house-party-top.webp', [0.1, 0.6]), color: '#8a5a3a', roughness: 0.45 });
  for (let i = 0; i < 44; i++) box(root, rib, 0.034, 0.46, 0.012, -1.24 + i * 0.0408, -0.285, 0.006, 0.004).castShadow = false;
  const brass = surface('#c9a35a', 0.28, 1);
  for (const x of [-1.22, 0.52]) for (const z of [-0.38, -0.04]) {
    const leg = part(root, new T.CylinderGeometry(0.012, 0.008, -FLOOR - 0.535, 12), brass, x, (FLOOR - 0.535) / 2, z);
    leg.castShadow = false;
  }
  footprint(root, 1.9, 0.5, false, 0.3).position.set(-0.35, FLOOR + 0.001, -0.2);

  // The DJ's corner: the speaker, a crate of records with a few sleeves leaning out, a record on show.
  const boombox = place(props, root, 'boombox', 0.2, 0, -0.26, 1, -0.22);
  fit(boombox, 0.52);
  if (boombox) footprint(boombox, 0.36, 0.13);
  const crate = new T.Group();
  crate.position.set(-1.0, 0, -0.22);
  crate.rotation.y = 0.2;
  const wood = surface('#6e4a2e', 0.7);
  box(crate, wood, 0.34, 0.012, 0.34, 0, 0.006, 0);
  for (const [x, z, w, d] of [[-0.165, 0, 0.012, 0.34], [0.165, 0, 0.012, 0.34], [0, -0.165, 0.34, 0.012], [0, 0.165, 0.34, 0.012]] as const) {
    box(crate, wood, w, 0.2, d, x, 0.1, z);
  }
  const palettes = [['#f2c14e', '#f78154', '#4d9078'], ['#1b1b3a', '#ff6f91', '#ffc75f'], ['#e7e3d4', '#222', '#d1495b'],
    ['#00798c', '#edae49', '#d1495b'], ['#2e294e', '#f4d35e', '#ee964b'], ['#ffd6e0', '#7bdff2', '#b2f7ef']];
  palettes.forEach((colours, i) => {
    const art = new T.MeshPhysicalMaterial({ map: sleeve(colours, i + 1), roughness: 0.55 });
    const record = box(crate, art, 0.31, 0.31, 0.006, 0, 0.17, -0.12 + i * 0.045, 0.002);
    record.rotation.x = -0.18 - 0.04 * (i % 3);
  });
  root.add(crate);
  footprint(crate, 0.36, 0.36);
  const vinyl = new T.Mesh(new T.CircleGeometry(0.15, 64), new T.MeshPhysicalMaterial({ color: '#0d0d0f', roughness: 0.25, clearcoat: 1 }));
  const label = new T.Mesh(new T.CircleGeometry(0.05, 48), new T.MeshPhysicalMaterial({ map: sleeve(['#ff6f91', '#ffc75f', '#fff'], 9), roughness: 0.6 }));
  label.position.z = 0.0005;
  vinyl.add(label);
  vinyl.position.set(-0.8, 0.155, -0.41);
  vinyl.rotation.set(-0.08, 0.15, 0);
  root.add(vinyl);

  // Drinks and the last of the snacks: bottles, glasses, candles, a little confetti.
  copy(props, root, 'wine_bottles_01', 0.47, 0, -0.33, 0.9, 0.5);
  const glass = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.03, transmission: 1, thickness: 0.006, ior: 1.5 });
  const fizz = new T.MeshPhysicalMaterial({ color: '#f1d27a', roughness: 0.05, transmission: 0.6, thickness: 0.03 });
  for (const [x, z] of [[0.02, 0.1], [0.11, 0.06]] as const) {
    const flute = new T.Group();
    flute.position.set(x, 0, z);
    part(flute, new T.CylinderGeometry(0.03, 0.03, 0.004, 24), glass, 0, 0.002, 0).castShadow = false;
    part(flute, new T.CylinderGeometry(0.003, 0.003, 0.08, 8), glass, 0, 0.042, 0).castShadow = false;
    part(flute, new T.CylinderGeometry(0.026, 0.012, 0.11, 24, 1, true), glass, 0, 0.137, 0).castShadow = false;
    part(flute, new T.CylinderGeometry(0.022, 0.012, 0.07, 24), fizz, 0, 0.117, 0).castShadow = false;
    root.add(flute);
  }
  const candles = place(props, root, 'brass_candleholders', -1.38, 0, -0.18, 1);
  fit(candles, 0.2);
  const flames: T.PointLight[] = [];
  if (candles) {
    const flame = new T.PointLight('#ff9d47', ctx.hdr ? 0.35 : 0.2, 1.2, 2);
    const size = new T.Box3().setFromObject(candles).getSize(new T.Vector3());
    flame.position.set(-1.38, size.y + 0.03, -0.18);
    root.add(flame);
    flames.push(flame);
    const tip = part(root, new T.SphereGeometry(0.008, 8, 6), new T.MeshBasicMaterial({ color: new T.Color('#ffb35a').multiplyScalar(ctx.hdr ? 6 : 1.5) }), -1.38, size.y + 0.012, -0.18);
    tip.scale.y = 1.8;
    tip.castShadow = false;
  }
  const confetti = new T.InstancedMesh(new T.PlaneGeometry(0.008, 0.012), new T.MeshPhysicalMaterial({ roughness: 0.5, side: T.DoubleSide }), 90);
  const tint = ['#ff6f91', '#ffc75f', '#7bdff2', '#b8f2a0', '#c3a6ff'].map(c => new T.Color(c));
  const m = new T.Matrix4(), q = new T.Quaternion(), e = new T.Euler();
  for (let i = 0; i < 90; i++) {
    const a = i * 2.39996, d = 0.12 + 0.55 * Math.sqrt(i / 90);
    e.set(-Math.PI / 2 + 0.2 * Math.sin(i), 0, a * 3);
    m.compose(new T.Vector3(-0.35 + d * Math.cos(a) * 1.3, 0.0008, -0.12 + d * Math.sin(a) * 0.25), q.setFromEuler(e), new T.Vector3(1, 1, 1));
    confetti.setMatrixAt(i, m);
    confetti.setColorAt(i, tint[i % tint.length]);
  }
  confetti.receiveShadow = true;
  root.add(confetti);

  // On the wall: string lights, a glowing sign and a picture.
  const string = stringLights(root, new T.Vector3(-1.8, 0.82, WALL + 0.02), new T.Vector3(1.3, 0.86, WALL + 0.02), 0.36, 30, ctx.hdr);
  const neon = sign([{ text: 'let’s dance', size: 0.12, weight: 400, color: '#ff8fc4', font: '"Brush Script MT", "Snell Roundhand", cursive' }],
    { width: 0.9, height: 0.22, padding: 0.03, align: 'center' });
  panel(root, neon, 0.56, 0.135, 0.02, 0.4, WALL + 0.01, { glow: ctx.hdr ? 3.5 : 1.6, transparent: true });
  const neonLight = new T.PointLight('#ff6fb3', ctx.hdr ? 0.6 : 0.35, 1.4, 2);
  neonLight.position.set(0.02, 0.38, WALL + 0.25);
  root.add(neonLight);
  place(props, root, 'standing_picture_frame_02', -1.15, 0, -0.38, 1.1, 0.35);
  place(props, root, 'wall_clock', 0.9, 0.95, WALL + 0.01, 1, 0);

  // The rest of the room: the sofa and coffee table to the right, a lounge chair and plant to the left, shelves.
  place(props, root, 'sofa_03', 1.75, FLOOR, 0.9, 1, -Math.PI / 2);
  const table = place(props, root, 'modern_coffee_table_02', 0.95, FLOOR, 1.0, 1, 0.1);
  if (table) {
    const h = new T.Box3().setFromObject(table).max.y;
    for (const [x, z] of [[0.9, 0.95], [1.05, 1.08]] as const) {
      const cup = part(root, new T.CylinderGeometry(0.04, 0.03, 0.11, 24), surface('#c8102e', 0.5), x, h + 0.055, z);
      cup.castShadow = true;
    }
  }
  place(props, root, 'mid_century_lounge_chair', -1.95, FLOOR, 0.9, 1, 0.9);
  place(props, root, 'side_table_01', -2.1, FLOOR, 0.1, 1, 0);
  place(props, root, 'potted_plant_02', -2.25, FLOOR, -0.25, 1.2, 0.4);
  // (The shelves' original is not in metres.)
  fit(place(props, root, 'steel_frame_shelves_01', 1.75, FLOOR, -0.22, 1, 0), 0.9);

  // The mirror ball and two coloured washes that drift across the wall.
  const ball = new T.Mesh(new T.IcosahedronGeometry(0.11, 3), new T.MeshPhysicalMaterial({ color: '#dfe6ee', metalness: 1, roughness: 0.08, flatShading: true }));
  ball.position.set(0.55, 1.25, 0.55);
  root.add(ball);
  part(root, new T.CylinderGeometry(0.002, 0.002, 1.2, 6), surface('#ccc', 0.4, 1), 0.55, 1.95, 0.55).castShadow = false;
  const washes = [['#ff3fa4', -1.2], ['#2fc7ff', 0.6], ['#9b5cff', -0.2]].map(([colour, x]) => {
    const wash = new T.SpotLight(colour as string, ctx.hdr ? 16 : 7, 6, 0.3, 0.7, 1.2);
    wash.position.set(0.4, 2.2, 1.8);
    wash.target.position.set(x as number, 0.5, WALL);
    root.add(wash, wash.target);
    return wash;
  });
  // Each speck is a soft dot of light: a bright core that fades out, not a hard white disc.
  const soft = new Uint8Array(32 * 32 * 4);
  for (let y = 0; y < 32; y++) for (let x = 0; x < 32; x++) {
    const r = Math.hypot(x - 15.5, y - 15.5) / 16;
    soft.set([255, 255, 255, Math.round(255 * Math.max(0, 1 - r) ** 2.2)], (y * 32 + x) * 4);
  }
  const speck = new T.DataTexture(soft, 32, 32);
  speck.needsUpdate = true;
  const glints = new T.InstancedMesh(new T.PlaneGeometry(0.06, 0.06), new T.MeshBasicMaterial({ color: new T.Color('#ffffff').multiplyScalar(ctx.hdr ? 2.5 : 1), map: speck, transparent: true, opacity: 0.85, depthWrite: false }), 60);
  root.add(glints);
  const spots = Array.from({ length: 60 }, (_, i) => ({ a: i * 2.39996, y: 0.08 + 0.9 * ((i * 0.618) % 1), s: 0.6 + (i % 5) * 0.15 }));

  // Join the still meshes that share a material: far fewer draws per frame (and per shadow pass), for slower GPUs.
  merge(root, [ball]);

  const glassFor = seeThrough(root);
  return {
    root,
    sky: '#120c16',
    exposure: 0.9,
    environment: { url: 'rooms/house-party.hdr', intensity: 0.14, rotation: 0.6 },
    // A warm picture light over the sideboard: it lights the DJ and its records.
    sun: { color: '#ffc58a', intensity: 3.5, position: [-0.3, 1.9, 1.1], target: [-0.4, 0, -0.2], angle: 0.42, penumbra: 0.8 },
    update(t) {
      ball.rotation.y = 0.35 * t;
      washes.forEach((wash, i) => {
        wash.target.position.x = [-1.2, 0.6, -0.2][i] + 0.7 * Math.sin(0.23 * t + i * 2.1);
        wash.target.position.y = 0.5 + 0.35 * Math.sin(0.17 * t + i);
      });
      // Specks of light from the mirror ball sliding along the wall.
      spots.forEach((spot, i) => {
        const x = ((spot.a + 0.35 * t * spot.s) % (Math.PI * 2)) / (Math.PI * 2) * 4.4 - 2.2;
        m.compose(new T.Vector3(x, spot.y, WALL + 0.004), q.identity(), new T.Vector3(1, 1, 1));
        glints.setMatrixAt(i, m);
      });
      glints.instanceMatrix.needsUpdate = true;
      for (const flame of flames) flame.intensity = (ctx.hdr ? 0.35 : 0.2) * (0.85 + 0.15 * Math.sin(13 * t) * Math.sin(7.3 * t));
      string.twinkle(t);
    },
    quality(level) {
      glassFor(level);
      washes[2].visible = level === 'high';
      glints.visible = level !== 'low';
      for (const light of string.lights) light.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

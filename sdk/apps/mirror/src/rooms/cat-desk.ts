// A home desk on a sunny afternoon while the owner is out, and a ginger cat who has claimed it. The robot is the
// pet sitter: it plays light-spot chase, keeps the cat off the keyboard and sends the owner a photo. The cat is
// built here in code (no CC0 cat model was light enough). Metres, the desk's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, merge, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -0.75;
const BACK = -0.6;

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// A sitting ginger cat, facing +z. Returns the parts that move.
function cat() {
  const group = new T.Group();
  const fur = new T.MeshPhysicalMaterial({ color: '#d9843a', roughness: 0.92, sheen: 1, sheenColor: new T.Color('#ffd6a3'), sheenRoughness: 0.6 });
  const cream = new T.MeshPhysicalMaterial({ color: '#f4e2c6', roughness: 0.95, sheen: 1, sheenColor: new T.Color('#fff4e4') });
  const stripes = new T.MeshPhysicalMaterial({ color: '#b5652a', roughness: 0.92, sheen: 0.8, sheenColor: new T.Color('#f3b983') });
  const body = new T.Group();
  group.add(body);
  const haunch = part(body, new T.SphereGeometry(0.085, 32, 24), fur, 0, 0.07, -0.02);
  haunch.scale.set(1, 0.85, 1.12);
  const chest = part(body, new T.SphereGeometry(0.058, 32, 24), fur, 0, 0.135, 0.045);
  chest.scale.set(1, 1.35, 0.95);
  part(body, new T.SphereGeometry(0.04, 24, 16), cream, 0, 0.13, 0.07).scale.set(0.95, 1.3, 0.75);
  // Front legs down to cream paws.
  for (const x of [-0.024, 0.024]) {
    part(body, new T.CylinderGeometry(0.014, 0.016, 0.1, 12), fur, x, 0.06, 0.075);
    part(body, new T.SphereGeometry(0.019, 16, 12), cream, x, 0.012, 0.085).scale.set(1, 0.7, 1.35);
  }
  // The head: ears, muzzle, nose, eyes with slit pupils.
  const head = new T.Group();
  head.position.set(0, 0.215, 0.06);
  body.add(head);
  part(head, new T.SphereGeometry(0.056, 32, 24), fur, 0, 0, 0).scale.set(1.08, 0.95, 1);
  const ears: T.Mesh[] = [];
  for (const side of [-1, 1]) {
    const ear = part(head, new T.ConeGeometry(0.022, 0.045, 12), fur, side * 0.03, 0.05, -0.005);
    ear.rotation.z = -side * 0.35;
    part(ear, new T.ConeGeometry(0.013, 0.03, 10), new T.MeshPhysicalMaterial({ color: '#e7a59a', roughness: 0.8 }), 0, -0.004, 0.006);
    ears.push(ear);
  }
  part(head, new T.SphereGeometry(0.026, 20, 14), cream, 0, -0.018, 0.045).scale.set(1.2, 0.8, 0.9);
  part(head, new T.SphereGeometry(0.0065, 10, 8), new T.MeshPhysicalMaterial({ color: '#d77a7a', roughness: 0.5 }), 0, -0.006, 0.068);
  const eyes: T.Mesh[] = [];
  const iris = new T.MeshPhysicalMaterial({ color: '#a7c94b', roughness: 0.15, clearcoat: 1, emissive: '#3c4f10', emissiveIntensity: 0.4 });
  const pupil = new T.MeshBasicMaterial({ color: '#0b0b0b' });
  for (const side of [-1, 1]) {
    const eye = part(head, new T.SphereGeometry(0.0115, 16, 12), iris, side * 0.022, 0.008, 0.046);
    eye.scale.z = 0.6;
    part(eye, new T.SphereGeometry(0.0115, 12, 10), pupil, 0, 0, 0.004).scale.set(0.22, 0.9, 0.6);
    eyes.push(eye);
  }
  for (const side of [-1, 1]) for (const dy of [-0.004, 0.004]) {
    const whisker = part(head, new T.CylinderGeometry(0.0006, 0.0006, 0.06, 4), new T.MeshBasicMaterial({ color: '#fff7ea' }), side * 0.045, -0.02 + dy, 0.05);
    whisker.rotation.z = Math.PI / 2 + side * dy * 20;
    whisker.castShadow = false;
  }
  // The tail: a chain of segments that curls round the paws and swishes.
  const tail: T.Group[] = [];
  let parent: T.Object3D = body;
  const root = new T.Group();
  root.position.set(0.02, 0.025, -0.1);
  body.add(root);
  parent = root;
  for (let i = 0; i < 9; i++) {
    const joint = new T.Group();
    joint.position.z = i ? -0.022 : 0;
    const seg = part(joint, new T.CylinderGeometry(0.012 - i * 0.0004, 0.0125 - i * 0.0004, 0.026, 10), i % 3 === 2 ? stripes : fur, 0, 0, -0.011);
    seg.rotation.x = Math.PI / 2;
    parent.add(joint);
    tail.push(joint);
    parent = joint;
  }
  part(parent, new T.SphereGeometry(0.011, 12, 10), cream, 0, 0, -0.024);
  return { group, body, head, ears, eyes, tail };
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'cat-desk';
  const props = await pack(ctx, 'rooms/cat-desk.glb');

  box(root, new T.MeshPhysicalMaterial({ map: texture('rooms/cat-desk-floor.webp', [5, 5]), roughness: 0.5 }), 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  const sage = surface('#a7b8a0', 0.92);
  box(root, sage, 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  // A window on the left with a sunny garden, its light falling across the desk.
  const garden = document.createElement('canvas');
  garden.width = garden.height = 256;
  const g = garden.getContext('2d')!;
  const sky = g.createLinearGradient(0, 0, 0, 256);
  sky.addColorStop(0, '#9fcbe6');
  sky.addColorStop(0.65, '#f7f0dd');
  g.fillStyle = sky;
  g.fillRect(0, 0, 256, 256);
  g.filter = 'blur(6px)';
  for (let i = 0; i < 9; i++) {
    g.fillStyle = ['#7fa66b', '#9bc07f', '#5e8a56'][i % 3];
    g.beginPath();
    g.ellipse(i * 34, 200 + 14 * Math.sin(i), 34, 50, 0, 0, 2 * Math.PI);
    g.fill();
  }
  const view = new T.CanvasTexture(garden);
  view.colorSpace = T.SRGBColorSpace;
  panel(root, view, 0.9, 0.85, -1.35, 0.45, BACK + 0.01, { glow: 1.3, roughness: 1 });
  const trim = surface('#f3efe6', 0.6);
  for (const dx of [-0.45, 0, 0.45]) box(root, trim, 0.035, 0.9, 0.05, -1.35 + dx, 0.45, BACK + 0.03);
  for (const y of [0.02, 0.88]) box(root, trim, 0.95, 0.035, 0.06, -1.35, y, BACK + 0.03);
  // The owner's photo of the cat on the wall.
  const portrait = document.createElement('canvas');
  portrait.width = 96;
  portrait.height = 120;
  const p = portrait.getContext('2d')!;
  p.fillStyle = '#efe5d2';
  p.fillRect(0, 0, 96, 120);
  p.fillStyle = '#d9843a';
  p.beginPath(); p.ellipse(48, 80, 30, 26, 0, 0, 2 * Math.PI); p.fill();
  p.beginPath(); p.arc(48, 46, 20, 0, 2 * Math.PI); p.fill();
  p.beginPath(); p.moveTo(30, 36); p.lineTo(34, 18); p.lineTo(42, 30); p.fill();
  p.beginPath(); p.moveTo(66, 36); p.lineTo(62, 18); p.lineTo(54, 30); p.fill();
  p.fillStyle = '#2a2a2a';
  p.font = '600 11px Georgia, serif';
  p.fillText('Biscuit', 28, 114);
  const photo = new T.CanvasTexture(portrait);
  photo.colorSpace = T.SRGBColorSpace;
  box(root, surface('#2b2b2b', 0.5), 0.2, 0.25, 0.015, 0.3, 0.42, BACK + 0.01);
  panel(root, photo, 0.17, 0.215, 0.3, 0.42, BACK + 0.019);

  // The desk.
  const top = new T.MeshPhysicalMaterial({ map: texture('rooms/cat-desk-top.webp', [2, 0.6]), color: '#d7c3a4', roughness: 0.45, clearcoat: 0.3 });
  box(root, top, 1.8, 0.035, 0.74, 0, -0.0175, -0.02, 0.008);
  for (const x of [-0.86, 0.86]) for (const z of [-0.34, 0.3]) box(root, surface('#2a2a2a', 0.4, 0.6), 0.03, -FLOOR - 0.035, 0.03, x, (FLOOR - 0.035) / 2, z);

  // The laptop, a plant, books, the cat's basket and a yarn ball.
  const laptop = place(props, root, 'classic_laptop', 0.48, 0, -0.18, 0.5, -0.35);
  if (laptop) footprint(laptop, 0.65, 0.44);
  place(props, root, 'potted_plant_04', -0.8, 0, -0.25, 1.1);
  place(props, root, 'book_encyclopedia_set_01', -0.65, 0, -0.3, 1, 0.1);
  const bed = place(props, root, 'wicker_basket_01', -0.72, 0, 0.12, 0.9, 0.3);
  if (bed) part(bed, new T.CylinderGeometry(0.13, 0.13, 0.03, 32), new T.MeshPhysicalMaterial({ color: '#c8d7e6', roughness: 0.95, sheen: 1 }), 0, 0.05, 0).scale.z = 0.75;
  const yarn = new T.Group();
  yarn.position.set(0.05, 0.035, 0.22);
  const wool = new T.MeshPhysicalMaterial({ color: '#d94f70', roughness: 0.95, sheen: 1, sheenColor: new T.Color('#ffb3c6') });
  part(yarn, new T.SphereGeometry(0.035, 24, 18), wool, 0, 0, 0);
  for (let i = 0; i < 5; i++) {
    const strand = part(yarn, new T.TorusGeometry(0.0355, 0.0025, 6, 40), wool, 0, 0, 0);
    strand.rotation.set(i * 0.7, i * 1.1, 0);
  }
  const loose = new T.CatmullRomCurve3([new T.Vector3(0.03, -0.03, 0), new T.Vector3(0.12, -0.034, 0.05), new T.Vector3(0.2, -0.034, -0.02), new T.Vector3(0.3, -0.034, 0.04)]);
  part(yarn, new T.TubeGeometry(loose, 40, 0.0025, 6), wool, 0, 0, 0);
  root.add(yarn);
  footprint(yarn, 0.07, 0.07, true);
  const note = sign([
    { text: 'Biscuit · fed at 1 pm', size: 0.011, weight: 600, color: '#3a3326' },
    { text: 'Back at 6! Jo x', size: 0.011, color: '#3a3326' },
  ], { width: 0.1, height: 0.06, background: '#fbe78a', padding: 0.008 });
  const sticky = panel(root, note, 0.1, 0.06, -0.3, 0.0015, 0.24, { roughness: 0.9 });
  sticky.rotation.set(-Math.PI / 2, 0, 0.12);

  // Biscuit, sitting on the desk between the robot and the laptop, half facing it.
  const biscuit = cat();
  biscuit.group.position.set(0.12, 0, -0.1);
  biscuit.group.scale.setScalar(0.85);
  biscuit.group.rotation.y = -1.15;
  root.add(biscuit.group);
  footprint(biscuit.group, 0.18, 0.22, true, 0.38);

  let blink = 3;
  // What the moment says she is doing (pet/cat): she settles low with her eyes shut when asleep, and watches
  // quickly when chasing.
  let mood = 'sitting';
  let settle = 0;
  merge(root, [biscuit.group]);
  return {
    root,
    sky: '#dfe8ee',
    exposure: 1.05,
    environment: { url: 'rooms/cat-desk.hdr', intensity: 0.5, rotation: 2.4 },
    sun: { color: '#ffe7c4', intensity: 22, position: [-3, 2.2, 1.2], target: [-0.1, 0, -0.1], angle: 0.25, penumbra: 0.3, panes: true },
    topics: ['pet/cat'],
    onTopic(_topic, message) {
      const state = (message as { state?: unknown })?.state;
      if (typeof state === 'string') mood = state;
    },
    update(t, dt) {
      settle += ((mood === 'asleep' || mood === 'tired' ? 1 : 0) - settle) * Math.min(1, dt * 1.5);
      biscuit.group.scale.y = 0.85 * (1 - 0.22 * settle);
      // Breathing, a lazy tail, ears that twitch and a slow look around (toward the robot now and then).
      biscuit.body.scale.y = 1 + 0.012 * Math.sin(t * 2.1);
      biscuit.tail.forEach((joint, i) => {
        joint.rotation.y = (i ? 0.22 : 0.9) + 0.18 * Math.sin(t * 1.4 - i * 0.5);
        joint.rotation.x = i ? -0.05 : 0.25;
      });
      const quick = mood === 'chasing' || mood === 'bored' ? 4 : 1;
      biscuit.head.rotation.y = (1 - settle) * (0.5 * Math.sin(t * 0.23 * quick) + 0.25 * Math.sin(t * 0.61 * quick));
      biscuit.head.rotation.x = 0.08 * Math.sin(t * 0.4);
      biscuit.ears.forEach((ear, i) => { ear.rotation.x = Math.max(0, Math.sin(t * 0.9 + i * 2.5) - 0.9) * 3; });
      blink -= dt;
      const shut = blink < 0.12;
      if (blink < 0) blink = 2.5 + 3 * T.MathUtils.seededRandom(Math.floor(t));
      biscuit.eyes.forEach(eye => { eye.scale.y = shut || settle > 0.6 ? 0.15 : 1; });
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

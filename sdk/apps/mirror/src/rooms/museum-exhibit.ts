// A gallery room in a small museum. The robot is the guide on a white plinth beside one painting: "Harbour at
// Dusk" by Clara Vos, 1889, an invented painter so the story the robot tells is ours to write. The painting is
// drawn here stroke by stroke in an impressionist hand. Metres, the plinth's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, merge, panel, part, release, sign, surface } from './kit.ts';

const FLOOR = -1.0;
const BACK = -0.75;

/** What the placard says, the same facts the moments' starter code tells. */
export const PAINTING = { title: 'Harbour at Dusk', artist: 'Clara Vos', year: 1889, detail: 'one red sail' };

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// The painting: a harbour at dusk in short, thick strokes. Seeded, so it is the same painting every time.
function painting() {
  const W = 640, H = 480;
  const canvas = document.createElement('canvas');
  canvas.width = W;
  canvas.height = H;
  const c = canvas.getContext('2d')!;
  const rnd = (i: number) => T.MathUtils.seededRandom(i * 7.13 + 11);
  let n = 0;
  const strokes = (count: number, area: (r1: number, r2: number) => [number, number], colour: (r: number, y: number) => string, size: number) => {
    for (let i = 0; i < count; i++) {
      const [x, y] = area(rnd(n++), rnd(n++));
      c.strokeStyle = colour(rnd(n++), y / H);
      c.lineWidth = size * (0.6 + rnd(n++));
      c.lineCap = 'round';
      const a = (rnd(n++) - 0.5) * 0.7, l = size * (1.5 + 2 * rnd(n++));
      c.beginPath();
      c.moveTo(x - Math.cos(a) * l, y - Math.sin(a) * l);
      c.lineTo(x + Math.cos(a) * l, y + Math.sin(a) * l);
      c.stroke();
    }
  };
  // Sky: violet high up, rose and gold near the horizon.
  const sky = c.createLinearGradient(0, 0, 0, H * 0.55);
  sky.addColorStop(0, '#4b4a7a');
  sky.addColorStop(0.6, '#d98a7a');
  sky.addColorStop(1, '#f4c46a');
  c.fillStyle = sky;
  c.fillRect(0, 0, W, H);
  strokes(900, (a, b) => [a * W, b * H * 0.55], (r, y) => `hsl(${250 - y * 230 + r * 20}, ${45 + r * 20}%, ${45 + y * 35 + r * 10}%)`, 6);
  // The low sun and its glow.
  strokes(120, (a, b) => [W * 0.62 + (a - 0.5) * 70, H * 0.47 + (b - 0.5) * 40], r => `hsl(${40 + r * 10}, 95%, ${70 + r * 15}%)`, 5);
  // Far town and quay along the horizon.
  strokes(260, (a, b) => [a * W, H * 0.5 + b * 26], r => `hsl(${20 + r * 40}, 30%, ${22 + r * 18}%)`, 5);
  // Water: the sky's colours broken into horizontal dabs, a gold path under the sun.
  strokes(1300, (a, b) => [a * W, H * 0.56 + b * H * 0.44], (r, y) => `hsl(${230 - (y - 0.56) * 200 + r * 30}, ${40 + r * 20}%, ${30 + r * 25}%)`, 5);
  strokes(260, (a, b) => [W * 0.62 + (a - 0.5) * (60 + b * 200), H * 0.56 + b * H * 0.44], r => `hsl(${42 + r * 10}, 90%, ${60 + r * 20}%)`, 4);
  // Boats: dark hulls, masts and pale sails, and one red sail, the detail to look for.
  const boats = [[0.18, 0.66, '#e9dcc6'], [0.34, 0.72, '#d8cdb8'], [0.82, 0.69, '#efe4cf'], [0.47, 0.63, '#c9402e']] as const;
  for (const [bx, by, sail] of boats) {
    const x = bx * W, y = by * H;
    c.fillStyle = '#2a2230';
    c.beginPath(); c.moveTo(x - 34, y); c.lineTo(x + 34, y); c.lineTo(x + 24, y + 12); c.lineTo(x - 24, y + 12); c.fill();
    c.strokeStyle = '#2a2230';
    c.lineWidth = 3;
    c.beginPath(); c.moveTo(x, y); c.lineTo(x, y - 70); c.stroke();
    c.fillStyle = sail;
    c.beginPath(); c.moveTo(x + 3, y - 66); c.lineTo(x + 3, y - 6); c.lineTo(x + 40, y - 8); c.fill();
    strokes(14, (a, b) => [x + 6 + a * 28, y - 60 + b * 50], r => sail === '#c9402e' ? `hsl(${6 + r * 8}, 70%, ${42 + r * 12}%)` : `hsl(40, 30%, ${80 + r * 10}%)`, 3);
  }
  // A lantern on the quay.
  strokes(30, (a, b) => [W * 0.08 + a * 16, H * 0.52 + b * 10], r => `hsl(${45 + r * 10}, 100%, ${70 + r * 20}%)`, 3);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  map.anisotropy = 8;
  return map;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'museum-exhibit';

  const parquet = new T.MeshPhysicalMaterial({ map: texture('rooms/museum-exhibit-floor.webp', [5, 5]), roughness: 0.4, clearcoat: 0.35 });
  box(root, parquet, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  box(root, surface('#8f8a84', 0.95), 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  box(root, surface('#e8e3da', 0.6), 10, 0.12, 0.03, 0, FLOOR + 0.06, BACK + 0.01);

  // The painting in a gilded frame, hung at eye height to the right of the robot.
  const art = new T.Group();
  art.position.set(0.12, 0.22, BACK + 0.02);
  const gold = new T.MeshPhysicalMaterial({ color: '#c9a256', roughness: 0.28, metalness: 1, clearcoat: 0.4 });
  const W = 0.6, H = 0.45, F = 0.055;
  for (const [w, h, x, y] of [[W + 2 * F, F, 0, (H + F) / 2], [W + 2 * F, F, 0, -(H + F) / 2], [F, H, -(W + F) / 2, 0], [F, H, (W + F) / 2, 0]] as const) {
    box(art, gold, w, h, 0.05, x, y, 0.025, 0.01);
    box(art, surface('#7a5a2a', 0.4, 0.8), w - 0.02, h - 0.02, 0.06, x, y, 0.024).scale.set(1, 1, 0.9);
  }
  panel(art, painting(), W, H, 0, 0, 0.012, { roughness: 0.75 });
  root.add(art);
  // The placard beside it.
  const placard = sign([
    { text: PAINTING.artist, size: 0.016, weight: 700, color: '#2a2622' },
    { text: `${PAINTING.title}, ${PAINTING.year}`, size: 0.013, color: '#2a2622', font: 'Georgia, "Times New Roman", serif' },
    { text: 'Oil on canvas', size: 0.011, color: '#5a544c' },
    { text: 'Look for the red sail.', size: 0.011, color: '#5a544c' },
  ], { width: 0.15, height: 0.09, background: '#f3efe7', padding: 0.01 });
  panel(root, placard, 0.15, 0.09, 0.3, -0.16, BACK + 0.01);
  // A picture light over the frame.
  const brass = new T.MeshPhysicalMaterial({ color: '#b8924f', roughness: 0.3, metalness: 1 });
  part(root, new T.CylinderGeometry(0.016, 0.016, 0.4, 20), brass, 0.12, 0.53, BACK + 0.12).rotation.z = Math.PI / 2;
  part(root, new T.CylinderGeometry(0.008, 0.008, 0.12, 8), brass, 0.12, 0.52, BACK + 0.06).rotation.x = Math.PI / 2;
  const wash = new T.SpotLight('#fff1d8', ctx.hdr ? 5 : 2.5, 1.6, 0.9, 0.7, 2);
  wash.position.set(0.12, 0.52, BACK + 0.18);
  wash.target.position.set(0.12, 0.15, BACK);
  root.add(wash, wash.target);

  // The robot's plinth, a rope barrier in front of the painting and a bench behind the visitor's spot.
  const plaster = new T.MeshPhysicalMaterial({ color: '#f2efe9', roughness: 0.6 });
  box(root, plaster, 0.5, -FLOOR, 0.5, -0.42, FLOOR / 2, -0.1, 0.01);
  const red = new T.MeshPhysicalMaterial({ color: '#8c1f2a', roughness: 0.6, sheen: 1, sheenColor: new T.Color('#d9505e') });
  for (const x of [-0.05, 0.75]) {
    part(root, new T.CylinderGeometry(0.02, 0.02, 0.9, 16), brass, x, FLOOR + 0.45, 0.1);
    part(root, new T.CylinderGeometry(0.1, 0.11, 0.03, 24), brass, x, FLOOR + 0.015, 0.1);
    part(root, new T.SphereGeometry(0.03, 16, 12), brass, x, FLOOR + 0.92, 0.1);
  }
  const rope = new T.CatmullRomCurve3([new T.Vector3(-0.05, FLOOR + 0.86, 0.1), new T.Vector3(0.35, FLOOR + 0.7, 0.1), new T.Vector3(0.75, FLOOR + 0.86, 0.1)]);
  part(root, new T.TubeGeometry(rope, 32, 0.014, 10), red, 0, 0, 0);
  // The museum's hall sign on the left.
  const hall = sign([{ text: 'Room 7', size: 0.03, weight: 300, color: '#f3efe7' }, { text: 'Painters of the Coast', size: 0.018, color: '#e3ddd2' }],
    { width: 0.3, height: 0.1, padding: 0.012 });
  panel(root, hall, 0.3, 0.1, -1.0, 0.32, BACK + 0.01, { transparent: true });

  let closing = false, dim = 1;
  merge(root, []);
  return {
    root,
    sky: '#2a2826',
    exposure: 1.0,
    environment: { url: 'rooms/museum-exhibit.hdr', intensity: 0.35, rotation: 1 },
    sun: { color: '#fff4e2', intensity: 12, position: [0.6, 2.6, 1.4], target: [-0.2, 0, -0.3], angle: 0.42, penumbra: 0.7 },
    // When the museum closes (museum/closing), the picture light fades down.
    topics: ['museum/closing'],
    onTopic(_topic, message) {
      closing = typeof (message as { in_min?: unknown })?.in_min === 'number';
    },
    update(_t, dt) {
      dim += ((closing ? 0.25 : 1) - dim) * Math.min(1, dt * 0.8);
      wash.intensity = (ctx.hdr ? 5 : 2.5) * dim;
    },
    quality(level) {
      wash.visible = level !== 'low';
    },
    dispose() {
      release(root);
    },
  };
}

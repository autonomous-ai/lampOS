// The front desk of a creative studio. The robot greets visitors from the reception counter; behind it are the
// studio's backlit name, the directory and the opening hours, a lounge on the right and tall windows on the left.
// Metres, the counter's top at y = 0.
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, footprint, pack, panel, part, place, release, sign, surface } from './kit.ts';

const FLOOR = -1.02;
const BACK = -1.35;

export const DIRECTORY = [
  ['Studio A', 'Ground floor, on the left'],
  ['Studio B', 'Upstairs, first door'],
  ['Edit suite', 'End of the hall'],
  ['Café', 'Ground floor, on the right'],
];
export const HOURS = ['Mon–Fri  9:00–18:00', 'Saturday  10:00–16:00', 'Sunday  closed'];

function texture(url: string, repeat: [number, number]) {
  const map = new T.TextureLoader().load(url);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

// A garden courtyard through the glass, bright and soft.
function courtyard() {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = 512;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, 512);
  sky.addColorStop(0, '#bcd8ea');
  sky.addColorStop(0.7, '#fbf6ea');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, 512);
  ctx.filter = 'blur(10px)';
  for (let i = 0; i < 14; i++) {
    ctx.fillStyle = ['#7fa37a', '#9bbf87', '#5f8a63'][i % 3];
    ctx.beginPath();
    ctx.ellipse(i * 40 + 10 * Math.sin(i), 330 + 30 * Math.cos(i * 1.7), 60, 90, 0, 0, 2 * Math.PI);
    ctx.fill();
  }
  ctx.fillStyle = '#d8d0c2';
  ctx.fillRect(0, 440, 512, 72);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return map;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'studio-front-desk';
  const props = await pack(ctx, 'rooms/studio-front-desk.glb');

  // Herringbone oak, warm white walls, one deep terracotta wall behind the desk.
  const floor = new T.MeshPhysicalMaterial({ map: texture('rooms/studio-front-desk-floor.webp', [5, 5]), roughness: 0.5, clearcoat: 0.25, clearcoatRoughness: 0.35 });
  box(root, floor, 10, 0.04, 10, 0, FLOOR - 0.02, 0).castShadow = false;
  const white = surface('#f3eee6', 0.92);
  box(root, white, 10, 4, 0.06, 0, FLOOR + 2, BACK - 0.03).castShadow = false;
  const feature = surface('#b8644a', 0.88);
  box(root, feature, 2.4, 2.9, 0.04, -0.2, FLOOR + 1.45, BACK + 0.005).castShadow = false;
  // Tall windows on the left.
  const glass = panel(root, courtyard(), 2.4, 2.4, -2.36, FLOOR + 1.45, -0.1, { glow: 1.3, roughness: 1 });
  glass.rotation.y = Math.PI / 2;
  box(root, white, 0.06, 4, 6, -2.4, FLOOR + 2, BACK + 3).castShadow = false;
  const mullion = surface('#2a2a2a', 0.45, 0.5);
  for (const dz of [-1.2, -0.4, 0.4, 1.2]) box(root, mullion, 0.05, 2.46, 0.04, -2.33, FLOOR + 1.45, -0.1 + dz);

  // The studio's name, backlit on the feature wall.
  const name = sign([
    { text: 'NORTH LIGHT', size: 0.13, weight: 300, color: '#fff4e2', font: 'Georgia, "Times New Roman", serif' },
    { text: 'S T U D I O', size: 0.05, weight: 500, color: '#f9dfc4' },
  ], { width: 1.2, height: 0.3, padding: 0.02, align: 'center' });
  panel(root, name, 1.2, 0.3, -0.2, 1.05, BACK + 0.03, { glow: 1.5, transparent: true });
  // The directory and the opening hours, on brass plaques at eye height.
  const directory = sign([
    { text: 'Directory', size: 0.032, weight: 700, color: '#2c2016' },
    ...DIRECTORY.map(([where, how]) => ({ text: `${where}  —  ${how}`, size: 0.022, color: '#3b2c1f' })),
  ], { width: 0.5, height: 0.2, background: '#d9b679', padding: 0.02, radius: 0.008 });
  panel(root, directory, 0.5, 0.2, 1.3, 0.62, BACK + 0.01, { roughness: 0.35 });
  const hours = sign([
    { text: 'Opening hours', size: 0.03, weight: 700, color: '#2c2016' },
    ...HOURS.map(text => ({ text, size: 0.024, color: '#3b2c1f' })),
  ], { width: 0.36, height: 0.18, background: '#d9b679', padding: 0.02, radius: 0.008 });
  panel(root, hours, 0.36, 0.18, 1.3, 0.34, BACK + 0.01, { roughness: 0.35 });

  // The reception counter: an oak top and a fluted front.
  const oak = new T.MeshPhysicalMaterial({ map: texture('rooms/studio-front-desk-top.webp', [2, 0.6]), roughness: 0.45, clearcoat: 0.4, clearcoatRoughness: 0.3 });
  box(root, oak, 2.2, 0.04, 0.7, 0.0, -0.02, 0, 0.01);
  const pale = new T.MeshPhysicalMaterial({ map: texture('rooms/studio-front-desk-top.webp', [0.2, 1.5]), color: '#e9dccb', roughness: 0.6 });
  box(root, surface('#ddd2c3', 0.7), 2.1, -FLOOR - 0.04, 0.6, 0, (FLOOR - 0.04) / 2, -0.04);
  for (let i = 0; i < 52; i++) {
    const flute = part(root, new T.CylinderGeometry(0.019, 0.019, -FLOOR - 0.1, 12, 1, false, -Math.PI / 2, Math.PI), pale,
      -1.02 + i * 0.04, (FLOOR - 0.04) / 2 + 0.02, 0.26);
    flute.castShadow = false;
  }
  const plinth = surface('#3a3330', 0.6);
  box(root, plinth, 2.12, 0.06, 0.6, 0, FLOOR + 0.03, -0.02);

  // On the counter: a sign-in tablet, a vase, a framed print, the stapler.
  const tablet = new T.Group();
  tablet.position.set(0.42, 0, 0.12);
  tablet.rotation.y = -0.3;
  part(tablet, new T.CylinderGeometry(0.035, 0.045, 0.01, 24), surface('#d8d8d8', 0.3, 1), 0, 0.005, 0);
  const screen = new T.Group();
  screen.position.set(0, 0.09, 0);
  screen.rotation.x = -0.45;
  box(screen, surface('#18191b', 0.3, 0.2), 0.2, 0.15, 0.008, 0, 0, 0, 0.006);
  const welcome = sign([
    { text: 'Welcome', size: 0.03, weight: 600, color: '#fdf6ec' },
    { text: 'Sign in for your visit', size: 0.014, color: '#e6dccd' },
    { text: 'Tap to start', size: 0.012, weight: 700, color: '#ffcfa3' },
  ], { width: 0.186, height: 0.136, background: '#28323f', padding: 0.016, radius: 0.006 });
  panel(screen, welcome, 0.186, 0.136, 0, 0, 0.0045, { glow: 1.1, roughness: 0.25 });
  part(tablet, new T.CylinderGeometry(0.006, 0.006, 0.08, 8), surface('#d8d8d8', 0.3, 1), 0, 0.045, -0.01);
  tablet.add(screen);
  root.add(tablet);
  footprint(tablet, 0.12, 0.12, true);
  const vase = place(props, root, 'ceramic_vase_03', 0.86, 0, -0.12, 0.85);
  if (vase) footprint(vase, 0.1, 0.1, true);
  place(props, root, 'ceramic_vase_01', 0.98, 0, -0.05, 0.6);
  place(props, root, 'standing_picture_frame_02', 0.12, 0, -0.2, 0.9, 0.2);
  place(props, root, 'vintage_stapler', -0.05, 0, 0.02, 0.85, 0.4);
  const cards = box(root, surface('#f6f1e7', 0.85), 0.09, 0.012, 0.055, -0.75, 0.006, 0.18, 0.002);
  cards.rotation.y = 0.2;

  // The lounge on the right, a tree by the window, the receptionist's stool behind the counter.
  place(props, root, 'Sofa_01', 1.75, FLOOR, BACK + 0.45, 1);
  place(props, root, 'modern_coffee_table_01', 1.75, FLOOR, BACK + 1.25, 0.9, Math.PI / 2);
  place(props, root, 'mid_century_lounge_chair', 2.95, FLOOR, BACK + 1.1, 0.95, -1.9);
  place(props, root, 'pachira_aquatica_01', -1.85, FLOOR, BACK + 0.55, 1.05);
  place(props, root, 'bar_chair_round_01', 0.55, FLOOR, -0.75, 1, 0.4);

  // Two pendants over the counter with warm bulbs.
  const lights: T.PointLight[] = [];
  const shades: T.Object3D[] = [];
  const lamp = props.getObjectByName('modern_ceiling_lamp_01_prop');
  for (const x of [-0.5, 0.55]) {
    const shade = lamp?.clone();
    if (!shade) continue;
    shade.position.set(x, 0.72, -0.08);
    shade.scale.setScalar(0.85);
    shade.traverse(child => { if (child instanceof T.Mesh) child.castShadow = false; });
    root.add(shade);
    shades.push(shade);
    const glow = new T.PointLight('#ffd6a0', ctx.hdr ? 1.4 : 0.8, 3, 2);
    glow.position.set(x, 0.74, -0.08);
    root.add(glow);
    lights.push(glow);
  }
  // The feature wall's own warm wash from below the name.
  const wash = new T.SpotLight('#ffcf9c', ctx.hdr ? 6 : 3, 3, 0.6, 0.8, 2);
  wash.position.set(-0.2, 0.2, BACK + 0.6);
  wash.target.position.set(-0.2, 1.4, BACK);
  root.add(wash, wash.target);

  return {
    root,
    sky: '#e6edf0',
    exposure: 1.05,
    environment: { url: 'rooms/studio-front-desk.hdr', intensity: 0.55, rotation: 0.6 },
    sun: { color: '#fff3e0', intensity: 20, position: [-4.2, 2.6, 0.6], target: [-0.3, 0, -0.3], angle: 0.26, penumbra: 0.4, panes: true },
    update(t) {
      // The pendants turn a little in the air from the door.
      shades.forEach((shade, i) => { shade.rotation.y = 0.02 * Math.sin(0.4 * t + i); });
    },
    quality(level) {
      wash.visible = level !== 'low';
      for (const light of lights) light.visible = level !== 'low' || light === lights[0];
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

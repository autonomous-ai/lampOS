// Poker night: friends round a felt table under one warm pendant, late in the evening. The robot stands in the middle
// of the table, where it can turn to each player (sdk/scenes/poker-night.json puts the four seats in front of it,
// 45° and 15° to each side). Chips, cards and the pot sit in the light; the room falls away into dark panelling.
// Metres, the felt at y = 0, the robot at (-0.42, 0, -0.1).
import * as T from 'three';
import type { RoomBuild, RoomContext } from './index.ts';
import { box, copy, footprint, glass as seeThrough, merge, pack, part, place, release, surface } from './kit.ts';

const FLOOR = -0.75;
const CX = -0.42, CZ = -0.1;          // the table's centre is where the robot stands
const R = 0.78;                       // the felt's radius
/** The seats' directions from the robot, as the scene file's cards/turn "yaw" says them. */
export const SEATS = [-45, -15, 15, 45];

function texture(url: string, repeat: [number, number], colour = true) {
  const map = new T.TextureLoader().load(url);
  if (colour) map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.set(...repeat);
  map.anisotropy = 8;
  return map;
}

function canvas(w: number, h: number, draw: (ctx: CanvasRenderingContext2D) => void) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  draw(c.getContext('2d')!);
  const map = new T.CanvasTexture(c);
  map.colorSpace = T.SRGBColorSpace;
  map.anisotropy = 4;
  return map;
}

// A clay chip's edge: the base colour broken by six white inserts.
function chipEdge(colour: string) {
  return canvas(256, 16, ctx => {
    ctx.fillStyle = colour;
    ctx.fillRect(0, 0, 256, 16);
    ctx.fillStyle = '#f4efe6';
    for (let i = 0; i < 6; i++) ctx.fillRect(i * 256 / 6 + 10, 0, 16, 16);
  });
}

function chipFace(colour: string) {
  return canvas(64, 64, ctx => {
    ctx.fillStyle = colour;
    ctx.fillRect(0, 0, 64, 64);
    ctx.strokeStyle = '#f4efe6';
    ctx.lineWidth = 5;
    ctx.setLineDash([7, 9]);
    ctx.beginPath();
    ctx.arc(32, 32, 27, 0, Math.PI * 2);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(32, 32, 17, 0, Math.PI * 2);
    ctx.stroke();
  });
}

function cardFace(rank: string, suit: string) {
  const red = suit === '♥' || suit === '♦';
  return canvas(128, 180, ctx => {
    ctx.fillStyle = '#fbf8f1';
    ctx.fillRect(0, 0, 128, 180);
    ctx.fillStyle = red ? '#c0262d' : '#1d1d22';
    ctx.font = '700 34px Georgia, serif';
    ctx.fillText(rank, 10, 40);
    ctx.font = '30px Georgia, serif';
    ctx.fillText(suit, 12, 72);
    ctx.font = '84px Georgia, serif';
    ctx.textAlign = 'center';
    ctx.fillText(suit, 70, 132);
  });
}

const cardBack = () => canvas(128, 180, ctx => {
  ctx.fillStyle = '#f4efe6';
  ctx.fillRect(0, 0, 128, 180);
  ctx.fillStyle = '#9b2226';
  ctx.fillRect(8, 8, 112, 164);
  ctx.strokeStyle = '#f4efe6';
  ctx.lineWidth = 2;
  for (let i = -180; i < 180; i += 12) {
    ctx.beginPath();
    ctx.moveTo(8 + i, 8);
    ctx.lineTo(8 + i + 164, 172);
    ctx.moveTo(120 - i, 8);
    ctx.lineTo(120 - i - 164, 172);
    ctx.stroke();
  }
});

// A soft round pool of brighter felt under the pendant, painted into the cloth so it reads on every quality level.
function feltLight() {
  return canvas(256, 256, ctx => {
    const g = ctx.createRadialGradient(128, 128, 10, 128, 128, 128);
    g.addColorStop(0, '#ffffff');
    g.addColorStop(0.55, '#c9c9c9');
    g.addColorStop(1, '#6e6e6e');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 256, 256);
  });
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'poker-night';
  const props = await pack(ctx, 'rooms/poker-night.glb');

  // The room: an old plank floor, dark panelled walls behind and to the left, a rug under the table.
  const floor = new T.MeshPhysicalMaterial({ map: texture('rooms/poker-night-floor.webp', [4, 4]), roughness: 0.62 });
  box(root, floor, 12, 0.04, 12, 0, FLOOR - 0.02, 0).castShadow = false;
  const panelling = new T.MeshPhysicalMaterial({ map: texture('rooms/poker-night-wall.webp', [3, 1.2]), color: '#6d5a48', roughness: 0.7 });
  box(root, panelling, 9, 3.2, 0.06, 0, FLOOR + 1.6, -1.75).castShadow = false;
  const side = box(root, panelling, 0.06, 3.2, 7, -2.5, FLOOR + 1.6, 1.2);
  side.castShadow = false;
  const rug = new T.Mesh(new T.CircleGeometry(1.9, 64), new T.MeshPhysicalMaterial({ color: '#5a1f1f', roughness: 0.95, sheen: 0.6, sheenColor: new T.Color('#a54a3a') }));
  rug.rotation.x = -Math.PI / 2;
  rug.position.set(CX, FLOOR + 0.002, CZ + 0.3);
  rug.receiveShadow = true;
  root.add(rug);

  // The table: green felt in a padded leather rail on a dark wooden apron and pedestal.
  const felt = new T.MeshPhysicalMaterial({
    map: texture('rooms/poker-night-top.webp', [3, 3]), color: '#1f6b47', roughness: 0.96,
    sheen: 1, sheenRoughness: 0.6, sheenColor: new T.Color('#4fae7c'), aoMap: feltLight(), aoMapIntensity: 0.6,
  });
  const cloth = new T.Mesh(new T.CircleGeometry(R, 96), felt);
  cloth.geometry.setAttribute('uv1', cloth.geometry.getAttribute('uv'));
  cloth.rotation.x = -Math.PI / 2;
  cloth.position.set(CX, -0.002, CZ);
  cloth.receiveShadow = true;
  root.add(cloth);
  const leather = new T.MeshPhysicalMaterial({
    map: texture('rooms/poker-night-rail.webp', [8, 1]), color: '#4a2a1a', roughness: 0.42, clearcoat: 0.5, clearcoatRoughness: 0.35,
  });
  const rail = part(root, new T.TorusGeometry(R + 0.055, 0.055, 24, 128), leather, CX, 0.012, CZ);
  rail.rotation.x = Math.PI / 2;
  rail.scale.z = 0.62;
  const walnut = surface('#2b1a10', 0.45);
  walnut.clearcoat = 0.6;
  part(root, new T.CylinderGeometry(R + 0.1, R + 0.06, 0.09, 96), walnut, CX, -0.05, CZ);
  part(root, new T.CylinderGeometry(0.12, 0.16, -FLOOR - 0.1, 32), walnut, CX, FLOOR / 2 - 0.05, CZ).castShadow = false;
  part(root, new T.CylinderGeometry(0.42, 0.46, 0.05, 48), walnut, CX, FLOOR + 0.025, CZ);

  // Chairs at the four seats, pushed back from the rail and turned to the robot.
  for (const yaw of SEATS) {
    const a = T.MathUtils.degToRad(yaw);
    const r = R + 0.42;
    const chair = copy(props, root, 'dining_chair_02', CX + r * Math.sin(a), FLOOR, CZ + r * Math.cos(a), 1, a + Math.PI);
    if (chair) footprint(chair, 0.5, 0.5, false, 0.35);
  }

  // Chips: a stack or three before each seat, the pot in front of the robot, a rack on its other side.
  const colours = ['#b3262b', '#1f4fa0', '#1e1e22', '#2f8a4c', '#e9e1d2'];
  const chipGeo = new T.CylinderGeometry(0.02, 0.02, 0.0034, 32);
  const chipMats = colours.map(c => [
    new T.MeshPhysicalMaterial({ map: chipEdge(c), roughness: 0.5, clearcoat: 0.3 }),
    new T.MeshPhysicalMaterial({ map: chipFace(c), roughness: 0.45, clearcoat: 0.3 }),
    new T.MeshPhysicalMaterial({ map: chipFace(c), roughness: 0.45, clearcoat: 0.3 }),
  ]);
  const chips = new T.Group();
  const stack = (x: number, z: number, colour: number, n: number, lean = 0) => {
    for (let i = 0; i < n; i++) {
      const chip = new T.Mesh(chipGeo, chipMats[colour]);
      chip.position.set(x + Math.sin(i * 2.3) * 0.0012 + lean * i, 0.0017 + i * 0.0034, z + Math.cos(i * 1.7) * 0.0012);
      chip.rotation.y = i * 0.7;
      chip.castShadow = chip.receiveShadow = true;
      chips.add(chip);
    }
  };
  SEATS.forEach((yaw, s) => {
    const a = T.MathUtils.degToRad(yaw);
    const r = R - 0.16;
    for (let k = 0; k < 3; k++) {
      const da = (k - 1) * 0.075;
      stack(CX + r * Math.sin(a + da), CZ + r * Math.cos(a + da), (s + k) % 4, 6 + ((s * 5 + k * 3) % 9));
    }
  });
  // The pot: a loose pile, some chips lying flat and tilted.
  for (let i = 0; i < 26; i++) {
    const chip = new T.Mesh(chipGeo, chipMats[i % 5]);
    const a = i * 2.4, d = 0.015 + 0.05 * Math.sqrt(i / 26);
    chip.position.set(CX + 0.03 + d * Math.cos(a), 0.002 + (i % 3) * 0.0035, CZ + 0.27 + d * Math.sin(a) * 0.8);
    chip.rotation.set(0.12 * Math.sin(i), a, 0.12 * Math.cos(i * 1.3));
    chip.castShadow = chip.receiveShadow = true;
    chips.add(chip);
  }
  // Each colour's chips draw as one instanced mesh (three draws: edge, top, bottom) instead of three draws a chip.
  for (const mats of chipMats) {
    const mine = chips.children.filter(c => (c as T.Mesh).material === mats);
    const all = new T.InstancedMesh(chipGeo, mats, mine.length);
    mine.forEach((chip, i) => { chip.updateMatrix(); all.setMatrixAt(i, chip.matrix); });
    all.castShadow = all.receiveShadow = true;
    all.computeBoundingSphere();
    root.add(all);
  }

  // Cards: three on the board in front of the pot, two face down before each player, the deck by the robot.
  const card = new T.PlaneGeometry(0.063, 0.088);
  const back = new T.MeshPhysicalMaterial({ map: cardBack(), roughness: 0.55, clearcoat: 0.2 });
  const lay = (map: T.Material, x: number, z: number, turn: number, y = 0.0012) => {
    const mesh = new T.Mesh(card, map);
    mesh.rotation.set(-Math.PI / 2, 0, turn);
    mesh.position.set(x, y, z);
    mesh.receiveShadow = true;
    root.add(mesh);
    return mesh;
  };
  [['K', '♥'], ['7', '♠'], ['7', '♦']].forEach(([rank, suit], i) => {
    lay(new T.MeshPhysicalMaterial({ map: cardFace(rank, suit), roughness: 0.55, clearcoat: 0.2 }),
      CX - 0.075 + i * 0.075, CZ + 0.43, 0.02 * (i - 1));
  });
  SEATS.forEach(yaw => {
    const a = T.MathUtils.degToRad(yaw);
    const r = R - 0.3;
    lay(back, CX + r * Math.sin(a) - 0.018, CZ + r * Math.cos(a), -a + 0.12);
    lay(back, CX + r * Math.sin(a) + 0.018, CZ + r * Math.cos(a), -a - 0.1, 0.0022);
  });
  for (let i = 0; i < 12; i++) lay(back, CX + 0.21, CZ - 0.12, 0.5 + 0.01 * i, 0.0008 + i * 0.0004);
  const button = part(root, new T.CylinderGeometry(0.022, 0.022, 0.008, 32),
    new T.MeshPhysicalMaterial({ map: canvas(64, 64, c => {
      c.fillStyle = '#f7f3ea'; c.fillRect(0, 0, 64, 64);
      c.fillStyle = '#1d1d22'; c.font = '700 22px Georgia, serif'; c.textAlign = 'center'; c.fillText('D', 32, 40);
    }), roughness: 0.4, clearcoat: 0.6 }), CX + 0.32, 0.004, CZ + 0.18);
  button.rotation.y = 0.4;

  // Drinks by the players: two tumblers of something amber and a bottle of beer.
  const glass = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.04, transmission: 1, thickness: 0.01, ior: 1.5 });
  const amber = new T.MeshPhysicalMaterial({ color: '#b8641c', roughness: 0.1, transmission: 0.7, thickness: 0.04 });
  for (const [yaw, dr] of [[-30, 0.08], [30, 0.06]] as const) {
    const a = T.MathUtils.degToRad(yaw);
    const x = CX + (R - dr) * Math.sin(a), z = CZ + (R - dr) * Math.cos(a);
    part(root, new T.CylinderGeometry(0.034, 0.03, 0.085, 32, 1, true), glass, x, 0.0425, z).castShadow = false;
    part(root, new T.CylinderGeometry(0.03, 0.028, 0.035, 32), amber, x, 0.019, z).castShadow = false;
  }
  const bottle = surface('#3d2408', 0.12);
  bottle.transmission = 0.4;
  const beer = new T.Group();
  beer.position.set(CX - 0.46, 0, CZ + 0.5);
  part(beer, new T.CylinderGeometry(0.031, 0.031, 0.15, 24), bottle, 0, 0.075, 0);
  part(beer, new T.CylinderGeometry(0.011, 0.031, 0.06, 24), bottle, 0, 0.18, 0);
  part(beer, new T.CylinderGeometry(0.011, 0.011, 0.04, 16), bottle, 0, 0.23, 0);
  root.add(beer);
  footprint(beer, 0.07, 0.07, true);
  place(props, root, 'vintage_lighter', CX + 0.5, 0, CZ + 0.22, 1, 0.8);
  const bowl = place(props, root, 'wooden_bowl_01', CX + 0.5, 0, CZ - 0.35, 0.7);
  if (bowl) {
    const nut = surface('#c4884a', 0.6);
    for (let i = 0; i < 18; i++) part(bowl, new T.SphereGeometry(0.009, 8, 6), nut,
      0.04 * Math.cos(i * 2.4) * Math.sqrt(i / 18), 0.035 + (i % 3) * 0.006, 0.04 * Math.sin(i * 2.4) * Math.sqrt(i / 18)).castShadow = false;
  }

  // Against the back wall: a cabinet with bottles, a worn bookshelf, a plant and a picture in a gilt frame.
  place(props, root, 'modern_wooden_cabinet', -1.25, FLOOR, -1.45, 1, 0);
  place(props, root, 'wine_bottles_01', -1.25, FLOOR + 0.68, -1.45, 1, 0.3);   // (on the cabinet's top: it is 0.68 m tall)
  place(props, root, 'wooden_bookshelf_worn', 0.85, FLOOR, -1.5, 1, 0);
  place(props, root, 'potted_plant_04', -2.15, FLOOR, -1.4, 1.6);
  const frame = place(props, root, 'fancy_picture_frame_01', -0.3, FLOOR + 1.75, -1.7, 1.2, 0);
  if (frame) frame.rotation.x = 0;

  // The pendant over the table: its shade, a hot bulb you can see, and the stage's shadowed spot as its light.
  const lamp = new T.Group();
  lamp.position.set(CX, 1.15, CZ + 0.12);
  const shade = place(props, lamp, 'hanging_industrial_lamp', 0, 0, 0, 1.2);
  if (shade) shade.position.y = -0.18;
  const bulb = part(lamp, new T.SphereGeometry(0.03, 16, 12), new T.MeshBasicMaterial({ color: new T.Color('#ffd9a0').multiplyScalar(ctx.hdr ? 6 : 1.4) }), 0, -0.2, 0);
  bulb.castShadow = false;
  const cord = part(lamp, new T.CylinderGeometry(0.004, 0.004, 2, 6), surface('#111', 0.5), 0, 1, 0);
  cord.castShadow = false;
  root.add(lamp);
  // A faint cool spill from a hall beyond the frame keeps the far wall from going black.
  const hall = new T.SpotLight('#8fa6d8', ctx.hdr ? 2.2 : 1.2, 7, 0.6, 0.9, 1.5);
  hall.position.set(2.2, 1.6, 1.8);
  hall.target.position.set(-0.6, -0.4, -1.4);
  root.add(hall, hall.target);
  const fill = new T.PointLight('#ffb36b', ctx.hdr ? 0.6 : 0.35, 3, 2);
  fill.position.set(CX, 0.5, CZ + 0.9);
  root.add(fill);

  // Join the still meshes that share a material: far fewer draws per frame (and per shadow pass), for slower GPUs.
  merge(root, [lamp]);

  const glassFor = seeThrough(root);
  return {
    root,
    sky: '#0d0a08',
    exposure: 0.95,
    environment: { url: 'rooms/poker-night.hdr', intensity: 0.22, rotation: 1.4 },
    sun: { color: '#ffcf96', intensity: 9, position: [CX, 1.0, CZ + 0.12], target: [CX, 0, CZ + 0.2], angle: 0.9, penumbra: 0.55 },
    update(t) {
      // The pendant settles after someone bumped it, a slow sway of a few millimetres.
      lamp.rotation.z = 0.012 * Math.sin(0.7 * t);
      lamp.rotation.x = 0.008 * Math.sin(0.5 * t + 1);
    },
    quality(level) {
      glassFor(level);
      hall.visible = level !== 'low';
      fill.visible = level !== 'low';
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

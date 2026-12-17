// The kitchen counter: the robot on a quartz island beside the hob, onion frying in a pan, a
// chopping board, a wall of sage cabinets with white tiles, open shelves and a garden window.
// Morning light from the window is the key light; three glass pendants over the island fill.
// Metres, worktop at y = 0.
import * as T from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { RoomBuild, RoomContext } from './index.ts';
import { runWatcher } from './runs.ts';
import { box, footprint, pack, part, pendant, place, release, surface } from './kit.ts';
import { FONT, canvasTexture, mug, seeThrough, tiled } from './office-kit.ts';

const FLOOR = -0.9;
const CEILING = 1.75;
const ISLAND = { x: 0.05, z: -0.05, w: 2.7, d: 0.85 };
const WALL = -1.6;

/** A garden through the window: sky, hedges and a tree in the morning sun. */
function garden() {
  return canvasTexture(1024, 768, ctx => {
    const sky = ctx.createLinearGradient(0, 0, 0, 768);
    sky.addColorStop(0, '#9cc6e4');
    sky.addColorStop(0.55, '#e6f0ef');
    sky.addColorStop(1, '#f6efdc');
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 1024, 768);
    let s = 11;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (const [y, tone, size] of [[430, '#8fae7e', 70], [520, '#6f9563', 90], [640, '#557a4a', 120]] as const) {
      ctx.fillStyle = tone;
      for (let x = -60; x < 1100; x += size * 0.7) {
        ctx.beginPath();
        ctx.arc(x, y + rand() * 40, size * (0.7 + rand() * 0.5), 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.fillRect(0, y + 30, 1024, 768);
    }
    ctx.fillStyle = '#5b4632';
    ctx.fillRect(720, 220, 26, 420);
    ctx.fillStyle = '#7fa36a';
    for (let i = 0; i < 26; i++) {
      ctx.beginPath();
      ctx.arc(733 + (rand() - 0.5) * 300, 220 + (rand() - 0.5) * 220, 50 + rand() * 40, 0, Math.PI * 2);
      ctx.fill();
    }
  });
}

/** A steel frying pan with chopped onion in it, on a black glass hob. */
function hobAndPan(parent: T.Object3D, x: number, z: number) {
  const hob = new T.Group();
  hob.position.set(x, 0, z);
  const glass = new T.MeshPhysicalMaterial({ color: '#0b0c0e', roughness: 0.08, clearcoat: 1, clearcoatRoughness: 0.03 });
  part(hob, new T.BoxGeometry(0.6, 0.006, 0.52), glass, 0, 0.003, 0).castShadow = false;
  const ring = new T.MeshBasicMaterial({ color: '#3a3d42' });
  for (const [dx, dz, r] of [[-0.15, -0.12, 0.09], [0.15, -0.12, 0.07], [-0.15, 0.12, 0.07], [0.15, 0.12, 0.1]]) {
    const circle = part(hob, new T.RingGeometry(r - 0.003, r, 48), ring, dx, 0.0062, dz);
    circle.rotation.x = -Math.PI / 2;
    circle.castShadow = false;
  }
  const pan = new T.Group();
  pan.position.set(-0.15, 0.006, -0.12);
  const steel = new T.MeshPhysicalMaterial({ color: '#b9bcc0', roughness: 0.28, metalness: 1 });
  const outline = [[0, 0], [0.1, 0], [0.12, 0.01], [0.135, 0.05], [0.139, 0.052], [0.133, 0.052], [0.118, 0.014], [0.1, 0.006], [0, 0.006]];
  part(pan, new T.LatheGeometry(outline.map(([r, y]) => new T.Vector2(r, y)), 56), steel, 0, 0, 0);
  const handle = box(pan, surface('#1c1d20', 0.45), 0.2, 0.016, 0.026, 0.23, 0.046, 0, 0.007);
  handle.rotation.z = 0.12;
  // Diced onion: small translucent pieces, pale with a few golden ones.
  const onion = new T.MeshPhysicalMaterial({ color: '#f1e7c9', roughness: 0.3, sheen: 0.4, sheenColor: '#fff6dc' });
  const golden = new T.MeshPhysicalMaterial({ color: '#dcae5c', roughness: 0.35 });
  const dice = new RoundedBoxGeometry(0.011, 0.004, 0.008, 1, 0.0015);
  // Ninety pieces drawn as two instanced meshes (pale and golden): two draws, not ninety.
  const pale = new T.InstancedMesh(dice, onion, 72), browned = new T.InstancedMesh(dice, golden, 18);
  const piece = new T.Object3D();
  let s = 5, paleAt = 0, goldenAt = 0;
  const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
  for (let i = 0; i < 90; i++) {
    const a = rand() * Math.PI * 2, r = Math.sqrt(rand()) * 0.095;
    piece.position.set(Math.cos(a) * r, 0.0085 + rand() * 0.003, Math.sin(a) * r);
    piece.rotation.set((rand() - 0.5) * 0.5, rand() * Math.PI * 2, (rand() - 0.5) * 0.5);
    piece.scale.setScalar(0.8 + rand() * 0.5);
    piece.updateMatrix();
    if (i % 5) pale.setMatrixAt(paleAt++, piece.matrix);
    else browned.setMatrixAt(goldenAt++, piece.matrix);
  }
  for (const set of [pale, browned]) {
    set.receiveShadow = true;
    pan.add(set);
  }
  hob.add(pan);
  parent.add(hob);
  return { hob, pan, onion };
}

/** A chef's knife lying on the board. */
function knife(parent: T.Object3D, x: number, z: number, turn: number) {
  const group = new T.Group();
  group.position.set(x, 0, z);
  group.rotation.y = turn;
  const blade = new T.Shape();
  blade.moveTo(0, 0);
  blade.lineTo(0.19, 0.004);
  blade.quadraticCurveTo(0.21, 0.02, 0.2, 0.04);
  blade.lineTo(0, 0.042);
  const bladeGeo = new T.ExtrudeGeometry(blade, { depth: 0.002, bevelEnabled: false });
  const steel = part(group, bladeGeo, new T.MeshPhysicalMaterial({ color: '#d7dadd', roughness: 0.18, metalness: 1 }), 0, 0.002, 0);
  steel.rotation.x = -Math.PI / 2;
  box(group, surface('#2b2522', 0.5), 0.11, 0.018, 0.024, -0.06, 0.009, -0.02, 0.006);
  parent.add(group);
  return group;
}

/** A white plate with a salmon fillet, a mound of rice and broccoli (Calorie coach's dinner). */
function dinner() {
  const plate = new T.Group();
  const china = new T.MeshPhysicalMaterial({ color: '#f6f3ee', roughness: 0.25, clearcoat: 0.8 });
  part(plate, new T.LatheGeometry([[0, 0], [0.1, 0], [0.13, 0.012], [0.135, 0.016], [0.128, 0.016], [0.098, 0.006], [0, 0.006]].map(([r, y]) => new T.Vector2(r, y)), 48), china, 0, 0, 0);
  const salmon = part(plate, new RoundedBoxGeometry(0.1, 0.028, 0.055, 3, 0.012), new T.MeshPhysicalMaterial({ color: '#e8835a', roughness: 0.55, sheen: 0.4 }), -0.03, 0.02, 0.025);
  salmon.rotation.y = 0.4;
  const crust = part(plate, new RoundedBoxGeometry(0.096, 0.006, 0.05, 2, 0.003), surface('#b4572f', 0.6), -0.03, 0.034, 0.025);
  crust.rotation.y = 0.4;
  const rice = part(plate, new T.SphereGeometry(0.045, 20, 10, 0, Math.PI * 2, 0, Math.PI / 2), surface('#f3efe4', 0.9), 0.045, 0.006, -0.03);
  rice.scale.y = 0.6;
  const green = surface('#3f7a3a', 0.8), stem = surface('#8db57a', 0.7);
  for (const [x, z] of [[0.05, 0.05], [0.075, 0.03], [0.03, 0.07]]) {
    part(plate, new T.CylinderGeometry(0.004, 0.005, 0.02, 8), stem, x, 0.016, z);
    part(plate, new T.IcosahedronGeometry(0.014, 1), green, x, 0.03, z).scale.y = 0.8;
  }
  return plate;
}

/** A slice of chocolate cake with a strawberry on a small plate (the dessert). */
function slice() {
  const plate = new T.Group();
  const china = new T.MeshPhysicalMaterial({ color: '#f6f3ee', roughness: 0.25, clearcoat: 0.8 });
  part(plate, new T.LatheGeometry([[0, 0], [0.07, 0], [0.092, 0.01], [0.096, 0.013], [0.09, 0.013], [0.068, 0.005], [0, 0.005]].map(([r, y]) => new T.Vector2(r, y)), 40), china, 0, 0, 0);
  const wedge = new T.Shape();
  wedge.moveTo(0, 0);
  wedge.lineTo(0.09, -0.028);
  wedge.lineTo(0.09, 0.028);
  wedge.closePath();
  const layers = [['#3b2016', 0.02], ['#f2e6d8', 0.006], ['#4a2a1c', 0.02], ['#2e180f', 0.006]] as const;
  let y = 0.005;
  for (const [colour, h] of layers) {
    const geo = new T.ExtrudeGeometry(wedge, { depth: h, bevelEnabled: false });
    const layer = part(plate, geo, surface(colour, 0.7), -0.045, y + h, 0);
    layer.rotation.x = Math.PI / 2;
    y += h;
  }
  part(plate, new T.SphereGeometry(0.012, 14, 10), new T.MeshPhysicalMaterial({ color: '#c8202a', roughness: 0.35, clearcoat: 0.6 }), 0.0, y + 0.01, 0).scale.y = 1.2;
  return plate;
}

export async function build(ctx: RoomContext): Promise<RoomBuild> {
  const root = new T.Group();
  root.name = 'kitchen-counter';
  const props = await pack(ctx, 'rooms/kitchen-counter.glb');
  const stool = props.getObjectByName('bar_chair_round_01_prop')!;

  // A warm white quartz worktop: no texture to tile, a soft polish that catches the pendants.
  const stone = new T.MeshPhysicalMaterial({ color: '#cfc7ba', roughness: 0.42, clearcoat: 0.5, clearcoatRoughness: 0.2 });
  const planks = tiled('planks', [3, 3], { color: '#c9b29a', roughness: 0.6, normal: 0.5 });
  const plaster = tiled('plaster', [4, 2], { color: '#f3eee6', roughness: 0.92, normal: 0.4 });
  const tiles = tiled('tiles', [6, 1.2], { roughness: 0.15, normal: 0.8 });
  tiles.clearcoat = 0.7;
  const oak = tiled('oak', [3, 1], { color: '#d8bf9f', roughness: 0.5, normal: 0.4 });
  const sage = new T.MeshPhysicalMaterial({ color: '#7d9682', roughness: 0.55, clearcoat: 0.2 });
  const brass = new T.MeshPhysicalMaterial({ color: '#c9a45c', roughness: 0.3, metalness: 1 });
  const quartz = stone;

  // Shell: an oak plank floor, plaster walls and a ceiling.
  const floor = part(root, new T.PlaneGeometry(9, 8), planks, 0, FLOOR, -0.5);
  floor.rotation.x = -Math.PI / 2;
  floor.castShadow = false;
  const ceiling = part(root, new T.PlaneGeometry(9, 8), surface('#f4f2ee', 0.95), 0, CEILING, -0.5);
  ceiling.rotation.x = Math.PI / 2;
  ceiling.castShadow = false;
  box(root, plaster, 9, CEILING - FLOOR, 0.1, 0, (CEILING + FLOOR) / 2, WALL - 0.05).castShadow = false;
  box(root, plaster, 0.1, CEILING - FLOOR, 8, 3.1, (CEILING + FLOOR) / 2, -0.5).castShadow = false;

  // The island: a quartz top that falls to the floor at both ends, and an oak slatted front.
  box(root, stone, ISLAND.w, 0.04, ISLAND.d, ISLAND.x, -0.02, ISLAND.z, 0.004);
  for (const dx of [-ISLAND.w / 2 + 0.02, ISLAND.w / 2 - 0.02]) box(root, stone, 0.04, -FLOOR - 0.04, ISLAND.d, ISLAND.x + dx, (FLOOR - 0.04) / 2, ISLAND.z, 0.004);
  const front = ISLAND.z + ISLAND.d / 2 - 0.05;
  // The island's fluted oak front: one instanced mesh of slats.
  const slatAt: number[] = [];
  for (let x = -ISLAND.w / 2 + 0.08; x < ISLAND.w / 2 - 0.06; x += 0.06) slatAt.push(ISLAND.x + x);
  const slats = new T.InstancedMesh(new RoundedBoxGeometry(0.045, -FLOOR - 0.14, 0.03, 2, 0.004), oak, slatAt.length);
  slatAt.forEach((x, i) => slats.setMatrixAt(i, new T.Matrix4().makeTranslation(x, (FLOOR - 0.04) / 2 + 0.03, front)));
  slats.castShadow = slats.receiveShadow = true;
  root.add(slats);
  box(root, surface('#222', 0.8), ISLAND.w - 0.1, 0.08, ISLAND.d - 0.12, ISLAND.x, FLOOR + 0.04, ISLAND.z - 0.03);
  box(root, sage, ISLAND.w - 0.1, -FLOOR - 0.14, ISLAND.d - 0.16, ISLAND.x, (FLOOR - 0.04) / 2 + 0.03, ISLAND.z - 0.04);

  // On the island: the hob with the onion pan, a board with an onion and a knife, onions and a mug.
  // The pan sits just right of the robot, in the default view with the panes shown, so the onion
  // browning (Onion check, Recipe steps) happens on camera. The board is in front, at the island's edge.
  const { pan, onion } = hobAndPan(root, 0.24, -0.13);
  const raw = onion.color.clone(), cooked = new T.Color('#d39a45');
  let brown = 0, brownTarget = 0;
  footprint(pan, 0.27, 0.27, true, 0.3);
  const prep = new T.Group();
  root.add(prep);
  place(props, prep, 'wooden_cutting_board', -0.12, 0, 0.255, 1, 0.15);
  place(props, prep, 'yellow_onion', -0.2, 0.04, 0.215, 1.05, 0.3);
  knife(prep, -0.05, 0.335, -0.3);
  place(props, root, 'wooden_spoon', 1.02, 0, 0.14, 1, 1.75);
  const onions = props.getObjectByName('yellow_onion_prop');
  if (onions) for (const [dx, dz, turn] of [[-0.05, 0.02, 1], [0.04, -0.03, 2.2], [0.01, 0.05, 4]]) {
    const extra = onions.clone();
    extra.position.set(-0.95 + dx * 2, 0, 0.08 + dz * 2);
    extra.rotation.set(0, turn, 0);
    root.add(extra);
  }
  mug(root, -0.72, -0.32, '#e9c46a');
  // Clear the board for dinner. The plate sits in front of the robot, clear of the hob and the player bar:
  // a plate directly in front of the stool is hidden behind the diner.
  const dinnerPlate = dinner(), dessert = slice();
  for (const plate of [dinnerPlate, dessert]) {
    plate.position.set(-0.19, 0, 0.15);
    plate.visible = false;
    root.add(plate);
  }
  const newRun = runWatcher();

  // A recipe tablet on a stand: it shows the recipe the moment gives (kitchen/recipe), dark otherwise.
  const recipeScreen = canvasTexture(600, 800, () => {});
  const drawRecipe = (recipe?: { title?: string; steps?: { text?: string; timer_s?: number }[] }) => {
    const c = (recipeScreen.image as HTMLCanvasElement).getContext('2d')!;
    c.fillStyle = recipe ? '#fbf8f2' : '#0d0e10';
    c.fillRect(0, 0, 600, 800);
    if (recipe) {
      c.fillStyle = '#7d9682';
      c.fillRect(0, 0, 600, 96);
      c.font = `700 40px ${FONT}`;
      c.fillStyle = '#ffffff';
      c.fillText(recipe.title ?? 'Recipe', 36, 64);
      let y = 160;
      (recipe.steps ?? []).forEach((step, i) => {
        c.fillStyle = '#e9c46a';
        c.beginPath();
        c.arc(54, y - 12, 22, 0, Math.PI * 2);
        c.fill();
        c.font = `700 26px ${FONT}`;
        c.fillStyle = '#3b2f22';
        c.fillText(String(i + 1), 46, y - 3);
        c.font = `400 26px ${FONT}`;
        const words = (step.text ?? '').split(' ');
        let line = '';
        for (const word of words) {
          if (c.measureText(line + word).width > 470) { c.fillText(line, 96, y); y += 34; line = ''; }
          line += word + ' ';
        }
        c.fillText(line, 96, y);
        if (step.timer_s) { y += 34; c.fillStyle = '#c0613d'; c.fillText(`⏱ ${Math.round(step.timer_s / 60)} min`, 96, y); }
        y += 56;
      });
    }
    recipeScreen.needsUpdate = true;
  };
  drawRecipe();
  const tablet = new T.Group();
  // Just behind the robot, to its right: the open middle of the view with the panes shown or hidden.
  tablet.position.set(-0.13, 0, -0.34);
  tablet.rotation.y = 0.08;
  box(tablet, surface('#2b2c30', 0.4, 0.4), 0.16, 0.012, 0.1, 0, 0.006, 0, 0.004);
  const slab = new T.Group();
  slab.position.set(0, 0.012, -0.02);
  slab.rotation.x = -0.32;
  box(slab, surface('#1a1b1e', 0.35), 0.17, 0.225, 0.009, 0, 0.115, 0, 0.008);
  const glassFace = new T.MeshPhysicalMaterial({ color: '#05070a', roughness: 0.15, clearcoat: 1, emissive: 0xffffff, emissiveMap: recipeScreen, emissiveIntensity: ctx.hdr ? 1.1 : 0.75 });
  part(slab, new T.PlaneGeometry(0.155, 0.207), glassFace, 0, 0.115, 0.0047).castShadow = false;
  tablet.add(slab);
  footprint(tablet, 0.16, 0.1, false, 0.3);
  root.add(tablet);
  place(props, root, 'strawberry_chocolate_cake', 1.12, 0, -0.18, 0.9, 0.4);

  // Stools at the island's front, where a person sits down with a plate.
  for (const [x, turn] of [[0.3, Math.PI + 0.15], [0.95, Math.PI - 0.2]]) {
    const seat = stool.clone();
    seat.position.set(x, FLOOR, 0.72);
    seat.rotation.y = turn;
    seat.scale.setScalar(1.05);
    root.add(seat);
  }

  // A tall steel fridge on the left, where the simulator's 'fridge' spot is ([-1.7, 0.9], facing 120°).
  const fridge = new T.Group();
  fridge.position.set(-2.45, FLOOR, 0.75);
  fridge.rotation.y = Math.PI / 2;
  const steelDoor = new T.MeshPhysicalMaterial({ color: '#c9cdd1', roughness: 0.32, metalness: 0.9 });
  box(fridge, steelDoor, 0.72, 1.86, 0.66, 0, 0.93, 0, 0.02);
  box(fridge, surface('#2a2b2e', 0.6), 0.73, 0.012, 0.67, 0, 1.22, 0.001);
  for (const y of [0.75, 1.55]) box(fridge, brass, 0.02, 0.32, 0.03, 0.28, y, 0.35, 0.008);
  root.add(fridge);

  // The wall run: base cabinets, a quartz worktop, white tiles, open shelves and a window.
  const runZ = WALL + 0.32;
  box(root, sage, 5.2, -FLOOR - 0.1, 0.6, 0.4, (FLOOR - 0.04) / 2 + 0.05, runZ, 0.006);
  for (let x = -2.0; x <= 2.8; x += 0.6) {
    box(root, surface('#6c8571', 0.6), 0.004, -FLOOR - 0.16, 0.002, x, (FLOOR - 0.04) / 2 + 0.05, runZ + 0.301);
    box(root, brass, 0.16, 0.012, 0.02, x + 0.3, -0.12, runZ + 0.31, 0.005);
  }
  box(root, quartz, 5.2, 0.04, 0.64, 0.4, -0.02, runZ, 0.004);
  const splash = part(root, new T.PlaneGeometry(5.2, 0.65), tiles, 0.4, 0.325, WALL + 0.002);
  splash.castShadow = false;
  const shelfWood = tiled('oak', [2, 0.2], { color: '#b88e64', roughness: 0.55, normal: 0.4 });
  for (const y of [0.8, 1.18]) box(root, shelfWood, 1.9, 0.035, 0.26, 1.35, y, WALL + 0.13, 0.004);
  place(props, root, 'wicker_basket_02', 1.0, 1.198, WALL + 0.14, 0.75, 0.1);
  place(props, root, 'wine_bottles_01', 1.65, 0.818, WALL + 0.13, 1, 0);
  for (const [x, colour] of [[0.55, '#f1ede6'], [0.68, '#2f4858'], [0.81, '#c44536']] as const) mug(root, x, WALL + 0.14, colour, false).position.y = 0.8175;
  place(props, root, 'vintage_electric_kettle', -0.05, 0, runZ + 0.02, 0.85, 0.5);

  // The window: a garden view, a slim black frame and a sill with an herb pot.
  const wx = -1.25, ww = 1.3, wy = 1.18, wh = 0.98;
  const view = new T.MeshBasicMaterial({ map: garden(), color: new T.Color(1.4, 1.42, 1.4) });
  const glass = part(root, new T.PlaneGeometry(ww, wh), view, wx, wy, WALL + 0.004);
  glass.castShadow = glass.receiveShadow = false;
  const frame = surface('#1e1f22', 0.4, 0.5);
  for (const dx of [-ww / 2, 0, ww / 2]) box(root, frame, 0.035, wh + 0.04, 0.05, wx + dx, wy, WALL + 0.02);
  for (const dy of [-wh / 2, wh / 2]) box(root, frame, ww + 0.04, 0.035, 0.05, wx, wy + dy, WALL + 0.02);
  box(root, quartz, ww + 0.1, 0.03, 0.12, wx, wy - wh / 2 - 0.01, WALL + 0.04, 0.003);
  place(props, root, 'planter_pot_clay', wx - 0.35, wy - wh / 2 + 0.005, WALL + 0.05, 0.5, 0);
  place(props, root, 'potted_plant_04', wx + 0.3, wy - wh / 2 + 0.005, WALL + 0.05, 0.85, 0.7);

  // Light: three pendants over the island that really light it, and a soft sky fill from the window.
  const fills: T.Light[] = [];
  for (const x of [-0.7, 0.05, 0.8]) {
    const lamp = pendant(root, x, CEILING - 0.8, ISLAND.z, { power: ctx.hdr ? 1.4 : 1, drop: 0.78, radius: 0.1, shade: '#d9d4c8' });
    fills.push(lamp.light);
  }
  const sky = new T.PointLight('#dfe9ff', ctx.hdr ? 2.4 : 1.5, 6, 1.4);
  sky.position.set(wx, wy, WALL + 0.4);
  fills.push(sky);
  root.add(sky, new T.HemisphereLight('#f1f3f6', '#6b5f52', ctx.hdr ? 0.3 : 0.55));

  return {
    root,
    sky: '#e9efe9',
    exposure: 0.9,
    environment: { url: 'rooms/kitchen-counter.hdr', intensity: 0.55, rotation: 2.2 },
    // Morning sun through the garden window, low from the back left, across the island.
    sun: { color: '#ffe6c4', intensity: 7, position: [-2.6, 2.3, -3.6], target: [-0.2, 0, 0], angle: 0.36, penumbra: 0.6 },
    // The onion in the pan turns golden when the moment's camera says so (camera/caption).
    topics: ['camera/caption', 'sim/stage', 'kitchen/recipe'],
    onTopic(topic, message) {
      if (topic === 'sim/stage') {
        const stage = message as { run?: unknown; moment?: string | null };
        if (newRun(stage)) {
          dinnerPlate.visible = dessert.visible = false;
          // Another moment has no recipe: the tablet sleeps.
          if (stage?.moment && stage.moment !== 'recipe-steps') drawRecipe();
          prep.visible = true;
          // A new run starts with a fresh onion in the pan, at once rather than un-browning on camera.
          brown = brownTarget = 0;
          onion.color.copy(raw);
        }
        return;
      }
      if (topic === 'kitchen/recipe') {
        drawRecipe(message as Parameters<typeof drawRecipe>[0]);
        return;
      }
      const text = String((message as { text?: unknown })?.text ?? '').toLowerCase();
      if (text.includes('onion')) brownTarget = text.includes('golden') ? 1 : 0;
      if (text.includes('salmon')) [dinnerPlate.visible, dessert.visible] = [true, false];
      if (text.includes('cake')) [dinnerPlate.visible, dessert.visible] = [false, true];
      prep.visible = !dinnerPlate.visible && !dessert.visible;
    },
    update(_t, dt) {
      if (Math.abs(brownTarget - brown) < 0.001) return;
      brown += (brownTarget - brown) * Math.min(1, dt * 0.8);
      onion.color.copy(raw).lerp(cooked, brown);
    },
    quality(level) {
      fills.forEach((fill, i) => { fill.visible = level !== 'low' || i === 1; });
      // The wine bottles on the shelf refract at high quality only.
      seeThrough(root, level);
    },
    dispose() {
      release(root);
      release(props);
    },
  };
}

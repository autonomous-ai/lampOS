// The live pose, orbit controls and ring spotlight belong to LampStage. This view
// supplies the room and the final image. All distances are in metres, desk at y=0.
import * as T from 'three';
import { People } from './people.ts';
import { FrameBudget, type Quality } from './quality.ts';
import { GTAOPass } from 'three/examples/jsm/postprocessing/GTAOPass.js';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { SHOTS, type StageView } from '../../lamp-school/src/lamp/stage.ts';
import morning from './places/morning.json' with { type: 'json' };

type Place = typeof morning;
const others = import.meta.glob<Place>(['./places/*.json', '!./places/morning.json'], { eager: true, import: 'default' });
export const places = [morning, ...Object.values(others)].sort((a,b) => a.order - b.order);

const surface = (color: string, roughness = 0.65, metalness = 0) =>
  new T.MeshPhysicalMaterial({ color, roughness, metalness });

function part(parent: T.Object3D, geo: T.BufferGeometry, mat: T.Material, x: number, y: number, z: number) {
  const mesh = new T.Mesh(geo, mat);
  mesh.position.set(x, y, z);
  mesh.castShadow = mesh.receiveShadow = true;
  parent.add(mesh);
  return mesh;
}

function box(parent: T.Object3D, mat: T.Material, w: number, h: number, d: number,
             x: number, y: number, z: number, bevel = 0) {
  return part(parent, bevel ? new RoundedBoxGeometry(w, h, d, 2, bevel) : new T.BoxGeometry(w, h, d), mat, x, y, z);
}

// Soft footprints ground the props even when the device has no AO pass.
// These local textures never leave the browser.
function footprint(parent: T.Object3D, width: number, depth: number, round: boolean) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext('2d')!;
  ctx.filter = 'blur(7px)';
  ctx.fillStyle = 'black';
  ctx.beginPath();
  ctx.roundRect(21, 21, 86, 86, round ? 43 : 7);
  ctx.fill();
  const shade = new T.MeshBasicMaterial({
    map: new T.CanvasTexture(canvas), transparent: true, opacity: 0.46, depthWrite: false,
    polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
  });
  const shadow = part(parent, new T.PlaneGeometry(width * 1.5, depth * 1.5), shade, 0, 0.0006, 0);
  shadow.rotation.x = -Math.PI / 2;
  shadow.castShadow = shadow.receiveShadow = false;
}

function plant(scene: T.Object3D) {
  const pot = surface('#bf6947', 0.76);
  const green = ['#40613a', '#6d8743', '#274e39'].map(c => surface(c));
  const group = new T.Group();
  group.position.set(-0.68, 0, -0.164);
  scene.add(group);
  footprint(group, 0.117, 0.117, true);
  part(group, new T.CylinderGeometry(0.071, 0.052, 0.11, 40), pot, 0, 0.055, 0);
  part(group, new T.CylinderGeometry(0.075, 0.074, 0.019, 40), pot, 0, 0.106, 0);
  const soil = surface('#392c22', 1);
  soil.specularIntensity = 0.08;
  part(group, new T.CircleGeometry(0.07, 40), soil, 0, 0.116, 0).rotation.x = -Math.PI / 2;
  for (const leaf of green) { leaf.sheen = 0.4; leaf.sheenColor.copy(leaf.color); }
  // Arched stems with tapered, folded blades.
  for (let i = 0; i < 10; i++) {
    const angle = i * 2.4, reach = 0.045 + 0.095 * (i / 10);
    const end = new T.Vector3(Math.cos(angle) * reach, 0.34 - i * 0.018, Math.sin(angle) * reach);
    const start = new T.Vector3(0, 0.11, 0);
    const mid = end.clone().lerp(start, 0.55);
    mid.y += 0.045;
    const stem = new T.QuadraticBezierCurve3(start, mid, end);
    part(group, new T.TubeGeometry(stem, 8, 0.0014, 3), green[0], 0, 0, 0);
    const blade = new T.PlaneGeometry(1, 1, 2, 7);
    const positions = blade.attributes.position;
    for (let j = 0; j < positions.count; j++) {
      const t = 0.5 - positions.getY(j);
      const width = Math.sin(t * Math.PI) ** 0.7;
      const side = positions.getX(j) * width * 0.055;
      const p = stem.getPoint(0.36 + 0.64 * t);
      positions.setXYZ(j, p.x - side * Math.sin(angle), p.y + Math.abs(side) * 0.6, p.z + side * Math.cos(angle));
    }
    blade.computeVertexNormals();
    green[i % 3].side = T.DoubleSide;
    part(group, blade, green[i % 3], 0, 0, 0);
  }
}

function coffee(scene: T.Object3D) {
  const mug = new T.Group();
  mug.position.set(-0.137, 0, 0.045);
  mug.rotation.y = 0.15;
  scene.add(mug);
  footprint(mug, 0.083, 0.083, true);
  const glaze = surface('#d1e3dc', 0.28);
  glaze.clearcoat = 0.6;
  glaze.clearcoatRoughness = 0.2;
  const profile = [[0, 0], [0.034, 0], [0.039, 0.004], [0.042, 0.087],
    [0.041, 0.089], [0.039, 0.089], [0.038, 0.087], [0.036, 0.009], [0, 0.009]];
  part(mug, new T.LatheGeometry(profile.map(([r, y]) => new T.Vector2(r, y)), 24), glaze, 0, 0, 0);
  part(mug, new T.TorusGeometry(0.026, 0.0055, 6, 20), glaze, 0.043, 0.048, 0);
  const drink = surface('#371b0c', 0.16);
  drink.specularIntensity = 0.12;
  part(mug, new T.CircleGeometry(0.038, 48), drink, 0, 0.075, 0).rotation.x = -Math.PI / 2;
}

// The view through the window and the laptop wallpaper use tiny, local canvases.
function landscape(city: boolean) {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = city ? 512 : 320;
  const ctx = canvas.getContext('2d')!;
  const sky = ctx.createLinearGradient(0, 0, 0, canvas.height);
  sky.addColorStop(0, city ? '#82b7d7' : '#69b9c0');
  sky.addColorStop(0.83, city ? '#fff8ea' : '#ffca91');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 512, canvas.height);
  if (city) {
    ctx.filter = 'blur(2px)';
    for (let i = 0; i < 10; i++) {
      const y = 448 + Math.sin(i * 8) * 30;
      ctx.fillStyle = i % 2 ? '#bad0d6' : '#d3dfe3';
      ctx.fillRect(i * 32, y, 30, 160);
      ctx.fillStyle = '#fff5d9';
      for (let j = 0; j < 20; j++) {
        if ((j + 3 * i) % 5 < 2) ctx.fillRect(i * 32 + (j % 3) * 8 + 4, y + Math.floor(j / 3) * 12 + 5, 4, 5);
      }
    }
  } else {
    ctx.fillStyle = '#fff3cf';
    ctx.beginPath();
    ctx.arc(118, 116, 42, 0, 2 * Math.PI);
    ctx.fill();
    ['#7c969a', '#456974', '#1c394c'].forEach((colour, i) => {
      ctx.fillStyle = colour;
      ctx.beginPath();
      ctx.moveTo(0, 320);
      for (let x = 0; x <= 512; x++) {
        ctx.lineTo(x, 166 + 47 * i + Math.cos(x / 77 + i * 4) * 32 + Math.sin(x / 32) * 9);
      }
      ctx.lineTo(512, 320);
      ctx.fill();
    });
  }
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace;
  return texture;
}

function laptop(scene: T.Object3D, display: T.Material) {
  const body = new T.Group();
  body.position.set(0.073, 0, -0.135);
  body.rotation.y = -0.27;
  scene.add(body);
  footprint(body, 0.34, 0.22, false);
  const alloy = surface('#979fa7', 0.32, 1), dark = surface('#181a20', 0.47);
  box(body, alloy, 0.33, 0.012, 0.218, 0, 0.006, 0, 0.005);
  box(body, surface('#727981', 0.4, 0.45), 0.12, 0.001, 0.07, 0, 0.012, 0.064);
  const keys = new T.InstancedMesh(new T.BoxGeometry(0.018, 0.003, 0.015), dark, 70);
  for (let i = 0; i < keys.count; i++) {
    keys.setMatrixAt(i, new T.Matrix4().makeTranslation((i % 14 - 6.5) * 0.02, 0.013, Math.floor(i / 14) * 0.018 - 0.076));
  }
  body.add(keys);
  const lid = new T.Group();
  lid.position.set(0, 0.01, -0.102);
  lid.rotation.x = -0.2;
  body.add(lid);
  box(lid, alloy, 0.33, 0.213, 0.007, 0, 0.106, 0, 0.003);
  box(lid, dark, 0.327, 0.21, 0.002, 0, 0.106, 0.004);
  part(lid, new T.PlaneGeometry(0.311, 0.19), display, 0, 0.106, 0.0052);
}

function panes() {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  const ctx = canvas.getContext('2d')!;
  ctx.filter = 'blur(5px)';
  ctx.fillStyle = 'white';
  for (let x = 0; x < 2; x++) for (let y = 0; y < 3; y++) ctx.fillRect(x * 128 + 4, y * 85 + 4, 120, 77);
  return new T.CanvasTexture(canvas);
}

// A separate, inward-facing light box keeps HDR reflections independent of the visible set.
function environment(renderer: T.WebGLRenderer, night: boolean, office: boolean, size: number) {
  const room = new T.Scene();
  const walls = night ? [0.03, 0.036, 0.06] : office ? [0.50, 0.52, 0.55] : [0.55, 0.50, 0.44];
  const ceiling = night ? walls : [0.9, 0.86, 0.8];
  const floor = night ? [0.012, 0.012, 0.020] : [0.22, 0.17, 0.12];
  const faces = [walls, walls, ceiling, floor, walls, walls].map(rgb =>
    new T.MeshBasicMaterial({ color: new T.Color().fromArray(rgb), side: T.BackSide }));
  const shell = new T.Mesh(new T.BoxGeometry(6, 3.2, 6), faces);
  shell.position.y = 0.87;
  room.add(shell);
  const panel = new T.MeshBasicMaterial({ color: night ? new T.Color(0.25, 0.35, 0.75) : new T.Color(9, 10, 12) });
  box(room, panel, office ? 5.8 : 2.2, 1.8, 0.05, office ? 0 : -1.3, 1, -2.89);
  if (office) box(room, panel, 1.2, 0.05, 0.6, 0, 2.3, 0);
  const gen = new T.PMREMGenerator(renderer);
  const target = gen.fromScene(room, 0.03, 0.1, 40, { size, position: new T.Vector3(-0.42, 0.25, 0.1) });
  gen.dispose();
  room.traverse(mesh => { if (mesh instanceof T.Mesh) mesh.geometry.dispose(); });
  for (const mat of [...faces, panel]) mat.dispose();
  return target;
}

function chair(parent: T.Group, x: number, z: number, angle: number) {
  const frame = new T.Group();
  frame.position.set(x, 0, z);
  frame.rotation.y = angle;
  parent.add(frame);
  const cloth = surface('#3d5a80', 0.85);
  cloth.sheen = 0.4;
  cloth.sheenColor.copy(cloth.color);
  box(frame, cloth, 0.46, 0.09, 0.43, 0, -0.25, 0, 0.04);
  box(frame, cloth, 0.45, 0.49, 0.07, 0, 0, 0.21, 0.034).rotation.x = 0.1;
  box(frame, surface('#323638'), 0.06, 0.45, 0.06, 0, -0.51, 0);
}

function extras(home: T.Group, open: T.Group, meeting: T.Group) {
  const oak = surface('#a98a68'), ink = surface('#2b2f3a'), paper = surface('#f1ede4');
  box(home, surface('#818b8c'), 2.6, 0.012, 1.95, 0, -0.72, 0.59);
  box(home, ink, 0.19, 0.018, 0.25, 0.45, 0.01, 0.1, 0.005).rotation.y = -0.15;
  box(home, oak, 1.1, 0.04, 0.24, 0.49, 0.63, -0.26);
  for (let i = 0; i < 6; i++) {
    const h = 0.22 + Math.sin(i * 2) * 0.03;
    box(home, surface(['#3d5a80','#c0563f','#e9c46a','#3f7d4a'][i % 4]), 0.045, h, 0.15, 0.1 + i * 0.049, 0.65 + h/2, -0.27);
  }
  box(home, ink, 0.25, 0.3, 0.025, 0.7, 0.8, -0.29);
  box(home, paper, 0.2, 0.25, 0.01, 0.7, 0.8, -0.274);
  part(home, new T.CircleGeometry(0.067, 20), surface('#c0563f'), 0.7, 0.8, -0.265);
  for (let i = 0; i < 4; i++) {
    const x = (i - 1.5) * 1.35;
    box(open, oak, 1.3, 0.04, 0.7, x, -0.02, -2.45);
    box(open, ink, 0.52, 0.32, 0.05, x, 0.25, -2.58);
    box(open, ink, 0.06, 0.14, 0.08, x, 0.06, -2.58);
    for (const dx of [-0.56, 0.56]) box(open, ink, 0.05, 0.73, 0.55, x+dx, -0.37, -2.45);
    chair(open, x, -1.89, 0.14);
    box(open, new T.MeshBasicMaterial({color:'#fff9eb'}), 1, 0.04, 0.6, x, 2.15, -1.6);
  }
  for (const x of [-1,0,1]) chair(meeting, x, -0.88, Math.PI);
  for (const x of [-1,1]) chair(meeting, x, 0.85, 0);
  box(meeting, ink, 2.1, 1.22, 0.06, 0, 0.58, -3.32);
  part(meeting, new T.PlaneGeometry(2, 1.12), new T.MeshBasicMaterial({ map: landscape(false) }), 0, 0.58, -3.28);
  box(meeting, surface('#7995a8'), 0.94, 2.06, 0.06, -1.93, 0.3, -3.32);
  box(meeting, ink, 0.04, 0.28, 0.08, -1.57, 0.32, -3.25);
  for (const group of [open,meeting]) box(group, paper, 1.54, 0.91, 0.07, 2.06, 0.69, -3.31);
}


class Occlusion extends GTAOPass {
  needsDepthTexture = true;
  half = false;
  setDepthTexture(depth: T.DepthTexture) { this.setGBuffer(depth); }
  override setSize(w: number, h: number) {
    super.setSize(this.half ? Math.ceil(w/2) : w, this.half ? Math.ceil(h/2) : h);
  }
}

export class Office implements StageView {
  readonly framing = { height: 0.278, width: 0.19, offset: 0.063, centerY: 0.206 };
  readonly hdr: boolean;
  private scene!: T.Scene;
  private renderer!: T.WebGLRenderer;
  private ao?: Occlusion;
  private boxes = new Map<string,T.WebGLRenderTarget>();
  private standby = new T.MeshBasicMaterial({ color: '#f6b458' });
  private key = new T.SpotLight('#ffdcb0', 3.2, 0, 0.20, 0.25, 0);
  private wall = surface('#ffffff', 0.94);
  private floor = surface('#a98a68', 0.70);
  private desk!: T.MeshPhysicalMaterial;
  private sky = new T.MeshBasicMaterial({ map: landscape(true) });
  private display = new T.MeshPhysicalMaterial({ color:'#141925', roughness:0.2, emissive:0xffffff, emissiveMap:landscape(false) });
  readonly people = new People();
  private home = new T.Group();
  private open = new T.Group();
  private meeting = new T.Group();
  private table = new T.Group();
  private current = morning;
  private level: Quality;
  private fixed: boolean;
  private budget = new FrameBudget();

  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance' });
    const info = gl?.getExtension('WEBGL_debug_renderer_info');
    const software = info && /swiftshader|llvmpipe|software rasterizer/i.test(gl!.getParameter(info.UNMASKED_RENDERER_WEBGL));
    const forced = new URLSearchParams(location.search).get('quality');
    this.fixed = forced === 'low' || forced === 'medium' || forced === 'high';
    this.hdr = !!gl?.getExtension('EXT_color_buffer_float') && forced !== 'low' && (!software || this.fixed);
    this.level = this.hdr ? forced === 'medium' ? 'medium' : 'high' : 'low';
  }

  get pixelRatio() { return this.level === 'high' ? 2 : this.level === 'medium' ? 1.5 : 1; }

  furnish(scene: T.Scene, renderer: T.WebGLRenderer, camera: T.PerspectiveCamera, wood: T.Texture) {
    this.scene = scene;
    this.renderer = renderer;
    this.desk = new T.MeshPhysicalMaterial({ map: wood, roughness: 0.55 });
    box(this.table, this.desk, 1.56, 0.034, 0.76, 0, -0.017, 0, 0.006);
    const feet = surface('#3e3934', 0.6, 0.6);
    for (const x of [-0.7,0.7]) for (const z of [-0.3,0.3]) box(this.table, feet, 0.05, 0.71, 0.05, x, -0.38, z);
    scene.add(this.people, this.table, this.home, this.open, this.meeting);
    const chairGroup = new T.Group();
    chair(chairGroup, 0.5, 0.82, -0.24);
    scene.add(chairGroup);
    box(scene, this.floor, 12, 0.04, 10, 0, -0.75, 0);
    const trim = surface('#ede8de');
    for (const [group,z] of [[this.home,-0.41],[this.open,-3.42],[this.meeting,-3.42]] as const) {
      box(group, this.wall, 14, 6, 0.04, 0, 1, z).castShadow = false;
      if (group === this.meeting) continue;
      const w = group === this.home ? 1.32 : 5.4, x = group === this.home ? -1.32 : -0.24;
      const glass = part(group, new T.PlaneGeometry(w, 1.45), this.sky, x, 0.89, z+0.03);
      glass.castShadow = false;
      const count = group === this.home ? 2 : 5;
      for (let i=0; i<=count; i++) box(group, trim, 0.038, 1.48, 0.055, x-w/2+w*i/count, 0.89, z+0.05);
      for (const y of [0.16,0.65,1.14,1.61]) box(group, trim, w+0.05, 0.036, 0.07, x, y, z+0.05);
      box(group, trim, w+0.1, 0.034, 0.135, x, 0.14, z+0.09, 0.005);
    }
    plant(scene);
    coffee(scene);
    laptop(scene, this.display);
    part(scene, new T.SphereGeometry(0.0015, 8, 6), this.standby, 0.16, 0.007, 0.004);
    extras(this.home, this.open, this.meeting);
    this.key.map = panes();
    Object.assign(this.key.shadow.camera, { near: 1.2, far: 9 });
    Object.assign(this.key.shadow, { bias: -0.0004, normalBias: 0.02, radius: 5 });
    scene.add(this.key, this.key.target);
    if (this.hdr) {
      const ao = this.ao = new Occlusion(scene, camera, 1, 1);
      ao.blendIntensity = 1;
      ao.updateGtaoMaterial({ radius: 0.08, distanceExponent: 1, thickness: 1, distanceFallOff: 1, scale: 1, samples: 16 });
      ao.updatePdMaterial({ lumaPhi: 10, depthPhi: 2, normalPhi: 3, radius: 4, radiusExponent: 1, rings: 2, samples: 16 });
    }
    this.quality(this.level);
    this.select(morning.id);
  }

  private quality(level: Quality) {
    this.level = level;
    this.renderer.domElement.dataset.quality = level;
    this.renderer.shadowMap.enabled = level !== 'low';
    this.key.castShadow = level !== 'low';
    this.key.shadow.map?.dispose();
    this.key.shadow.map = null;
    this.key.shadow.mapSize.setScalar(level === 'high' ? 2048 : 1024);
    if (this.ao) {
      this.ao.half = level === 'medium';
      this.renderer.setEffects(level === 'low' ? [] : [this.ao]);
    }
  }

  select(id: string) {
    const place = places.find(p => p.id === id) ?? morning;
    this.current = place;
    const night = place.exposure > 1;
    this.open.visible = id === 'open-office';
    this.meeting.visible = id === 'meeting-room';
    this.home.visible = !this.open.visible && !this.meeting.visible;
    this.table.scale.set(this.meeting.visible ? 2 : 1, 1, this.meeting.visible ? 1.4 : 1);
    this.scene.background = new T.Color(place.sky);
    this.scene.fog = night ? new T.FogExp2(place.sky, 0.05) : null;
    this.renderer.toneMappingExposure = place.exposure;
    const light = this.home.visible ? id : 'office';
    if (!this.boxes.has(light)) this.boxes.set(light, environment(this.renderer, night, !this.home.visible, this.hdr ? 256 : 64));
    this.scene.environment = this.boxes.get(light)!.texture;
    this.sky.color.fromArray(night ? [0.05,0.07,0.16] : [1.3,1.6,2.2]);
    this.wall.color.set(place.wall);
    this.floor.color.set(night ? '#221a16' : '#a98a68');
    this.desk.color.set(night ? '#8a6a52' : '#b98d63');
    this.key.color.set(place.sun);
    this.key.intensity = place.sunlight;
    if (this.meeting.visible) this.key.position.set(0, 2.6, -0.1);
    else this.key.position.set(-2.3, 2.3, -2.9);
    this.key.target.position.set(0.05, 0, 0.2);
    this.standby.visible = night;
    this.display.emissiveIntensity = night ? 0.08 : 0.55;
  }

  thumbnails(cards: HTMLButtonElement[]) {
    const renderer = this.renderer;
    const camera = new T.PerspectiveCamera(32, 16/9, 0.05, 40);
    camera.position.set(...SHOTS.wide.eye);
    camera.lookAt(...SHOTS.wide.target);
    const previous = this.current.id;
    const size = renderer.getSize(new T.Vector2());
    const ratio = renderer.getPixelRatio();
    const level = this.level;
    try {
      this.people.visible = false;
      this.quality('low');
      renderer.setPixelRatio(1);
      renderer.setSize(128, 72, false);
      for (const card of cards) {
        this.select(card.dataset.place!);
        renderer.render(this.scene, camera);
        card.querySelector('canvas')!.getContext('2d')?.drawImage(renderer.domElement, 0, 0);
      }
    } finally {
      this.people.visible = true;
      this.select(previous);
      renderer.setPixelRatio(ratio);
      renderer.setSize(size.x, size.y, false);
      this.quality(level);
    }
  }

  render(renderer: T.WebGLRenderer, scene: T.Scene, camera: T.PerspectiveCamera) {
    this.people.draw();
    const start = performance.now();
    renderer.render(scene, camera);
    if (!this.hdr || this.fixed) return;
    const next = this.budget.sample(start, performance.now() - start, this.level);
    if (this.level !== next) this.quality(next);
  }

  dispose() {
    this.key.shadow.dispose();
    this.key.map?.dispose();
    for (const target of this.boxes.values()) target.dispose();
    this.ao?.gtaoMaterial.dispose();
    this.ao?.blendMaterial.dispose();
    this.ao?.dispose();
  }
}

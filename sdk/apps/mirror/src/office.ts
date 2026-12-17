// The live pose, orbit controls and ring spotlight belong to LampStage. This view
// supplies the room and the final image. All distances are in metres, desk at y=0.
import * as T from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/examples/jsm/postprocessing/RenderPass.js';
import { GTAOPass } from 'three/examples/jsm/postprocessing/GTAOPass.js';
import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { StageView } from '../../lamp-school/src/lamp/stage.ts';
import morning from './places/morning.json' with { type: 'json' };

type Place = typeof morning;
const others = import.meta.glob<Place>(['./places/*.json', '!./places/morning.json'], { eager: true, import: 'default' });
export const places = [morning, ...Object.values(others)];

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

function plant(scene: T.Scene) {
  const pot = surface('#bf6947', 0.76);
  const green = ['#40613a', '#6d8743', '#274e39'].map(c => surface(c));
  const group = new T.Group();
  group.position.set(-0.785, 0, -0.164);
  scene.add(group);
  footprint(group, 0.117, 0.117, true);
  part(group, new T.CylinderGeometry(0.071, 0.052, 0.11, 40), pot, 0, 0.055, 0);
  part(group, new T.CylinderGeometry(0.075, 0.074, 0.019, 40), pot, 0, 0.106, 0);
  part(group, new T.CircleGeometry(0.07, 40), surface('#392c22'), 0, 0.116, 0).rotation.x = -Math.PI / 2;
  // Arched stems with tapered, folded blades.
  for (let i = 0; i < 17; i++) {
    const angle = i * 2.4, reach = 0.045 + 0.095 * (i / 17);
    const end = new T.Vector3(Math.cos(angle) * reach, 0.34 - i * 0.011, Math.sin(angle) * reach);
    const start = new T.Vector3(0, 0.11, 0);
    const mid = end.clone().lerp(start, 0.55);
    mid.y += 0.045;
    const stem = new T.QuadraticBezierCurve3(start, mid, end);
    part(group, new T.TubeGeometry(stem, 8, 0.0014, 4), green[0], 0, 0, 0);
    const blade = new T.PlaneGeometry(1, 1, 2, 12);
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

function coffee(scene: T.Scene) {
  const mug = new T.Group();
  mug.position.set(-0.137, 0, 0.045);
  mug.rotation.y = 0.15;
  scene.add(mug);
  footprint(mug, 0.083, 0.083, true);
  const glaze = surface('#d1e3dc', 0.25);
  const profile = [[0, 0], [0.034, 0], [0.039, 0.004], [0.042, 0.087],
    [0.041, 0.089], [0.039, 0.089], [0.038, 0.087], [0.036, 0.009], [0, 0.009]];
  part(mug, new T.LatheGeometry(profile.map(([r, y]) => new T.Vector2(r, y)), 48), glaze, 0, 0, 0);
  part(mug, new T.TorusGeometry(0.026, 0.0055, 10, 36), glaze, 0.043, 0.048, 0);
  part(mug, new T.CircleGeometry(0.038, 48), surface('#371b0c', 0.16), 0, 0.075, 0).rotation.x = -Math.PI / 2;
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
    for (let i = 0; i < 17; i++) {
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

function laptop(scene: T.Scene, display: T.Material) {
  const body = new T.Group();
  body.position.set(0.073, 0, -0.135);
  body.rotation.y = -0.27;
  scene.add(body);
  footprint(body, 0.34, 0.22, false);
  const alloy = surface('#979fa7', 0.33, 0.74), dark = surface('#181a20', 0.47);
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

export class Office implements StageView {
  readonly framing = { height: 0.278, width: 0.19, offset: 0.063, centerY: 0.206 };
  private scene!: T.Scene;
  private composer?: EffectComposer;
  private ao?: GTAOPass;
  private environment?: T.WebGLRenderTarget;
  private sun = new T.DirectionalLight();
  private fill = new T.HemisphereLight('#fff6ed', '#c79566');
  private wall = surface('#ffffff');
  private sky = new T.MeshBasicMaterial({ map: landscape(true) });
  private display = new T.MeshBasicMaterial({ map: landscape(false) });
  private size = new T.Vector2();

  furnish(scene: T.Scene, renderer: T.WebGLRenderer, camera: T.PerspectiveCamera, wood: T.Texture) {
    this.scene = scene;
    // Software WebGL can spend seconds in a shadow pass. Keep live controls
    // responsive there with direct lighting and the stage's contact texture.
    const gl = renderer.getContext();
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    const software = info && /swiftshader|llvmpipe|software rasterizer/i.test(gl.getParameter(info.UNMASKED_RENDERER_WEBGL));
    if (software) renderer.shadowMap.enabled = false;
    renderer.toneMapping = T.NeutralToneMapping;
    renderer.toneMappingExposure = 1;
    const pmrem = new T.PMREMGenerator(renderer);
    const room = new RoomEnvironment();
    this.environment = pmrem.fromScene(room, 0.04, 0.1, 100, { size: 128 });
    scene.environment = this.environment.texture;
    room.dispose();
    pmrem.dispose();

    const desk = new T.MeshPhysicalMaterial({ map: wood, roughness: 0.54, clearcoat: 0.12, clearcoatRoughness: 0.5 });
    box(scene, desk, 1.85, 0.04, 0.96, 0, -0.02, 0, 0.006);
    box(scene, this.wall, 10, 5, 0.04, 0, 1, -0.57);
    box(scene, surface('#604736'), 10, 0.04, 9, 0, -0.75, 0);
    const trim = surface('#ede8de');
    const glass = part(scene, new T.PlaneGeometry(1.32, 1.45), this.sky, -1.32, 0.88, -0.545);
    glass.castShadow = false;
    for (const x of [-1.98, -1.32, -0.66]) box(scene, trim, 0.038, 1.48, 0.055, x, 0.88, -0.512);
    for (const y of [0.15, 0.65, 1.6]) box(scene, trim, 1.37, 0.036, 0.07, -1.32, y, -0.51);
    box(scene, trim, 1.42, 0.034, 0.135, -1.32, 0.134, -0.482, 0.005);
    plant(scene);
    coffee(scene);
    laptop(scene, this.display);
    this.sun.position.set(-2.6, 1.8, -0.38);
    this.sun.target.position.set(-0.32, 0, 0);
    this.sun.castShadow = true;
    Object.assign(this.sun.shadow.camera, { left: -1, right: 1, bottom: -1, top: 1, near: 0.1, far: 5 });
    this.sun.shadow.camera.updateProjectionMatrix();
    this.sun.shadow.mapSize.setScalar(1024);
    this.sun.shadow.normalBias = 0.0015;
    this.sun.shadow.bias = -0.00025;
    this.sun.shadow.radius = 4;
    scene.add(this.sun, this.sun.target, this.fill);
    this.select(morning);

    // Devices without a floating-point render target still get the same room.
    if (software || !renderer.extensions.has('EXT_color_buffer_float')) return;
    const composer = new EffectComposer(renderer);
    this.composer = composer;
    composer.setPixelRatio(1);
    const ao = new GTAOPass(scene, camera, 1, 1);
    this.ao = ao;
    ao.updateGtaoMaterial({ radius: 0.045, thickness: 0.018, samples: 8 });
    ao.updatePdMaterial({ samples: 6, radius: 4 });
    ao.blendIntensity = 0.62;
    composer.addPass(new RenderPass(scene, camera));
    composer.addPass(ao);
    composer.addPass(new OutputPass());
  }

  select(place: Place) {
    this.scene.background = new T.Color(place.sky);
    this.scene.fog = new T.FogExp2(place.sky, 0.105);
    this.scene.environmentIntensity = place.environment;
    this.sky.color.set(place.sky);
    this.wall.color.set(place.wall);
    this.sun.color.set(place.sun);
    this.sun.intensity = place.sunlight;
    this.fill.intensity = place.ambient;
    this.display.color.set(place.screen);
  }

  render(renderer: T.WebGLRenderer, scene: T.Scene, camera: T.PerspectiveCamera) {
    if (!this.composer) return renderer.render(scene, camera);
    const { width, height } = renderer.domElement;
    if (this.size.x !== width || this.size.y !== height) {
      this.size.set(width, height);
      const scale = Math.min(1, 1600 / Math.max(width, height));
      this.composer.setSize(Math.round(width * scale), Math.round(height * scale));
      // Contact shading is low frequency. Composite it over full-resolution colour.
      this.ao?.setSize(Math.ceil(width * scale / 2), Math.ceil(height * scale / 2));
    }
    this.composer.render();
  }

  dispose() {
    this.sun.shadow.dispose();
    this.environment?.dispose();
    this.ao?.gtaoMaterial.dispose();
    this.ao?.blendMaterial.dispose();
    this.composer?.passes.forEach(pass => pass.dispose());
    this.composer?.dispose();
  }
}

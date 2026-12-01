// The scene of the twin: the renderer, the camera, the lights, the lamp's rigged CAD, the ring's 32 lights and the ghost.
// It draws; it knows nothing of the lamp's link, the sliders or the try-it panel (index.html owns those).
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';

// `view`: the element the canvas goes in. `model`: the lamp's description (model.json). `loadLamp()` and `loadGhost()`:
// give the loaded glTF of the lamp (retrying, with its own refusal line) and a second copy of it (or null).
export async function buildScene({ view, model, loadLamp, loadGhost }) {
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  view.prepend(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 10);
  camera.position.set(0.45, 0.35, 0.55);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(0, 0.17, 0);
  scene.background = new THREE.Color(getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
  scene.add(new THREE.HemisphereLight(0xffffff, 0x555555, 0.9));
  const sun = new THREE.DirectionalLight(0xffffff, 0.9);
  sun.position.set(1, 2, 1.5);
  scene.add(sun);
  const floor = new THREE.Mesh(new THREE.CircleGeometry(0.5, 64), new THREE.MeshStandardMaterial({ color: 0x888478, roughness: 1 }));
  floor.rotation.x = -Math.PI / 2;
  scene.add(floor);
  const resize = () => {
    const { clientWidth: w, clientHeight: h } = view;
    renderer.setSize(w, h);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  };
  addEventListener('resize', resize);
  // The view's column can change size without the window changing (the try-it page's layout arrives after this runs).
  new ResizeObserver(resize).observe(view);
  resize();

  // The light: a glow where the head's light is, coloured as the ring draws
  // each of its ten colours (lamp_msgs::Light::TINTS), its level 1 to 5.
  const TINTS = { yellow: [1, 0.8, 0], red: [1, 0, 0], green: [0, 1, 0.12], blue: [0, 0.22, 1], cyan: [0, 0.9, 1],
    purple: [0.62, 0, 1], orange: [1, 0.34, 0], pink: [1, 0.22, 0.42], white: [1, 0.88, 0.72], warm: [1, 0.55, 0] };
  const glow = new THREE.PointLight(0xffb060, 0, 0.6);
  const glowRange = (size) => (glow.distance = size);
  // `disc` is no longer drawn: it only carries the light's colour for the status swatch below.
  const disc = new THREE.Mesh(new THREE.SphereGeometry(0.012, 24, 16), new THREE.MeshBasicMaterial({ color: 0x222222 }));

  const bones = {};
  const rest = {};
  const gltf = await loadLamp();
  scene.add(gltf.scene);
  gltf.scene.traverse((node) => {
    for (const joint of model.joints) if (node.name === joint.bone) { bones[joint.name] = node; rest[joint.name] = node.quaternion.clone(); }
  });
  // Frame the whole lamp, from a little above and to its side. Its skinned
  // parts' bounds are the bind pose's, so the box is the base's and the arm's
  // reach above it: about 0.4 m standing.
  const box = new THREE.Box3().setFromObject(gltf.scene);
  const reach = model.joints.reduce((sum, joint) => sum + Math.hypot(...joint.origin_m), 0);
  const size = Math.max(box.getSize(new THREE.Vector3()).length(), reach * 1.6);
  controls.target.set(0, box.min.y + reach * 0.55, 0);
  camera.position.copy(controls.target).add(new THREE.Vector3(0.9, 0.35, 1.1).normalize().multiplyScalar(size * 2.2));
  camera.near = size / 100;
  camera.far = size * 20;
  camera.updateProjectionMatrix();
  floor.scale.setScalar(size * 2);
  floor.position.y = box.min.y;
  glowRange(size);
  const head = bones[model.chain[model.chain.length - 1]];
  // The ring: 32 small lights round the head's opening, in the head bone's own
  // frame (y along the shade's axis; measured from lamp.glb: the rim is at
  // y 0.07 to 0.08 m, 0.10 m out, so the ring sits just inside it). Each shows
  // one pixel of the ring when the lamp says them (`light.shows.pixels`, 32 of
  // `#rrggbb`), else the light's one colour on all 32.
  const RING = { pixels: 32, y: 0.072, radius: 0.072, centre: [0, -0.017] };
  const DOT_GAIN = 1.8;
  const pixelDots = [];
  for (let i = 0; i < RING.pixels; i++) {
    const dot = new THREE.Mesh(new THREE.SphereGeometry(0.0045, 12, 8), new THREE.MeshBasicMaterial({ color: 0x222222 }));
    const turn = (i / RING.pixels) * Math.PI * 2;
    dot.position.set(RING.centre[0] + Math.cos(turn) * RING.radius, RING.y, RING.centre[1] + Math.sin(turn) * RING.radius);
    pixelDots.push(dot);
  }
  if (head) { head.add(glow); glow.position.set(RING.centre[0], RING.y - 0.01, RING.centre[1]); for (const dot of pixelDots) head.add(dot); }

  // The ghost: a second, faint copy of the lamp posed as the slider ASKED, shown only while the body will cut an ask (reach.js). The same
  // file loaded again, so its bones are its own; if it cannot be loaded the page has no ghost and works as before.
  const ghost = await loadGhost();
  const ghostBones = {};
  if (ghost) {
    ghost.scene.visible = false;
    ghost.scene.traverse((node) => {
      for (const joint of model.joints) if (node.name === joint.bone) ghostBones[joint.name] = node;
      if (node.isMesh) {
        const faint = (material) => { const copy = material.clone(); copy.transparent = true; copy.opacity = 0.25; copy.depthWrite = false; return copy; };
        node.material = Array.isArray(node.material) ? node.material.map(faint) : faint(node.material);
      }
    });
    scene.add(ghost.scene);
  }

  return { renderer, scene, camera, controls, glow, disc, gltf, bones, rest, head, size, box, reach, ghost, ghostBones, pixelDots, RING, DOT_GAIN, TINTS };
}

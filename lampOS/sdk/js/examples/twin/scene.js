// The scene of the twin: the renderer, the camera, the lights, the lamp's rigged CAD, the ring's 32 lights and the ghost.
// It draws; it knows nothing of the lamp's link, the sliders or the try-it panel (index.html owns those).
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';

// `view`: the element the canvas goes in. `model`: the lamp's description (model.json). `loadLamp()` and `loadGhost()`:
// give the loaded glTF of the lamp (retrying, with its own refusal line) and a second copy of it (or null).
/** What the page says when this browser cannot draw in 3D (blue's report, item 18: a blank page and only "waiting for body.state"). */
export const NO_WEBGL = 'This browser cannot draw the lamp in 3D: WebGL is off or missing (no graphics card, hardware acceleration off, or a headless ' +
  'browser). Turn hardware acceleration on or try another browser; headless Chrome needs --use-angle=swiftshader --enable-unsafe-swiftshader. ' +
  'The lamp itself runs: a program of yours still pairs with it and talks to it.';

export async function buildScene({ view, model, loadLamp, loadGhost, headCircle, screenCircle }) {
  let renderer;
  // three.js throws when no WebGL context can be made: said as NO_WEBGL (`noWebgl`), for the page to show instead of a blank view.
  try { renderer = new THREE.WebGLRenderer({ antialias: true }); }
  catch (error) { throw Object.assign(new Error(NO_WEBGL), { noWebgl: true, cause: error }); }
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 0.8;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  view.prepend(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 10);
  camera.position.set(0.45, 0.35, 0.55);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(0, 0.17, 0);
  // A dim room: a dark gradient backdrop, a studio environment (made here, no file) for the lamp's reflections, one soft key light
  // that casts the lamp's shadow, and a desk that fades into the dark. The ring's own light is the brightest thing in it.
  const room = (() => {
    const c = document.createElement('canvas');
    c.width = 2;
    c.height = 256;
    const g = c.getContext('2d');
    const grad = g.createLinearGradient(0, 0, 0, 256);
    grad.addColorStop(0, '#2a2f3a');
    grad.addColorStop(1, '#0b0c0f');
    g.fillStyle = grad;
    g.fillRect(0, 0, 2, 256);
    const t = new THREE.CanvasTexture(c);
    t.colorSpace = THREE.SRGBColorSpace;
    return t;
  })();
  scene.background = room;
  {
    // The environment: a dark box with two soft panels (a key and a rim), read once into a reflection map.
    const env = new THREE.Scene();
    env.add(new THREE.Mesh(new THREE.BoxGeometry(10, 10, 10), new THREE.MeshBasicMaterial({ color: 0x14161b, side: THREE.BackSide })));
    for (const [x, y, z, w, h, k] of [[3, 4, 3, 3, 2, 6], [-4, 2, -3, 2, 4, 2.5], [0, 5, -2, 6, 1, 1.5]]) {
      const panel = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ color: new THREE.Color(k, k, k * 1.05) }));
      panel.position.set(x, y, z);
      panel.lookAt(0, 0, 0);
      env.add(panel);
    }
    const pmrem = new THREE.PMREMGenerator(renderer);
    scene.environment = pmrem.fromScene(env, 0.04).texture;
    pmrem.dispose();
  }
  scene.add(new THREE.HemisphereLight(0x9aa7c4, 0x1a1712, 0.35));
  const sun = new THREE.DirectionalLight(0xfff1e0, 1.6);
  sun.position.set(0.6, 1.4, 0.9);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.bias = -0.0004;
  sun.shadow.normalBias = 0.002;
  sun.shadow.radius = 5;
  scene.add(sun);
  scene.add(sun.target);
  // The desk: a round of warm wood-dark, rough, fading to the room at its edge (an alpha map), receiving the lamp's shadow and its light.
  const fade = (() => {
    const c = document.createElement('canvas');
    c.width = c.height = 256;
    const g = c.getContext('2d');
    const grad = g.createRadialGradient(128, 128, 20, 128, 128, 128);
    grad.addColorStop(0, '#fff');
    grad.addColorStop(0.6, '#bbb');
    grad.addColorStop(1, '#000');
    g.fillStyle = grad;
    g.fillRect(0, 0, 256, 256);
    return new THREE.CanvasTexture(c);
  })();
  const floor = new THREE.Mesh(new THREE.CircleGeometry(0.5, 96), new THREE.MeshStandardMaterial({ color: 0x4a3f34, roughness: 0.72, metalness: 0.05, transparent: true, alphaMap: fade }));
  floor.name = 'desk-disc';
  floor.rotation.x = -Math.PI / 2;
  floor.receiveShadow = true;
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
  // The ring's light leaves the shade forwards (the shade's axis is the head bone's y), as a cone: a lamp pointing at the desk lights the desk,
  // one pointing at the room lights the room. It was a bulb that lit the desk under the base whatever way the head faced.
  const glow = new THREE.SpotLight(0xffb060, 0, 0.6, 0.75, 0.9, 2);
  const glowAim = new THREE.Object3D();
  const glowRange = (size) => (glow.distance = size);
  // `disc` is no longer drawn: it only carries the light's colour for the status swatch below.
  const disc = new THREE.Mesh(new THREE.SphereGeometry(0.012, 24, 16), new THREE.MeshBasicMaterial({ color: 0x222222 }));

  const bones = {};
  const rest = {};
  const gltf = await loadLamp();
  scene.add(gltf.scene);
  gltf.scene.traverse((node) => {
    if (!node.isMesh) return;
    node.castShadow = true;
    for (const m of Array.isArray(node.material) ? node.material : [node.material]) if (m?.isMeshStandardMaterial) m.envMapIntensity = 1.1;
  });
  gltf.scene.traverse((node) => {
    for (const joint of model.joints) if (node.name === joint.bone) { bones[joint.name] = node; rest[joint.name] = node.quaternion.clone(); }
  });
  // Frame the whole lamp, from a little above and to its side. Its skinned
  // parts' bounds are the bind pose's, so the box is the base's and the arm's
  // reach above it: about 0.4 m standing.
  const box = new THREE.Box3().setFromObject(gltf.scene);
  const reach = model.joints.reduce((sum, joint) => sum + Math.hypot(...joint.origin_m), 0);
  const size = Math.max(box.getSize(new THREE.Vector3()).length(), reach * 1.6);
  controls.target.set(0, box.min.y + reach * 0.5, 0);
  camera.position.copy(controls.target).add(new THREE.Vector3(0.9, 0.35, 1.1).normalize().multiplyScalar(size * 1.4));
  camera.near = size / 100;
  camera.far = size * 20;
  camera.updateProjectionMatrix();
  floor.scale.setScalar(size * 2);
  sun.position.set(0.6, 1.4, 0.9).normalize().multiplyScalar(size * 3);
  sun.shadow.camera.left = sun.shadow.camera.bottom = -size;
  sun.shadow.camera.right = sun.shadow.camera.top = size;
  sun.shadow.camera.near = size * 0.5;
  sun.shadow.camera.far = size * 8;
  sun.shadow.camera.updateProjectionMatrix();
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
  const haloTexture = (() => {
    const c = document.createElement('canvas');
    c.width = c.height = 64;
    const g = c.getContext('2d');
    const grad = g.createRadialGradient(32, 32, 0, 32, 32, 32);
    grad.addColorStop(0, 'rgba(255,255,255,1)');
    grad.addColorStop(0.25, 'rgba(255,255,255,0.45)');
    grad.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = grad;
    g.fillRect(0, 0, 64, 64);
    return new THREE.CanvasTexture(c);
  })();
  for (let i = 0; i < RING.pixels; i++) {
    const dot = new THREE.Mesh(new THREE.SphereGeometry(0.0045, 12, 8), new THREE.MeshBasicMaterial({ color: 0x222222 }));
    const turn = (i / RING.pixels) * Math.PI * 2;
    dot.position.set(RING.centre[0] + Math.cos(turn) * RING.radius, RING.y, RING.centre[1] + Math.sin(turn) * RING.radius);
    pixelDots.push(dot);
    // A soft additive halo on each pixel, in the pixel's own colour (read from the dot each frame: index.html sets the dots).
    const halo = new THREE.Sprite(new THREE.SpriteMaterial({ map: haloTexture, color: 0x222222, blending: THREE.AdditiveBlending, depthWrite: false, transparent: true, toneMapped: false }));
    halo.scale.setScalar(0.05);
    halo.renderOrder = 2;
    dot.add(halo);
    dot.onBeforeRender = () => halo.material.color.copy(dot.material.color).multiplyScalar(0.55);
  }
  if (head) { head.add(glow); head.add(glowAim); glowAim.position.set(RING.centre[0], RING.y + 1, RING.centre[1]); glow.target = glowAim; glow.position.set(RING.centre[0], RING.y - 0.01, RING.centre[1]); for (const dot of pixelDots) head.add(dot); }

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

  // Is a pixel on the lamp's head? The head is the shade (about 0.09 m round, its middle a little inside the ring's rim, in the head bone's own
  // frame): a pointer within that ball's circle on the screen is on the head. Rays against the CAD's parts do not follow the pose (the parts are
  // skinned: bent by the bones on the graphics card, so the computer's copy sits where the lamp is folded, and the click met the head where it
  // is not drawn), and a circle is also what a finger on a screen wants: no corner of the shade that does not answer. Returns the point on the
  // head's depth plane under the pointer (where a ripple goes), or null. `x`, `y`: CSS pixels from the view's top left; `w`, `h`: its size.
  const HEAD = { centre: [RING.centre[0], 0.03, RING.centre[1]], radius: 0.09 };
  const pickHead = (x, y, w, h) => {
    if (!head || x < 0 || y < 0 || x >= w || y >= h) return null;
    const circle = headCircle({ THREE, camera, head, centre: HEAD.centre, radius: HEAD.radius, width: w, height: h });
    if (Math.hypot(x - circle.x, y - circle.y) > circle.r) return null;
    const centre = circle.middle;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2((x / w) * 2 - 1, -(y / h) * 2 + 1), camera);
    const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()).negate(), centre);
    return ray.ray.intersectPlane(plane, new THREE.Vector3());
  };

  // A touch on the lamp, shown at once where it landed (before the lamp has said anything): a ring that opens and fades. `press` is the
  // finger going down (small, quick), `tap` is a tap let go, `pet` is the hold that became a pet (a warm, slower pulse).
  const ripples = new Set();
  const ripple = (point, kind = 'tap') => {
    const warm = kind === 'pet';
    const life = warm ? 1100 : kind === 'press' ? 350 : 650;
    const mesh = new THREE.Mesh(
      new THREE.RingGeometry(0.8, 1, 48),
      new THREE.MeshBasicMaterial({ color: warm ? 0xffb27a : 0xffffff, transparent: true, opacity: 0.9, depthTest: false, depthWrite: false, side: THREE.DoubleSide, toneMapped: false }),
    );
    mesh.renderOrder = 10;
    mesh.position.copy(point);
    const born = performance.now();
    const reach = size * (warm ? 0.09 : 0.06);
    mesh.onBeforeRender = (_r, _s, cam) => {
      const t = (performance.now() - born) / life;
      mesh.quaternion.copy(cam.quaternion);
      mesh.scale.setScalar(Math.max(1e-4, reach * (0.25 + (warm ? 0.75 + 0.15 * Math.sin(t * 9) : 0.75) * Math.min(1, t * 1.4))));
      mesh.material.opacity = 0.9 * Math.max(0, 1 - t);
      if (t >= 1) queueMicrotask(() => { scene.remove(mesh); mesh.geometry.dispose(); mesh.material.dispose(); ripples.delete(mesh); });
    };
    ripples.add(mesh);
    scene.add(mesh);
  };

  // The base's button: a small dome on the base's top, front right, where a finger finds it. Its height is found by dropping a ray on the base (the
  // base is not skinned, so the ray is true), so it sits on whatever the CAD's top is. `pressButton(true|false)` sinks and lights it while a finger is
  // on it; `pickButton` is a circle on the screen as the head's is.
  const BUTTON = { x: 0.78, z: 0.78, radius: 0.016 };
  const baseMeshes = [];
  gltf.scene.traverse((node) => { if (node.isMesh && !node.isSkinnedMesh) baseMeshes.push(node); });
  // The point on the base's top at a share (0 to 1) of the box's width and depth, found by dropping a ray on the base's parts.
  const topAt = (fx, fz) => {
    const at = new THREE.Vector3(box.min.x + (box.max.x - box.min.x) * fx, 0, box.min.z + (box.max.z - box.min.z) * fz);
    const hit = new THREE.Raycaster(new THREE.Vector3(at.x, box.max.y + 1, at.z), new THREE.Vector3(0, -1, 0)).intersectObjects(baseMeshes, false)[0];
    at.y = hit ? hit.point.y : box.min.y + (box.max.y - box.min.y) * 0.2;
    return at;
  };
  const buttonAt = topAt(BUTTON.x, BUTTON.z);
  const buttonMaterial = new THREE.MeshStandardMaterial({ color: 0xdedbd5, roughness: 0.35, emissive: 0xffa060, emissiveIntensity: 0 });
  const buttonMesh = new THREE.Mesh(new THREE.SphereGeometry(BUTTON.radius, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2), buttonMaterial);
  buttonMesh.scale.y = 0.35;
  buttonMesh.position.copy(buttonAt);
  buttonMesh.castShadow = true;
  scene.add(buttonMesh);
  let buttonDown = false;
  const pressButton = (down) => { buttonDown = !!down; };
  buttonMesh.onBeforeRender = () => {
    const to = buttonDown ? 1 : 0;
    buttonMaterial.emissiveIntensity += (to - buttonMaterial.emissiveIntensity) * 0.35;
    buttonMesh.position.y = buttonAt.y - BUTTON.radius * 0.12 * buttonMaterial.emissiveIntensity;
  };
  const pickButton = (x, y, w, h) => {
    if (x < 0 || y < 0 || x >= w || y >= h) return null;
    const circle = screenCircle({ THREE, camera, middle: buttonAt, radius: BUTTON.radius * 1.6, width: w, height: h });
    return Math.hypot(x - circle.x, y - circle.y) <= Math.max(circle.r, 14) ? buttonAt.clone() : null;
  };

  // The tap spot: where a touch on the shade counts as a tap or a pet (the head's hit circle stays, so a touch anywhere on the shade still counts).
  // It is not drawn: nothing glows or pulses on the shade. Only while the pointer is over it or a finger is on it, a faint soft oval shows. In the head
  // bone's own frame, a few millimetres off the surface; a sprite, so it faces the viewer, hidden by the shade when it is on the far side.
  const SPOT = { angle: 240, y: 0.06, radius: 0.082 };
  const spotLocal = new THREE.Vector3(RING.centre[0] + Math.cos((SPOT.angle * Math.PI) / 180) * SPOT.radius, SPOT.y, RING.centre[1] + Math.sin((SPOT.angle * Math.PI) / 180) * SPOT.radius);
  const spotTexture = (() => {
    const c = document.createElement('canvas');
    c.width = 128;
    c.height = 64;
    const g = c.getContext('2d');
    g.save();
    g.scale(2, 1);
    const grad = g.createRadialGradient(32, 32, 0, 32, 32, 30);
    grad.addColorStop(0, 'rgba(190,255,170,1)');
    grad.addColorStop(0.35, 'rgba(110,220,110,0.85)');
    grad.addColorStop(0.7, 'rgba(60,170,80,0.35)');
    grad.addColorStop(1, 'rgba(40,150,70,0)');
    g.fillStyle = grad;
    g.fillRect(0, 0, 64, 64);
    g.restore();
    return new THREE.CanvasTexture(c);
  })();
  const spotMaterial = new THREE.SpriteMaterial({ map: spotTexture, transparent: true, opacity: 0, depthWrite: false, toneMapped: false });
  const spotMark = new THREE.Sprite(spotMaterial);
  spotMark.scale.set(0.075, 0.038, 1);
  spotMark.position.copy(spotLocal);
  spotMark.renderOrder = 8;
  if (head) head.add(spotMark);
  // Faintly there while the pointer is over it or a finger is on it; otherwise not drawn.
  let spotLit = false;
  const lightSpot = (on) => { spotLit = !!on; };
  spotMark.onBeforeRender = () => { spotMaterial.opacity += ((spotLit ? 0.3 : 0) - spotMaterial.opacity) * 0.3; };
  const spotWorld = () => { head.updateWorldMatrix(true, false); return head.localToWorld(spotLocal.clone()); };
  // Is a screen point on the spot (a finger-sized circle round it)? Returns the spot's place in the world, or null.
  const pickSpot = (x, y, w, h) => {
    if (!head || x < 0 || y < 0 || x >= w || y >= h) return null;
    const middle = spotWorld();
    const circle = screenCircle({ THREE, camera, middle, radius: 0.02 * head.matrixWorld.getMaxScaleOnAxis(), width: w, height: h });
    return Math.hypot(x - circle.x, y - circle.y) <= Math.max(circle.r, 16) ? middle : null;
  };

  // The lamp's voice, as the page's audio says it (audio.js: 'off' | 'listening' | 'muted' | 'denied' | 'speaking'; index.html passes them on).
  // Listening: a small microphone mark in the shade's opening that breathes slowly, as a listening thing does. Muted: the mark struck through and
  // still, red. Denied: struck through, amber. Speaking: soft rings open from the speaker's grille on the base, one after another. Nothing moves
  // unprompted but these (the lamp's own motion is the body's).
  const micTexture = (slash) => {
    const c = document.createElement('canvas');
    c.width = c.height = 128;
    const g = c.getContext('2d');
    g.strokeStyle = g.fillStyle = '#fff';
    g.lineWidth = 9;
    g.lineCap = 'round';
    g.beginPath();
    g.roundRect(48, 18, 32, 56, 16);
    g.fill();
    g.beginPath();
    g.arc(64, 62, 30, 0.15 * Math.PI, 0.85 * Math.PI);
    g.stroke();
    g.beginPath();
    g.moveTo(64, 94);
    g.lineTo(64, 110);
    g.moveTo(46, 110);
    g.lineTo(82, 110);
    g.stroke();
    if (slash) {
      g.strokeStyle = '#fff';
      g.lineWidth = 11;
      g.beginPath();
      g.moveTo(24, 16);
      g.lineTo(104, 112);
      g.stroke();
    }
    return new THREE.CanvasTexture(c);
  };
  const micOn = new THREE.Sprite(new THREE.SpriteMaterial({ map: micTexture(false), color: 0xffffff, transparent: true, opacity: 0, depthTest: false, toneMapped: false }));
  const micOff = new THREE.Sprite(new THREE.SpriteMaterial({ map: micTexture(true), color: 0xff5040, transparent: true, opacity: 0, depthTest: false, toneMapped: false }));
  for (const mark of [micOn, micOff]) {
    mark.scale.setScalar(0.05);
    mark.position.set(RING.centre[0], RING.y - 0.01, RING.centre[1]);   // the middle of the shade's opening, where the lamp's face is
    mark.renderOrder = 12;
    if (head) head.add(mark);
  }
  const grille = topAt(0.15, 0.55);
  const speakRings = [0, 1, 2].map(() => {
    const ring = new THREE.Mesh(new THREE.RingGeometry(0.9, 1, 48), new THREE.MeshBasicMaterial({ color: 0xffe2b8, transparent: true, opacity: 0, depthWrite: false, side: THREE.DoubleSide, toneMapped: false }));
    ring.rotation.x = -Math.PI / 2;
    ring.position.copy(grille).y += size * 0.002;
    ring.renderOrder = 9;
    scene.add(ring);
    return ring;
  });
  // `look` is voice-look.js's: { mark: 'listening' | 'muted' | 'denied' | 'off', rings, dim }; the microphone and the speech are kept apart.
  let voice = { mark: 'off', rings: false, dim: false };
  const setVoice = (look) => { voice = look; };
  const voiceTick = () => {
    const t = performance.now() / 1000;
    micOn.material.opacity = voice.mark === 'listening' ? (voice.dim ? 0.5 : 0.72 + 0.25 * Math.sin((t * Math.PI * 2) / 2.6)) : 0;
    micOff.material.opacity = voice.mark === 'muted' || voice.mark === 'denied' ? 0.9 : 0;
    micOff.material.color.set(voice.mark === 'denied' ? 0xffb020 : 0xff5040);
    speakRings.forEach((ring, i) => {
      const phase = voice.rings ? (((t / 1.4) + i / speakRings.length) % 1) : -1;
      ring.visible = phase >= 0;
      if (phase >= 0) { ring.scale.setScalar(size * (0.012 + 0.07 * phase)); ring.material.opacity = 0.7 * (1 - phase); }
    });
  };
  scene.onBeforeRender = voiceTick;

  return { setVoice, lightSpot, pickSpot, pickHead, pickButton, pressButton, ripple, renderer, scene, camera, controls, glow, disc, gltf, bones, rest, head, size, box, reach, ghost, ghostBones, pixelDots, RING, DOT_GAIN, TINTS };
}

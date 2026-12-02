// The room around the lamp, drawn from the frames a MuJoCo body sends (one JSON message at a time, metres from the lamp's base, y up; an object's y is its centre).
// Joints and the ring do not come here: they come through the lamp's own state, as without a room. A frame holds a person stand-in and a few plain objects.
const KINDS = new Set(['box', 'cylinder', 'sphere']);
const num = (value, fallback = 0, limit = 10) => (Number.isFinite(value) ? Math.max(-limit, Math.min(limit, value)) : fallback);
const colour = (value) => (typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value) ? value : '#b8a58c');

// One message's text to what the page draws, or null when it is not a frame. A bad part is left out, never thrown.
export const parseFrame = (text) => {
  let frame;
  try { frame = typeof text === 'string' ? JSON.parse(text) : text; } catch { return null; }
  if (!frame || typeof frame !== 'object' || frame.v !== 1) return null;
  const p = frame.person;
  const person = p && typeof p === 'object'
    ? { x: num(p.x), z: num(p.z), yaw: num(p.yaw, 0, 720), height: num(p.height, 1.7, 2.5) || 1.7 }
    : null;
  const objects = (Array.isArray(frame.objects) ? frame.objects : []).slice(0, 24).flatMap((o) => {
    if (!o || typeof o.id !== 'string' || !KINDS.has(o.kind)) return [];
    const size = Array.isArray(o.size) ? o.size.slice(0, 3).map((s) => Math.max(0.005, num(s, 0.05, 3))) : [];
    while (size.length < 3) size.push(0.05);
    return [{ id: o.id.slice(0, 32), kind: o.kind, size, x: num(o.x), y: num(o.y), z: num(o.z), yaw: num(o.yaw, 0, 720), color: colour(o.color) }];
  });
  return { person, objects };
};

// What changes between two parsed frames, so a still room costs nothing: ids to add, move, and remove.
export const diffRoom = (before, after) => {
  const had = new Map((before?.objects ?? []).map((o) => [o.id, o]));
  const has = new Set(after.objects.map((o) => o.id));
  return {
    add: after.objects.filter((o) => !had.has(o.id) || had.get(o.id).kind !== o.kind || had.get(o.id).size.join() !== o.size.join() || had.get(o.id).color !== o.color),
    move: after.objects.filter((o) => had.has(o.id) && (had.get(o.id).x !== o.x || had.get(o.id).y !== o.y || had.get(o.id).z !== o.z || had.get(o.id).yaw !== o.yaw)),
    remove: [...had.keys()].filter((id) => !has.has(id)),
  };
};

// The socket: newest frame wins, a lost socket is retried slowly and says nothing (the lamp alone is a fine view).
export const connectWorld = (url, onFrame, { WebSocketImpl = globalThis.WebSocket, later = setTimeout, wait = [1000, 2000, 5000, 10000] } = {}) => {
  let socket; let stopped = false; let tries = 0; let timer;
  const open = () => {
    if (stopped) return;
    try { socket = new WebSocketImpl(url); } catch { return retry(); }
    socket.onopen = () => { tries = 0; };
    socket.onmessage = (message) => { const frame = parseFrame(message.data); if (frame) onFrame(frame); };
    socket.onclose = retry;
    socket.onerror = () => {};
  };
  const retry = () => { if (!stopped) timer = later(open, wait[Math.min(tries++, wait.length - 1)]); };
  open();
  return { stop() { stopped = true; clearTimeout(timer); try { socket?.close(); } catch { /* already closed */ } } };
};

// The room. The stream is in the lamp-base frame (x to the lamp's right, y up, z to its front, desk top y = 0); the twin's lamp faces +x of its own
// scene (the rigged CAD's front), so a stream point (x, y, z) is drawn at (z, y, x): a mirror, as the stream's axes are left-handed. A frame's yaw turns the other way.
export const toScene = ({ x = 0, y = 0, z = 0, yaw = 0 }) => ({ x: z, y, z: x, yaw: -yaw });
// The stand-in's walk. `speed` is metres a second (from the stream's positions); the legs and arms swing about the hip and the shoulder while it moves and are still
// when it stops. `facing` turns the figure the way it walks (the scene's lamp faces +x, a turn about y by t takes +x to (cos t, -sin t)), and keeps the way it faced when it
// stands, or the stream's own yaw if it never moved.
export const walkPose = (phase, speed) => {
  const k = Math.min(1, speed / 0.8);
  const swing = Math.sin(phase) * 0.55 * k;
  return { legL: swing, legR: -swing, armL: -swing * 0.8, armR: swing * 0.8, bob: Math.abs(Math.cos(phase)) * 0.018 * k, lean: 0.06 * k };
};
export const facing = ({ dx, dz }, was, fallbackDeg) => {
  if (Math.hypot(dx, dz) > 0.004) return Math.atan2(-dz, dx);
  return was ?? (fallbackDeg * Math.PI) / 180;
};
export const turnToward = (now, goal, k = 0.25) => {
  let d = goal - now; while (d > Math.PI) d -= 2 * Math.PI; while (d < -Math.PI) d += 2 * Math.PI;
  return now + d * k;
};

const FLOOR = -0.75; const CEILING = 2.35; const SIDE = 3.0; const BACK = -3.75; const FRONT = 3.0; // the back wall 3 m behind the desk (the person asked for a larger room)

// Where the camera sits: lamp-school's framing (the lamp the subject, a 32 degree lens, a little above the desk), in front of the lamp and to its left (the twin
// scene's lamp faces +x). A person who walks in is out of that picture, to the lamp's right: orbit to see them.
export const CAMERA = { from: [1.0, 0.5, 0.58], at: [0.05, 0.12, 0.0], fov: 36 };
// When a person walks in the camera steps back to take them in with the lamp (and goes back when they leave).
export const CAMERA_WIDE = { from: [-1.1, 1.05, -1.15], at: [0.9, 0.25, 0.15], fov: 56 };

// The wall plane faces the lamp and is seen from inside the room: a picture put on it unturned reads the right way round (checked with a text card), which is
// what the browser's camera gives. The body's own screen file (the Linux `--screen-camera` path, /camera.jpg) arrives upside down (sim-2's test card: a vertical
// flip, and a flip across x made it a half turn), so that source is flipped across y here, and not across x.
export const mirrorFeed = (texture, on) => { texture.repeat.y = on ? -1 : 1; texture.offset.y = on ? 1 : 0; return texture; };

// The picture fills the whole wall (cover-fit): its aspect is kept, it is scaled until it covers the wall and the overflow is cropped evenly at the edges, so no
// dark band is left. `mirrored` is the upside-down source (see mirrorFeed). A picture with no size yet leaves the texture as it is.
export const coverFit = (texture, imageAspect, wallAspect, mirrored = false) => {
  if (!(imageAspect > 0) || !(wallAspect > 0)) return texture;
  const rx = imageAspect > wallAspect ? wallAspect / imageAspect : 1;
  const ry = imageAspect > wallAspect ? 1 : imageAspect / wallAspect;
  texture.repeat.x = rx; texture.offset.x = (1 - rx) / 2;
  texture.repeat.y = mirrored ? -ry : ry; texture.offset.y = mirrored ? 1 - (1 - ry) / 2 : (1 - ry) / 2;
  return texture;
};

// The room's look is lamp-school's stage (lampOS/lamp-school/src/lamp/stage.ts, PR #9256, the teammate's example the person asked us to follow): a night room,
// a blue wall that is never a black hole, a wood desk with grain, cool moonlight and the lamp's own ring as the warm light. The colours, materials and the
// grain are theirs; the room's size and what stands in it come from the MuJoCo body's frames.
const grain = (THREE) => {
  const canvas = document.createElement('canvas'); canvas.width = 1024; canvas.height = 512;
  const pen = canvas.getContext('2d');
  if (pen) {
    pen.fillStyle = '#c9a88a'; pen.fillRect(0, 0, canvas.width, canvas.height);
    let seed = 91; const next = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    for (let i = 0; i < 520; i += 1) {
      const y = next() * canvas.height; const high = 0.6 + next() * 2.6; const shade = next();
      pen.fillStyle = shade > 0.5 ? `rgba(255, 236, 214, ${0.03 + next() * 0.07})` : `rgba(74, 44, 24, ${0.03 + next() * 0.09})`;
      pen.fillRect(0, y, canvas.width, high);
    }
    for (let i = 0; i < 26; i += 1) {
      pen.strokeStyle = `rgba(66, 38, 20, ${0.06 + next() * 0.08})`; pen.lineWidth = 0.8 + next() * 1.4;
      const y = next() * canvas.height; const bend = (next() - 0.5) * 18;
      pen.beginPath(); pen.moveTo(0, y); pen.bezierCurveTo(canvas.width * 0.3, y + bend, canvas.width * 0.7, y - bend, canvas.width, y + bend * 0.4); pen.stroke();
    }
  }
  const texture = new THREE.CanvasTexture(canvas); texture.colorSpace = THREE.SRGBColorSpace; texture.anisotropy = 8;
  return texture;
};

// The screen is the whole front wall, side wall to side wall and floor to ceiling.
const WALL_W = 2 * 3.0 - 0.04; const WALL_H = 2.35 - -0.75 - 0.04;
export const createWorld = ({ THREE, scene, renderer = null, screen = false, standIn = false }) => {
  const group = new THREE.Group(); group.name = 'room'; scene.add(group);
  const std = (color, roughness = 0.9, metalness = 0) => new THREE.MeshStandardMaterial({ color, roughness, metalness });
  const slab = (w, h, d, x, y, z, material, shadow = true) => { const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material); m.position.set(x, y, z); m.castShadow = shadow; m.receiveShadow = true; group.add(m); return m; };
  const wall = new THREE.MeshStandardMaterial({ color: '#2b3668', roughness: 0.96, emissive: '#0d1326', emissiveIntensity: 1 });
  // The page's own desk round is put away: the table is the room's. Its dim sun gives way to the night's moon.
  scene.traverse((o) => { if (o.name === 'desk-disc') o.visible = false; if (o.isDirectionalLight && o.castShadow) { o.color.set('#c3ccff'); o.intensity = 0.45; } });
  scene.background = new THREE.Color('#080b16'); scene.fog = new THREE.FogExp2('#080b16', 0.08);
  if (renderer) renderer.toneMappingExposure = 1.12;
  const night = [new THREE.HemisphereLight('#b4bde0', '#14121c', 0.5), new THREE.DirectionalLight('#d9dcee', 0.24)];
  night[1].position.set(2, 0.8, -0.9);
  group.add(...night);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(2 * SIDE + 1, FRONT - BACK + 1), std('#0d1122', 0.9));
  floor.rotation.x = -Math.PI / 2; floor.position.set((FRONT + BACK) / 2, FLOOR, 0); floor.receiveShadow = true; group.add(floor);
  slab(0.04, CEILING - FLOOR, 2 * SIDE, BACK, (CEILING + FLOOR) / 2, 0, wall);
  slab(FRONT - BACK, CEILING - FLOOR, 0.04, (FRONT + BACK) / 2, (CEILING + FLOOR) / 2, SIDE, wall);
  slab(FRONT - BACK, CEILING - FLOOR, 0.04, (FRONT + BACK) / 2, (CEILING + FLOOR) / 2, -SIDE, wall);
  slab(FRONT - BACK, 0.04, 2 * SIDE, (FRONT + BACK) / 2, CEILING, 0, std('#0d1122', 0.9), false);
  // The front wall is the screen only when it was asked to be (`screen`): then dark, showing a picture from frames this page gets and keeps in no file.
  const feed = new THREE.Texture(); feed.colorSpace = THREE.SRGBColorSpace; feed.minFilter = THREE.LinearFilter; feed.generateMipmaps = false;
  // Off, the front wall is plain wall like the others; on, it is dark with the picture on it.
  const display = new THREE.Mesh(new THREE.PlaneGeometry(WALL_W, WALL_H), new THREE.MeshBasicMaterial({ color: 0xffffff, map: feed, toneMapped: false }));
  display.position.set(FRONT - 0.03, (CEILING + FLOOR) / 2, 0); display.rotation.y = -Math.PI / 2; group.add(display);
  const dark = std(0x0a0a0b, 1);
  const front = slab(0.04, CEILING - FLOOR, 2 * SIDE, FRONT, (CEILING + FLOOR) / 2, 0, wall);
  const setScreen = (on) => { display.visible = on; front.material = on ? dark : wall; };
  setScreen(screen);
  let mirroredFeed = false;
  const made = new Map(); let person = null; let last = null;
  const drop = (mesh) => { mesh.parent?.remove(mesh); mesh.traverse?.((o) => { o.geometry?.dispose(); o.material?.dispose?.(); }); };
  const shape = (o) => {
    const [w, h, d] = o.size;
    if (o.id === 'desk') { // a desk: a wood top with grain, and two dark side panels to the floor
      const top = new THREE.Group(); const wood = new THREE.MeshStandardMaterial({ map: grain(THREE), color: '#8a6a52', roughness: 0.62, metalness: 0 });
      const board = new THREE.Mesh(new THREE.BoxGeometry(d, h, w), wood); board.castShadow = board.receiveShadow = true; top.add(board);
      const side = std('#1b2036', 0.8); const long = o.y - h / 2 - FLOOR;
      for (const sz of [-1, 1]) { const leg = new THREE.Mesh(new THREE.BoxGeometry(d - 0.1, long, 0.04), side); leg.position.set(0, -h / 2 - long / 2, sz * (w / 2 - 0.06)); leg.receiveShadow = true; top.add(leg); }
      return top;
    }
    // lamp-school's book (a thin dark-blue notebook with its pages) and cup (open ceramic with a handle), standing on the desk top: the stream gives where.
    if (o.id === 'book') {
      const book = new THREE.Group();
      const cover = new THREE.Mesh(new THREE.BoxGeometry(0.145, 0.014, 0.2), new THREE.MeshStandardMaterial({ color: '#27408f', roughness: 0.55 }));
      const pages = new THREE.Mesh(new THREE.BoxGeometry(0.141, 0.01, 0.194), new THREE.MeshStandardMaterial({ color: '#e9e4d8', roughness: 0.9 }));
      cover.position.y = 0.007; pages.position.set(0.003, 0.0072, 0.002); book.add(cover, pages);
      book.traverse((m) => { m.castShadow = true; m.receiveShadow = true; });
      return book;
    }
    if (o.id === 'mug') {
      const cup = new THREE.Group(); const clay = new THREE.MeshStandardMaterial({ color: '#ded8cc', roughness: 0.42, side: THREE.DoubleSide });
      const wall = new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.035, 0.088, 40, 1, true), clay); wall.position.y = 0.044;
      const foot = new THREE.Mesh(new THREE.CircleGeometry(0.035, 40), clay); foot.rotation.x = Math.PI / 2; foot.position.y = 0.0005;
      const drink = new THREE.Mesh(new THREE.CircleGeometry(0.038, 40), new THREE.MeshStandardMaterial({ color: '#2a1a12', roughness: 0.25 })); drink.rotation.x = -Math.PI / 2; drink.position.y = 0.07;
      const ear = new THREE.Mesh(new THREE.TorusGeometry(0.024, 0.006, 12, 28, Math.PI), clay); ear.rotation.z = -Math.PI / 2; ear.position.set(0, 0.046, -0.04); ear.rotation.y = Math.PI / 2;
      cup.add(wall, foot, drink, ear); cup.traverse((m) => { m.castShadow = true; m.receiveShadow = true; });
      return cup;
    }
    const geometry = o.kind === 'box' ? new THREE.BoxGeometry(d, h, w) : o.kind === 'sphere' ? new THREE.SphereGeometry(w / 2, 24, 16) : new THREE.CylinderGeometry(w / 2, w / 2, h, 32);
    const mesh = new THREE.Mesh(geometry, std(o.color, o.kind === 'cylinder' ? 0.35 : 0.7)); mesh.castShadow = mesh.receiveShadow = true;
    return mesh;
  };
  const BASED = new Set(['book', 'mug']); // drawn from their base up: the stream's y is their middle
  const place = (mesh, o) => { const s = toScene(o); mesh.position.set(s.x, BASED.has(o.id) ? o.y - o.size[1] / 2 : s.y, s.z); mesh.rotation.y = (s.yaw * Math.PI) / 180; };
  // A simple figure, no face and no likeness: head, neck, torso, two arms, two legs, in neutral clothes. It faces +x of its own; legs and arms hang from pivots at the hip and the shoulder.
  const person3d = (height) => {
    const u = height / 1.7; const stand = new THREE.Group(); const body = new THREE.Group(); stand.add(body);
    const shirt = std(0x6b7a8f, 0.9); const trousers = std(0x3b4252, 0.9); const skin = std(0xc4a38a, 0.8); const shoe = std(0x22252b, 0.8);
    const part = (geometry, material, x, y, z, parent = body) => { const m = new THREE.Mesh(geometry, material); m.position.set(x, y, z); m.castShadow = true; parent.add(m); return m; };
    const hip = 0.88 * u; const shoulder = 1.42 * u;
    part(new THREE.BoxGeometry(0.2 * u, 0.58 * u, 0.36 * u), shirt, 0, 1.13 * u, 0);                              // torso
    part(new THREE.CylinderGeometry(0.05 * u, 0.055 * u, 0.09 * u, 12), skin, 0, 1.46 * u + 0.02, 0);          // neck
    part(new THREE.SphereGeometry(0.105 * u, 20, 14), skin, 0.005, 1.6 * u, 0);                                // head
    const limb = (len, w, mat, x, y, z, foot) => {
      const pivot = new THREE.Group(); pivot.position.set(x, y, z); body.add(pivot);
      part(new THREE.CapsuleGeometry(w, len - 2 * w, 4, 10), mat, 0, -len / 2, 0, pivot);
      if (foot) part(new THREE.BoxGeometry(0.2 * u, 0.06 * u, 0.1 * u), shoe, 0.04 * u, -len, 0, pivot);
      return pivot;
    };
    const legs = [limb(0.84 * u, 0.065 * u, trousers, 0, hip, 0.09 * u, true), limb(0.84 * u, 0.065 * u, trousers, 0, hip, -0.09 * u, true)];
    const arms = [limb(0.6 * u, 0.045 * u, shirt, 0, shoulder, 0.215 * u), limb(0.6 * u, 0.045 * u, shirt, 0, shoulder, -0.215 * u)];
    stand.userData = { body, legs, arms, phase: 0, turn: null, at: null };
    return stand;
  };
  const animate = (figure, s, dtSeconds) => {
    const d = figure.userData; const dx = d.at ? s.x - d.at.x : 0; const dz = d.at ? s.z - d.at.z : 0;
    const speed = dtSeconds > 0 ? Math.hypot(dx, dz) / dtSeconds : 0;
    d.at = { x: s.x, z: s.z };
    d.phase += Math.min(speed, 1.4) * dtSeconds * 5.2;
    const goal = facing({ dx, dz }, d.turn, -s.yaw);
    d.turn = d.turn === null ? goal : turnToward(d.turn, goal);
    const pose = walkPose(d.phase, speed);
    d.legs[0].rotation.z = pose.legL; d.legs[1].rotation.z = pose.legR; d.arms[0].rotation.z = pose.armL; d.arms[1].rotation.z = pose.armR;
    d.body.position.y = pose.bob; d.body.rotation.z = -pose.lean;
    figure.rotation.y = d.turn;
  };
  return {
    // The stand-in person is off unless asked for (`standIn`): the frame's person is left out, whatever the body sends.
    standIn,
    apply(given) {
      const frame = standIn ? given : { ...given, person: null };
      const change = diffRoom(last, frame);
      for (const id of change.remove) { drop(made.get(id)); made.delete(id); }
      for (const o of change.add) { if (made.has(o.id)) drop(made.get(o.id)); const mesh = shape(o); made.set(o.id, mesh); group.add(mesh); place(mesh, o); }
      for (const o of change.move) place(made.get(o.id), o);
      if (!frame.person && person) { drop(person); person = null; }
      if (frame.person) {
        if (!person || last?.person?.height !== frame.person.height) { if (person) drop(person); person = person3d(frame.person.height); group.add(person); }
        const s = toScene(frame.person); person.position.set(s.x, FLOOR, s.z);
        const now = performance.now(); animate(person, s, last?.person ? Math.min(0.2, (now - (person.userData.at_ms ?? now)) / 1000) : 0); person.userData.at_ms = now;
      }
      last = frame;
    },
    // The camera, once: where the film has it. Not after the viewer moved it.
    frame(camera, controls, shot = CAMERA) {
      controls.target.set(...shot.at); camera.position.set(...shot.from); camera.fov = shot.fov; camera.updateProjectionMatrix(); controls.update();
    },
    // The same, eased over `seconds`: one step per call to the returned function (given the time since the last), true when it has arrived.
    glide(camera, controls, shot, seconds = 1.6) {
      const from = { pos: camera.position.clone(), at: controls.target.clone(), fov: camera.fov }; let t = 0;
      const to = { pos: new THREE.Vector3(...shot.from), at: new THREE.Vector3(...shot.at) };
      return (dt) => {
        t = Math.min(1, t + dt / seconds); const k = t * t * (3 - 2 * t);
        camera.position.lerpVectors(from.pos, to.pos, k); controls.target.lerpVectors(from.at, to.at, k);
        camera.fov = from.fov + (shot.fov - from.fov) * k; camera.updateProjectionMatrix(); controls.update();
        return t >= 1;
      };
    },
    // One picture of the laptop's camera on the screen wall. Drawn, never kept.
    show(bitmap) { feed.image = bitmap; coverFit(feed, bitmap.width / bitmap.height, WALL_W / WALL_H, mirroredFeed); feed.needsUpdate = true; setScreen(true); },
    // `on`: the next pictures come from a source that arrives upside down (the body's screen file).
    mirrored(on) { mirroredFeed = on; if (feed.image) coverFit(feed, feed.image.width / feed.image.height, WALL_W / WALL_H, on); else mirrorFeed(feed, on); },
    // Plain wall again.
    hideScreen() { setScreen(false); feed.image = null; },
    clear() { this.apply({ person: null, objects: [] }); },
    group,
  };
};

// The wall camera on a computer that cannot hand the body a camera device (a Mac's Docker): the browser's own camera, asked for here, drawn on the wall
// and sent to the body as small JPEGs while it is on. Nothing is kept: a picture is drawn, sent, and let go. `stop()` gives the camera back.
export const startWallCamera = async ({ mediaDevices, room, send, document: doc = globalThis.document, every = 200, later = setTimeout, width = 640, height = 360 }) => {
  const stream = await mediaDevices.getUserMedia({ video: { width, height }, audio: false });
  const video = doc.createElement('video'); video.muted = true; video.playsInline = true; video.srcObject = stream;
  // (a video that will not play must not leave the camera on)
  try { await video.play(); } catch (error) { for (const t of stream.getTracks()) t.stop(); throw error; }
  const canvas = doc.createElement('canvas'); canvas.width = width; canvas.height = height; const g = canvas.getContext('2d');
  let on = true; let timer; let encoding = false;
  const tick = () => {
    if (!on) return;
    g.drawImage(video, 0, 0, width, height); room.show(canvas);
    // One picture is encoded at a time: on a page whose 3D drawing is slow (software GL) the next one waits and none piles up behind it.
    if (!encoding) { encoding = true; canvas.toBlob((blob) => { encoding = false; if (blob && on) send(blob); }, 'image/jpeg', 0.6); }
    timer = later(tick, every);
  };
  tick();
  return { stop() { on = false; clearTimeout(timer); for (const t of stream.getTracks()) t.stop(); video.srcObject = null; room.hideScreen(); } };
};

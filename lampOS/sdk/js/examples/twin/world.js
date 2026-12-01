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
const FLOOR = -0.75; const CEILING = 2.05; const SIDE = 2.1; const BACK = -0.75; const FRONT = 3.0;

// What stands in the room, and where the camera sits to see it like the pilot's film (the lamp the subject, the person behind it): over the
// shoulder, a little above, from behind the lamp's left.
export const CAMERA = { from: [-0.7, 0.85, 0.9], at: [0.9, 0.2, 0.2], fov: 55 };

// The wall plane faces the lamp and is seen from inside the room: a picture put on it unturned reads the right way round (checked with a text card), which is
// what the browser's camera gives. The body's own screen file (the Linux `--screen-camera` path, /camera.jpg) arrives upside down (sim-2's test card: a vertical
// flip, and a flip across x made it a half turn), so that source is flipped across y here, and not across x.
export const mirrorFeed = (texture, on) => { texture.repeat.y = on ? -1 : 1; texture.offset.y = on ? 1 : 0; return texture; };

export const createWorld = ({ THREE, scene, screen = false }) => {
  const group = new THREE.Group(); group.name = 'room'; scene.add(group);
  const std = (color, roughness = 0.9, metalness = 0) => new THREE.MeshStandardMaterial({ color, roughness, metalness });
  const slab = (w, h, d, x, y, z, material, shadow = true) => { const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material); m.position.set(x, y, z); m.castShadow = shadow; m.receiveShadow = true; group.add(m); return m; };
  const wall = std(0xdcd9d2, 1);
  // The page's own desk round is put away: the table is the room's.
  scene.traverse((o) => { if (o.name === 'desk-disc') o.visible = false; });
  const lights = [new THREE.HemisphereLight(0xe8eef8, 0x6b5a48, 0.9), new THREE.DirectionalLight(0xbfd2ff, 0.4)];
  lights[1].position.set(0.6, 0.6, -0.8);
  const key = new THREE.DirectionalLight(0xfff0dc, 1.8); key.position.set(1.6, 2.6, -0.5); key.target.position.set(0.3, 0, 0); key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048); Object.assign(key.shadow.camera, { left: -3, right: 3, top: 3, bottom: -3, near: 0.5, far: 9 }); key.shadow.bias = -0.0004; key.shadow.normalBias = 0.002;
  group.add(...lights, key, key.target);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(2 * SIDE + 1, FRONT - BACK + 1), std(0x9b9488, 0.95));
  floor.rotation.x = -Math.PI / 2; floor.position.set((FRONT + BACK) / 2, FLOOR, 0); floor.receiveShadow = true; group.add(floor);
  slab(0.04, CEILING - FLOOR, 2 * SIDE, BACK, (CEILING + FLOOR) / 2, 0, wall);
  slab(FRONT - BACK, CEILING - FLOOR, 0.04, (FRONT + BACK) / 2, (CEILING + FLOOR) / 2, SIDE, wall);
  slab(FRONT - BACK, CEILING - FLOOR, 0.04, (FRONT + BACK) / 2, (CEILING + FLOOR) / 2, -SIDE, wall);
  slab(FRONT - BACK, 0.04, 2 * SIDE, (FRONT + BACK) / 2, CEILING, 0, wall, false);
  // The front wall is the screen only when it was asked to be (`screen`): then dark, showing the laptop's camera, from frames this page gets and keeps in no file.
  const feed = new THREE.Texture(); feed.colorSpace = THREE.SRGBColorSpace; feed.minFilter = THREE.LinearFilter; feed.generateMipmaps = false;
  // Off, the front wall is plain wall like the others; on, it is dark with the picture on it.
  const display = new THREE.Mesh(new THREE.PlaneGeometry(3.2, 1.8), new THREE.MeshBasicMaterial({ color: 0xffffff, map: feed, toneMapped: false }));
  display.position.set(FRONT - 0.03, 0.9, 0); display.rotation.y = -Math.PI / 2; group.add(display);
  const dark = std(0x0a0a0b, 1);
  const front = slab(0.04, CEILING - FLOOR, 2 * SIDE, FRONT, (CEILING + FLOOR) / 2, 0, wall);
  const setScreen = (on) => { display.visible = on; front.material = on ? dark : wall; };
  setScreen(screen);
  const made = new Map(); let person = null; let last = null;
  const drop = (mesh) => { mesh.parent?.remove(mesh); mesh.traverse?.((o) => { o.geometry?.dispose(); o.material?.dispose?.(); }); };
  const shape = (o) => {
    const [w, h, d] = o.size;
    if (o.id === 'desk') { // a table: the top and four legs to the floor
      const top = new THREE.Group(); const wood = std(o.color, 0.6);
      const board = new THREE.Mesh(new THREE.BoxGeometry(d, h, w), wood); board.castShadow = board.receiveShadow = true; top.add(board);
      for (const sx of [-1, 1]) for (const sz of [-1, 1]) { const long = o.y - h / 2 - FLOOR; const leg = new THREE.Mesh(new THREE.BoxGeometry(0.06, long, 0.06), wood); leg.position.set(sx * (d / 2 - 0.05), -h / 2 - long / 2, sz * (w / 2 - 0.05)); leg.castShadow = true; top.add(leg); }
      return top;
    }
    const geometry = o.kind === 'box' ? new THREE.BoxGeometry(d, h, w) : o.kind === 'sphere' ? new THREE.SphereGeometry(w / 2, 24, 16) : new THREE.CylinderGeometry(w / 2, w / 2, h, 32);
    const mesh = new THREE.Mesh(geometry, std(o.color, o.kind === 'cylinder' ? 0.35 : 0.7)); mesh.castShadow = mesh.receiveShadow = true;
    return mesh;
  };
  const place = (mesh, o) => { const s = toScene(o); mesh.position.set(s.x, s.y, s.z); mesh.rotation.y = (s.yaw * Math.PI) / 180; };
  const person3d = (height) => {
    const stand = new THREE.Group(); const cloth = std(0x5a8066, 0.9);
    const body = new THREE.Mesh(new THREE.CapsuleGeometry(0.16, Math.max(0.1, height - 0.2 - 0.32), 8, 24), cloth); body.position.y = (height - 0.2) / 2;
    const head = new THREE.Mesh(new THREE.SphereGeometry(0.11, 24, 16), std(0xb98e72, 0.8)); head.position.y = height - 0.11;
    for (const m of [body, head]) { m.castShadow = true; stand.add(m); }
    return stand;
  };
  return {
    apply(frame) {
      const change = diffRoom(last, frame);
      for (const id of change.remove) { drop(made.get(id)); made.delete(id); }
      for (const o of change.add) { if (made.has(o.id)) drop(made.get(o.id)); const mesh = shape(o); made.set(o.id, mesh); group.add(mesh); place(mesh, o); }
      for (const o of change.move) place(made.get(o.id), o);
      if (!frame.person && person) { drop(person); person = null; }
      if (frame.person) {
        if (!person || last?.person?.height !== frame.person.height) { if (person) drop(person); person = person3d(frame.person.height); group.add(person); }
        const s = toScene(frame.person); person.position.set(s.x, FLOOR, s.z); person.rotation.y = (s.yaw * Math.PI) / 180;
      }
      last = frame;
    },
    // The camera, once: where the film has it. Not after the viewer moved it.
    frame(camera, controls) {
      controls.target.set(...CAMERA.at); camera.position.set(...CAMERA.from); camera.fov = CAMERA.fov; camera.updateProjectionMatrix(); controls.update();
    },
    // One picture of the laptop's camera on the screen wall. Drawn, never kept.
    show(bitmap) { feed.image = bitmap; feed.needsUpdate = true; setScreen(true); },
    // `on`: the next pictures come from a source that arrives upside down (the body's screen file).
    mirrored(on) { mirrorFeed(feed, on); },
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
  const video = doc.createElement('video'); video.muted = true; video.playsInline = true; video.srcObject = stream; await video.play();
  const canvas = doc.createElement('canvas'); canvas.width = width; canvas.height = height; const g = canvas.getContext('2d');
  let on = true; let timer;
  const tick = () => {
    if (!on) return;
    g.drawImage(video, 0, 0, width, height); room.show(canvas);
    canvas.toBlob((blob) => { if (blob && on) send(blob); }, 'image/jpeg', 0.6);
    timer = later(tick, every);
  };
  tick();
  return { stop() { on = false; clearTimeout(timer); for (const t of stream.getTracks()) t.stop(); video.srcObject = null; room.hideScreen(); } };
};

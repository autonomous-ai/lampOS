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

// Where the camera must look so the lamp and a person standing in the room are both in the frame: the point between them, and a distance
// that fits the farther one, and which way the camera sits from there. `lampAt` is where the camera looks now (the lamp), `now` the distance it has; it never moves closer than `now`.
export const roomFraming = ({ lampAt, now, person, reach = 0.35 }) => {
  if (!person) return null;
  const between = [(lampAt[0] + person.x) / 2, Math.max(lampAt[1], person.height * 0.4), (lampAt[2] + person.z) / 2];
  const far = Math.hypot(person.x - lampAt[0], person.z - lampAt[2]) / 2 + Math.max(reach, person.height * 0.45);
  // From the side of the line between them (so the person is not in front of the lamp), a little above.
  const along = [person.x - lampAt[0], person.z - lampAt[2]]; const length = Math.hypot(...along) || 1;
  const side = [-along[1] / length, along[0] / length]; const sign = side[0] >= 0 ? 1 : -1;
  const away = [sign * side[0], 0.3, sign * side[1]]; const unit = Math.hypot(...away);
  return { target: between, distance: Math.max(now, far * 2.4), away: away.map((a) => a / unit) };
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

// The desk is the page's own look (a round of wood under the lamp): the body's `desk` box is not drawn on top of it, but what stands on it is, y = 0 being its top.
const PAGES_OWN = new Set(['desk']);

// The drawing: a plain capsule for the person, primitives for objects. A frame with no person takes it away.
export const createWorld = ({ THREE, scene }) => {
  const group = new THREE.Group(); group.name = 'room'; scene.add(group);
  const made = new Map(); let person = null; let last = null;
  const material = (hex) => new THREE.MeshStandardMaterial({ color: hex, roughness: 0.8, metalness: 0 });
  const shape = (o) => {
    const [w, h, d] = o.size;
    const geometry = o.kind === 'box' ? new THREE.BoxGeometry(w, h, d) : o.kind === 'sphere' ? new THREE.SphereGeometry(w / 2, 20, 14) : new THREE.CylinderGeometry(w / 2, w / 2, h, 24);
    const mesh = new THREE.Mesh(geometry, material(o.color)); mesh.castShadow = true; mesh.receiveShadow = true;
    return mesh;
  };
  const place = (mesh, o) => { mesh.position.set(o.x, o.y, o.z); mesh.rotation.y = (o.yaw * Math.PI) / 180; };
  const drop = (mesh) => { group.remove(mesh); mesh.geometry.dispose(); mesh.material.dispose(); };
  return {
    apply(whole) {
      const frame = { ...whole, objects: whole.objects.filter((o) => !PAGES_OWN.has(o.id)) };
      const change = diffRoom(last, frame);
      for (const id of change.remove) { drop(made.get(id)); made.delete(id); }
      for (const o of change.add) { if (made.has(o.id)) drop(made.get(o.id)); const mesh = shape(o); made.set(o.id, mesh); group.add(mesh); place(mesh, o); }
      for (const o of change.move) place(made.get(o.id), o);
      if (!frame.person && person) { drop(person); person = null; }
      if (frame.person) {
        if (!person || last?.person?.height !== frame.person.height) {
          if (person) drop(person);
          const h = frame.person.height;
          person = new THREE.Mesh(new THREE.CapsuleGeometry(0.22, Math.max(0.1, h - 0.44), 6, 16), material('#7d8a99'));
          person.castShadow = true; group.add(person);
        }
        person.position.set(frame.person.x, frame.person.height / 2, frame.person.z); person.rotation.y = (frame.person.yaw * Math.PI) / 180;
      }
      last = frame;
    },
    clear() { this.apply({ person: null, objects: [] }); },
    group,
  };
};

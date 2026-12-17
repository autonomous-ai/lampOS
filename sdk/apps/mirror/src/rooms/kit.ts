// Small helpers shared by room packs. Distances are metres, the work surface's top at y = 0.
import * as T from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { Quality } from '../quality.ts';
import type { RoomContext } from './index.ts';

export const surface = (color: string, roughness = 0.65, metalness = 0) =>
  new T.MeshPhysicalMaterial({ color, roughness, metalness });

export function part(parent: T.Object3D, geo: T.BufferGeometry, mat: T.Material, x: number, y: number, z: number) {
  const mesh = new T.Mesh(geo, mat);
  mesh.position.set(x, y, z);
  mesh.castShadow = mesh.receiveShadow = true;
  parent.add(mesh);
  return mesh;
}

export function box(parent: T.Object3D, mat: T.Material, w: number, h: number, d: number,
                    x: number, y: number, z: number, bevel = 0) {
  return part(parent, bevel ? new RoundedBoxGeometry(w, h, d, 2, bevel) : new T.BoxGeometry(w, h, d), mat, x, y, z);
}

/** A soft contact shadow under a prop, for devices without the occlusion pass. */
export function footprint(parent: T.Object3D, width: number, depth: number, round = false, opacity = 0.46) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext('2d')!;
  ctx.filter = 'blur(7px)';
  ctx.fillStyle = 'black';
  ctx.beginPath();
  ctx.roundRect(21, 21, 86, 86, round ? 43 : 7);
  ctx.fill();
  const shade = new T.MeshBasicMaterial({
    map: new T.CanvasTexture(canvas), transparent: true, opacity, depthWrite: false,
    polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
  });
  const shadow = part(parent, new T.PlaneGeometry(width * 1.5, depth * 1.5), shade, 0, 0.0006, 0);
  shadow.rotation.x = -Math.PI / 2;
  shadow.castShadow = shadow.receiveShadow = false;
  return shadow;
}

/** Text drawn on a tiny local canvas: signs, price tags, a board of opening hours. */
export function sign(lines: { text: string; size: number; color?: string; weight?: number; font?: string }[],
                     opts: { width: number; height: number; background?: string; padding?: number; align?: CanvasTextAlign; radius?: number }) {
  const scale = 512 / Math.max(opts.width, opts.height);
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(opts.width * scale);
  canvas.height = Math.round(opts.height * scale);
  const ctx = canvas.getContext('2d')!;
  if (opts.background) {
    ctx.fillStyle = opts.background;
    ctx.beginPath();
    ctx.roundRect(0, 0, canvas.width, canvas.height, (opts.radius ?? 0) * scale);
    ctx.fill();
  }
  const pad = (opts.padding ?? 0.1 * opts.height) * scale;
  ctx.textAlign = opts.align ?? 'left';
  ctx.textBaseline = 'top';
  const x = ctx.textAlign === 'center' ? canvas.width / 2 : ctx.textAlign === 'right' ? canvas.width - pad : pad;
  let y = pad;
  for (const line of lines) {
    const px = line.size * scale;
    ctx.font = `${line.weight ?? 500} ${px}px ${line.font ?? 'Inter, "Helvetica Neue", Arial, sans-serif'}`;
    ctx.fillStyle = line.color ?? '#222';
    ctx.fillText(line.text, x, y);
    y += px * 1.3;
  }
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace;
  texture.anisotropy = 4;
  return texture;
}

/** A flat panel showing a texture, facing +z. */
export function panel(parent: T.Object3D, map: T.Texture, w: number, h: number, x: number, y: number, z: number,
                      opts: { glow?: number; roughness?: number; transparent?: boolean } = {}) {
  const mat = new T.MeshPhysicalMaterial({
    map, roughness: opts.roughness ?? 0.8, transparent: opts.transparent ?? false,
    emissive: opts.glow ? 0xffffff : 0x000000, emissiveMap: opts.glow ? map : null, emissiveIntensity: opts.glow ?? 0,
  });
  const mesh = part(parent, new T.PlaneGeometry(w, h), mat, x, y, z);
  mesh.castShadow = false;
  return mesh;
}

/** A ceiling pendant: a shade you can see and a warm light that really lights what is under it. */
export function pendant(parent: T.Object3D, x: number, y: number, z: number,
                        opts: { color?: string; shade?: string; power?: number; drop?: number; radius?: number } = {}) {
  const group = new T.Group();
  group.position.set(x, y, z);
  const drop = opts.drop ?? 0.6;
  const radius = opts.radius ?? 0.13;
  const cord = part(group, new T.CylinderGeometry(0.003, 0.003, drop, 6), surface('#1d1d1d', 0.5), 0, drop / 2, 0);
  cord.castShadow = false;
  const shade = part(group, new T.CylinderGeometry(0.03, radius, radius * 0.9, 32, 1, true),
    new T.MeshPhysicalMaterial({ color: opts.shade ?? '#2b2f33', roughness: 0.4, metalness: 0.6, side: T.DoubleSide }), 0, 0, 0);
  shade.castShadow = false;
  const bulb = part(group, new T.SphereGeometry(0.028, 16, 12),
    new T.MeshBasicMaterial({ color: new T.Color(opts.color ?? '#ffd9a3').multiplyScalar(4) }), 0, -radius * 0.25, 0);
  bulb.castShadow = false;
  const light = new T.PointLight(opts.color ?? '#ffd9a3', opts.power ?? 2.2, 4, 2);
  light.position.y = -radius * 0.3;
  group.add(light);
  parent.add(group);
  return { group, light };
}

/** Load a room's glTF pack. Every mesh casts and receives shadows. */
export async function pack(ctx: RoomContext, url: string) {
  const { scene } = await ctx.loader.loadAsync(url);
  scene.traverse(child => {
    if (child instanceof T.Mesh) child.castShadow = child.receiveShadow = true;
  });
  return scene;
}

/** The prop named `<name>_prop` in a pack made by scripts/rooms.mjs, placed in metres and turned about y. */
export function place(pack: T.Object3D, parent: T.Object3D, name: string, x: number, y: number, z: number, scale = 1, turn = 0) {
  const prop = pack.getObjectByName(name + '_prop');
  if (!prop) return undefined;
  prop.position.set(x, y, z);
  prop.scale.setScalar(scale);
  prop.rotation.y = turn;
  parent.add(prop);
  return prop;
}

/** A copy of a pack's prop, placed like place() while the original stays in the pack for more copies. */
export function copy(pack: T.Object3D, parent: T.Object3D, name: string, x: number, y: number, z: number, scale = 1, turn = 0) {
  const prop = pack.getObjectByName(name + '_prop')?.clone();
  if (!prop) return undefined;
  prop.position.set(x, y, z);
  prop.scale.setScalar(scale);
  prop.rotation.y = turn;
  parent.add(prop);
  return prop;
}

/** Scale a prop so its largest horizontal side is `size` metres. */
export function fit(prop: T.Object3D | undefined, size: number) {
  if (!prop) return;
  prop.scale.setScalar(1);
  const box = new T.Box3().setFromObject(prop).getSize(new T.Vector3());
  prop.scale.setScalar(size / Math.max(box.x, box.z, 1e-6));
}

/** A geometry with every attribute as plain 32-bit floats. The packs store positions as 16-bit numbers scaled into
    ±1 (glTF quantization); moved into the room's metres they would be clipped at 1 m from its middle. */
function plain(geo: T.BufferGeometry) {
  for (const name of Object.keys(geo.attributes)) {
    const at = geo.getAttribute(name);
    if (at.array instanceof Float32Array && !at.normalized && !('isInterleavedBufferAttribute' in at)) continue;
    const values = new Float32Array(at.count * at.itemSize);
    for (let i = 0; i < at.count; i++) for (let k = 0; k < at.itemSize; k++) values[i * at.itemSize + k] = at.getComponent(i, k);
    geo.setAttribute(name, new T.BufferAttribute(values, at.itemSize));
  }
  return geo;
}

/** Join the room's still meshes that share a material into one mesh each, so the frame and its shadow and occlusion
    passes draw a few dozen meshes rather than hundreds. Anything under `moving` (animated parts) is left alone. */
export function merge(root: T.Object3D, moving: T.Object3D[] = []) {
  root.updateMatrixWorld(true);
  const toRoot = new T.Matrix4().copy(root.matrixWorld).invert();
  const still = (mesh: T.Object3D) => {
    for (let o: T.Object3D | null = mesh; o && o !== root; o = o.parent) if (moving.includes(o)) return false;
    return true;
  };
  const groups = new Map<string, T.Mesh[]>();
  root.traverse(child => {
    if (!(child instanceof T.Mesh) || Array.isArray(child.material) || child instanceof T.InstancedMesh || !still(child)) return;
    const geo = child.geometry;
    // Only geometries whose attributes match in name, array type, size and normalization (and morphs) can be joined.
    const layout = Object.keys(geo.attributes).sort().map(name => {
      const at = geo.attributes[name];
      return [name, at.array.constructor.name, at.itemSize, at.normalized, 'isInterleavedBufferAttribute' in at].join(':');
    });
    const key = [child.material.uuid, child.castShadow, child.receiveShadow, geo.index ? 'i' : 'n', ...layout,
      Object.keys(geo.morphAttributes).sort().join(',')].join('|');
    (groups.get(key) ?? groups.set(key, []).get(key)!).push(child);
  });
  for (const meshes of groups.values()) {
    if (meshes.length < 2) continue;
    const parts = meshes.map(mesh => plain(mesh.geometry.clone()).applyMatrix4(new T.Matrix4().multiplyMatrices(toRoot, mesh.matrixWorld)));
    const joined = mergeGeometries(parts, false);
    for (const part of parts) part.dispose();
    if (!joined) continue;
    const one = new T.Mesh(joined, meshes[0].material);
    one.castShadow = meshes[0].castShadow;
    one.receiveShadow = meshes[0].receiveShadow;
    for (const mesh of meshes) {
      mesh.removeFromParent();
      mesh.geometry.dispose();
    }
    root.add(one);
  }
}

/** Refracting glass (transmission) makes three.js draw the whole room once more, every frame, to see through it.
    Below high quality the room's glass turns plain see-through instead; at high it refracts again. */
export function glass(root: T.Object3D) {
  const found = new Map<T.MeshPhysicalMaterial, { transmission: number; transparent: boolean; opacity: number; depthWrite: boolean }>();
  root.traverse(child => {
    if (!(child instanceof T.Mesh)) return;
    for (const m of [child.material].flat()) {
      if (m instanceof T.MeshPhysicalMaterial && m.transmission > 0 && !found.has(m)) {
        found.set(m, { transmission: m.transmission, transparent: m.transparent, opacity: m.opacity, depthWrite: m.depthWrite });
      }
    }
  });
  return (level: Quality) => {
    const real = level === 'high';
    for (const [m, was] of found) {
      if ((m.transmission > 0) === real) continue;
      m.transmission = real ? was.transmission : 0;
      m.transparent = real ? was.transparent : true;
      m.opacity = real ? was.opacity : was.opacity * (1 - 0.65 * was.transmission);
      m.depthWrite = real ? was.depthWrite : false;
      m.needsUpdate = true;
    }
  };
}

/** Free every geometry, material and texture under a room. */
export function release(root: T.Object3D) {
  root.traverse(child => {
    if ((child as T.SpotLight).shadow) (child as T.SpotLight).shadow.dispose();
    if (!(child instanceof T.Mesh || child instanceof T.Points)) return;
    child.geometry.dispose();
    for (const material of [child.material].flat() as T.Material[]) {
      for (const value of Object.values(material)) if (value instanceof T.Texture) value.dispose();
      material.dispose();
    }
  });
}

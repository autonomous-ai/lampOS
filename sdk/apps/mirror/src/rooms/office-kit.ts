// Pieces shared by the open office and the meeting room: tiling surfaces, a modern monitor,
// a keyboard, a mug, LED ceiling panels and the city through the window. Metres, desk top at y = 0.
import * as T from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { box, part, surface } from './kit.ts';

const textures = new T.TextureLoader();

/** A tiling surface from the surface maps in public/rooms (surface-*.webp): colour, normal, one roughness. */
export function tiled(name: 'oak' | 'carpet' | 'plaster' | 'tiles' | 'planks' | 'fabric', repeat: [number, number], opts: { color?: string; roughness?: number; normal?: number } = {}) {
  const map = textures.load(`rooms/surface-${name}.webp`);
  map.colorSpace = T.SRGBColorSpace;
  const normalMap = textures.load(`rooms/surface-${name}-normal.webp`);
  for (const t of [map, normalMap]) {
    t.wrapS = t.wrapT = T.RepeatWrapping;
    t.repeat.set(...repeat);
    t.anisotropy = 8;
  }
  const s = opts.normal ?? 0.6;
  return new T.MeshPhysicalMaterial({
    map, normalMap, normalScale: new T.Vector2(s, s), color: opts.color ?? '#ffffff', roughness: opts.roughness ?? 0.7,
  });
}

/** Text and shapes on a small local canvas, drawn by `paint` in canvas pixels. */
export function canvasTexture(width: number, height: number, paint: (ctx: CanvasRenderingContext2D) => void) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  paint(canvas.getContext('2d')!);
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace;
  texture.anisotropy = 8;
  return texture;
}

const FONT = 'Inter, "Helvetica Neue", Arial, sans-serif';
const MONO = 'ui-monospace, Menlo, Consolas, monospace';
export { FONT, MONO };

/** A thin modern monitor on a round foot, facing +z, its screen showing `screen`. */
export function monitor(parent: T.Object3D, screen: T.Texture | null, x: number, z: number, turn: number, width = 0.6, glow = 1.6) {
  const group = new T.Group();
  group.position.set(x, 0, z);
  group.rotation.y = turn;
  const height = width * 0.5625;
  const metal = surface('#c9ccd0', 0.32, 0.9);
  const black = surface('#121316', 0.4, 0.2);
  const foot = part(group, new T.CylinderGeometry(0.11, 0.115, 0.012, 48), metal, 0, 0.006, 0.02);
  foot.receiveShadow = true;
  box(group, metal, 0.035, 0.2, 0.018, 0, 0.11, -0.01, 0.006);
  const y = 0.12 + height / 2;
  box(group, black, width + 0.012, height + 0.012, 0.014, 0, y, 0.004, 0.004);
  const lit = new T.MeshPhysicalMaterial({
    color: '#05070a', roughness: 0.18, clearcoat: 1, clearcoatRoughness: 0.05,
    emissive: screen ? 0xffffff : 0x000000, emissiveMap: screen, emissiveIntensity: screen ? glow : 0,
  });
  const face = part(group, new T.PlaneGeometry(width, height), lit, 0, y, 0.0115);
  face.castShadow = false;
  parent.add(group);
  return { group, face, material: lit };
}

/** A low aluminium keyboard and a mouse. */
export function keyboard(parent: T.Object3D, x: number, z: number, turn = 0) {
  const group = new T.Group();
  group.position.set(x, 0, z);
  group.rotation.y = turn;
  const keys = canvasTexture(512, 160, ctx => {
    ctx.fillStyle = '#d8dadd';
    ctx.fillRect(0, 0, 512, 160);
    ctx.fillStyle = '#f7f7f8';
    for (let r = 0; r < 5; r++) for (let c = 0; c < 15; c++) {
      const w = r === 4 && c > 4 && c < 10 ? 0 : 30;
      if (w) ctx.fillRect(8 + c * 33.4, 8 + r * 30, w, 25);
    }
    ctx.fillRect(8 + 5 * 33.4, 8 + 4 * 30, 5 * 33.4 - 4, 25);
  });
  const top = new T.MeshPhysicalMaterial({ map: keys, roughness: 0.45, metalness: 0.2 });
  part(group, new RoundedBoxGeometry(0.36, 0.009, 0.115, 2, 0.003), top, 0, 0.0045, 0);
  const mouse = part(group, new T.SphereGeometry(0.03, 24, 12), surface('#e9eaec', 0.35), 0.25, 0.006, 0.01);
  mouse.scale.set(0.95, 0.34, 1.7);
  parent.add(group);
  return group;
}

/** A glazed ceramic mug with a handle, turned on a lathe. */
export function mug(parent: T.Object3D, x: number, z: number, glaze = '#f1ede6', coffee = true) {
  const group = new T.Group();
  group.position.set(x, 0, z);
  const outline = [[0, 0], [0.036, 0], [0.04, 0.004], [0.041, 0.09], [0.0435, 0.095], [0.038, 0.095], [0.036, 0.008], [0, 0.008]]
    .map(([r, y]) => new T.Vector2(r, y));
  const ceramic = new T.MeshPhysicalMaterial({ color: glaze, roughness: 0.18, clearcoat: 0.8, clearcoatRoughness: 0.12 });
  part(group, new T.LatheGeometry(outline, 48), ceramic, 0, 0, 0);
  const handle = part(group, new T.TorusGeometry(0.024, 0.0065, 12, 24, Math.PI * 1.2), ceramic, 0.043, 0.05, 0);
  handle.rotation.z = -Math.PI * 0.6;
  if (coffee) part(group, new T.CircleGeometry(0.0365, 40), surface('#3b200e', 0.12), 0, 0.078, 0).rotation.x = -Math.PI / 2;
  parent.add(group);
  return group;
}

/** A recessed LED panel: a glowing face you can see. Real light comes from the room's own lights. */
export function ceilingPanel(parent: T.Object3D, x: number, y: number, z: number, w = 0.6, d = 1.2, glow = 3.2) {
  const frame = box(parent, surface('#e7e7e4', 0.6), w + 0.04, 0.02, d + 0.04, x, y + 0.012, z);
  frame.castShadow = false;
  const face = part(parent, new T.PlaneGeometry(w, d), new T.MeshBasicMaterial({ color: new T.Color('#fff8ee').multiplyScalar(glow) }), x, y, z);
  face.rotation.x = Math.PI / 2;
  face.castShadow = false;
  return face;
}

/** Towers and sky seen through a window, with a soft haze toward the horizon. */
export function skyline(seed = 1) {
  return canvasTexture(1024, 512, ctx => {
    const sky = ctx.createLinearGradient(0, 0, 0, 512);
    sky.addColorStop(0, '#8fb7d9');
    sky.addColorStop(0.62, '#dfe9ef');
    sky.addColorStop(1, '#f3f1ea');
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, 1024, 512);
    let s = seed;
    const rand = () => (s = (s * 16807) % 2147483647) / 2147483647;
    for (const [depth, tone] of [[0, '#b9c8d3'], [1, '#97a9b6'], [2, '#6f8291']] as const) {
      ctx.filter = depth === 0 ? 'blur(2px)' : 'none';
      for (let x = -20; x < 1024;) {
        const w = 40 + rand() * 70, h = 120 + rand() * 200 + depth * 50;
        const top = 512 - h;
        ctx.fillStyle = tone;
        ctx.fillRect(x, top, w, h);
        ctx.fillStyle = depth === 2 ? 'rgba(235,242,247,0.35)' : 'rgba(235,242,247,0.22)';
        for (let wy = top + 8; wy < 512; wy += 12) for (let wx = x + 5; wx < x + w - 6; wx += 9) if (rand() > 0.25) ctx.fillRect(wx, wy, 5, 6);
        x += w + rand() * 18;
      }
    }
  });
}

/** Seconds that wrap once a day so float precision never drifts in long sessions. */
export const wrap = (t: number) => t % 86400;

/**
 * Refracting glass (transmission) makes three.js draw the whole room a second time every frame.
 * Keep it at high quality; below that, the room's glass becomes plain see-through at the same
 * tint, a little clearer. Call from the room's quality(level) hook (the stage calls it once the room is built).
 */
export function seeThrough(root: T.Object3D, level: string) {
  root.traverse(node => {
    const material = (node as T.Mesh).material;
    for (const m of Array.isArray(material) ? material : material ? [material] : []) {
      if (!(m instanceof T.MeshPhysicalMaterial)) continue;
      const base = (m.userData.transmission ??= m.transmission) as number;
      if (!base) continue;
      const opacity = (m.userData.opacity ??= m.opacity) as number;
      // Without refraction the same opacity reads as frosted, so the glass gets clearer too.
      m.transmission = level === 'high' ? base : 0;
      m.opacity = level === 'high' ? opacity : opacity * 0.4;
    }
  });
}

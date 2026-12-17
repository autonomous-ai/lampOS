// Plain colours and the finishes they come in. A finish is a set of physical material settings
// (three.js MeshPhysicalMaterial): roughness and metalness, a clear coat on top, a soft sheen,
// a pearl's thin-film shimmer, flakes under the coat, and how much of the robot's own light shows through.

export type Colour = { id: string; name: string; hex: string };

export const colours: readonly Colour[] = [
  { id: 'mocha', name: 'Soft mocha', hex: '#a47864' },
  { id: 'sage', name: 'Sage', hex: '#9caf88' },
  { id: 'butter', name: 'Butter yellow', hex: '#f3d98b' },
  { id: 'cherry', name: 'Cherry red', hex: '#b3122a' },
  { id: 'midnight', name: 'Midnight blue', hex: '#1d2b4f' },
  { id: 'lavender', name: 'Lavender', hex: '#b9a6dc' },
  { id: 'graphite', name: 'Graphite', hex: '#3d4045' },
  { id: 'cloud', name: 'Cloud white', hex: '#eeece6' },
];

export type Finish = {
  id: string; name: string;
  roughness: number; metalness: number;
  /** Mix the colour this far towards white (chrome and pearl read lighter). */
  lighten?: number;
  clearcoat?: number; clearcoatRoughness?: number;
  sheen?: number; sheenRoughness?: number;
  iridescence?: number;
  /** Strength of the dielectric reflection (1 is plastic, lower is chalky). */
  specularIntensity?: number;
  /** Tilt of tiny flakes under the coat, 0 for none. */
  flakes?: number;
  /** How much brighter the ring shines through the shell than on the factory finish. */
  glow?: number;
};

export const finishes: readonly Finish[] = [
  { id: 'matte', name: 'Matte', roughness: 0.88, metalness: 0, specularIntensity: 0.35 },
  { id: 'satin', name: 'Satin', roughness: 0.45, metalness: 0, clearcoat: 0.3, clearcoatRoughness: 0.4 },
  { id: 'gloss', name: 'Gloss', roughness: 0.2, metalness: 0, clearcoat: 1, clearcoatRoughness: 0.03 },
  { id: 'metallic', name: 'Metallic', roughness: 0.38, metalness: 0.75, clearcoat: 1, clearcoatRoughness: 0.05, flakes: 0.18 },
  { id: 'chrome', name: 'Chrome', roughness: 0.04, metalness: 1, lighten: 0.45 },
  { id: 'pearl', name: 'Pearl', roughness: 0.3, metalness: 0.05, lighten: 0.25, clearcoat: 1, clearcoatRoughness: 0.06, iridescence: 1, sheen: 0.4, sheenRoughness: 0.4, flakes: 0.06 },
  { id: 'frosted', name: 'Frosted', roughness: 0.62, metalness: 0, lighten: 0.2, clearcoat: 0.5, clearcoatRoughness: 0.55, sheen: 0.8, sheenRoughness: 0.5, glow: 3 },
  { id: 'soft-touch', name: 'Soft-touch', roughness: 0.96, metalness: 0, specularIntensity: 0.15, sheen: 1, sheenRoughness: 0.75 },
];

/** Mix a #rrggbb colour towards white. */
export function lighter(hex: string, amount: number) {
  const n = parseInt(hex.slice(1), 16);
  const mix = (c: number) => Math.round(c + (255 - c) * amount).toString(16).padStart(2, '0');
  return '#' + mix(n >> 16) + mix(n >> 8 & 255) + mix(n & 255);
}

/** A round chip of a colour in a finish, painted in 2D so the panel needs no second WebGL context. */
export function drawChip(hex: string, finish: Finish | undefined, size = 64) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const c = canvas.getContext('2d')!;
  const r = size / 2;
  const f = finish ?? finishes[1];
  const base = lighter(hex, f.lighten ?? 0);
  c.save();
  c.beginPath();
  c.arc(r, r, r - 1, 0, Math.PI * 2);
  c.clip();
  // Body: lit from the top left, darker towards the bottom right.
  const body = c.createRadialGradient(r * 0.7, r * 0.6, 0, r, r, r * 1.15);
  const shade = f.metalness > 0.5 ? 0.55 : f.roughness > 0.8 ? 0.82 : 0.7;
  body.addColorStop(0, lighter(base, f.roughness > 0.8 ? 0.08 : 0.15));
  body.addColorStop(0.65, base);
  body.addColorStop(1, darker(base, shade));
  c.fillStyle = body;
  c.fillRect(0, 0, size, size);
  if (f.id === 'chrome') {
    // A horizon in the reflection, as polished metal shows it.
    const band = c.createLinearGradient(0, 0, 0, size);
    band.addColorStop(0, 'rgba(255,255,255,0.75)');
    band.addColorStop(0.44, 'rgba(255,255,255,0.15)');
    band.addColorStop(0.5, 'rgba(0,0,0,0.55)');
    band.addColorStop(0.62, 'rgba(0,0,0,0.1)');
    band.addColorStop(1, 'rgba(255,255,255,0.35)');
    c.fillStyle = band;
    c.fillRect(0, 0, size, size);
  }
  if (f.iridescence) {
    const film = c.createConicGradient?.(0.6, r, r);
    if (film) {
      for (const [at, colour] of [[0, '#ff9ad855'], [0.25, '#9ad8ff55'], [0.5, '#c9ffd555'], [0.75, '#ffe39a55'], [1, '#ff9ad855']] as const) film.addColorStop(at, colour);
      c.fillStyle = film;
      c.fillRect(0, 0, size, size);
    }
  }
  if (f.flakes) {
    let seed = 7;
    const random = () => ((seed = Math.imul(1664525, seed) + 1013904223 >>> 0) / 4294967296);
    for (let i = 0; i < size * 3; i++) {
      c.fillStyle = `rgba(255,255,255,${0.15 + 0.5 * random() * f.flakes})`;
      c.fillRect(random() * size, random() * size, 1, 1);
    }
  }
  if (f.sheen) {
    // A soft bright rim, as fabric-like or frosted surfaces catch light at a glancing angle.
    const rim = c.createRadialGradient(r, r, r * 0.55, r, r, r);
    rim.addColorStop(0, 'rgba(255,255,255,0)');
    rim.addColorStop(1, `rgba(255,255,255,${0.35 * f.sheen})`);
    c.fillStyle = rim;
    c.fillRect(0, 0, size, size);
  }
  // The highlight: small and sharp on a clear coat, wide and faint on a rough surface.
  const coat = f.clearcoat ?? 0;
  const rough = coat > 0.5 ? f.clearcoatRoughness ?? f.roughness : f.roughness;
  const spot = r * (0.12 + 0.6 * rough);
  const glint = c.createRadialGradient(r * 0.62, r * 0.55, 0, r * 0.62, r * 0.55, spot);
  const strength = Math.max(coat, f.metalness, 1 - f.roughness) * (f.specularIntensity ?? 1);
  glint.addColorStop(0, `rgba(255,255,255,${Math.min(0.95, 0.15 + 0.85 * strength)})`);
  glint.addColorStop(1, 'rgba(255,255,255,0)');
  c.fillStyle = glint;
  c.fillRect(0, 0, size, size);
  c.restore();
  // A hairline edge so pale colours stand out on the panel.
  c.strokeStyle = 'rgba(255,255,255,0.22)';
  c.lineWidth = 1;
  c.beginPath();
  c.arc(r, r, r - 1, 0, Math.PI * 2);
  c.stroke();
  return canvas;
}

function darker(hex: string, keep: number) {
  const n = parseInt(hex.slice(1), 16);
  const mix = (v: number) => Math.round(v * keep).toString(16).padStart(2, '0');
  return '#' + mix(n >> 16) + mix(n >> 8 & 255) + mix(n & 255);
}

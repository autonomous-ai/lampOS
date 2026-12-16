// The lamp's ring of 32 lights, as this page draws it: each effect a function of time. These effects are the page's
// own, first drawn after the lamp's earlier software, and are not the ring's own patterns: a lamp's ring today takes a
// colour, steady or as `breathe`, `candle` or `pulse`, or a colour for each of its 32 pixels (sdk/GUIDE.md, "Light"),
// and nothing here is sent to one yet. A colour is the colour seen on a screen, not the ring's own small numbers.

export const LEDS = 32;
export const EFFECTS = ['solid', 'breathing', 'candle', 'pulse', 'rainbow', 'flash', 'blink', 'off'] as const;
export type Effect = (typeof EFFECTS)[number];
/** The ring's look from `t` seconds into a move on: a colour (#rrggbb), how it moves, and how fast (a breath takes
    3 / speed seconds). */
export type LightKey = { t: number; color: string; effect: Effect; speed: number };

export const RESTING: LightKey = { t: 0, color: '#ffd9a8', effect: 'solid', speed: 1 };      // a lamp, on: warm white

export const hex = (color: string): [number, number, number] => {
  const m = /^#?([0-9a-f]{6})$/i.exec(color.trim());
  if (!m) return [1, 0.85, 0.66];
  const n = parseInt(m[1], 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
};
export const isHex = (color: unknown): color is string => typeof color === 'string' && /^#[0-9a-f]{6}$/i.test(color.trim());

const hsv = (h: number, s: number, v: number): [number, number, number] => {
  const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), u = v * (1 - (1 - f) * s);
  return ([[v, u, p], [q, v, p], [p, v, u], [p, q, v], [u, p, v], [v, p, q]] as [number, number, number][])[((i % 6) + 6) % 6];
};
// (the candle's flicker, the same at every play: a pixel's level wanders between 0.8 and 1, as effects.py's does)
const hash = (a: number, b: number) => {
  const x = Math.sin(a * 127.1 + b * 311.7) * 43758.5453;
  return x - Math.floor(x);
};
const wander = (pixel: number, x: number) => {
  const i = Math.floor(x), f = x - i, s = f * f * (3 - 2 * f);
  return hash(pixel, i) + (hash(pixel, i + 1) - hash(pixel, i)) * s;
};

/** The ring `since` seconds after its look began: 32 colours, each 0 to 1, written into `out` (r, g, b a pixel). */
export function ringAt(light: LightKey, since: number, out: Float32Array): void {
  const [r, g, b] = hex(light.color);
  const speed = Math.max(0.05, light.speed || 1), t = Math.max(0, since);
  for (let i = 0; i < LEDS; i += 1) {
    let level = 1, cr = r, cg = g, cb = b;
    switch (light.effect) {
      case 'off': level = 0; break;
      case 'solid': break;
      case 'breathing': level = Math.sin(Math.PI * ((t / (3 / speed)) % 1)); break;               // (100 steps of 0.03 / speed)
      case 'candle': level = 0.8 + 0.2 * wander(i, t * (1.2 + 2 * speed)); break;
      case 'blink': level = Math.floor(t * speed * 6) % 2 === 0 ? 1 : 0; break;                    // (speed 1: about 3 a second)
      case 'flash': {                                                                               // (three quick flashes, then lit)
        const on = 0.15 / speed, period = on + 0.1 / speed;
        level = t >= 3 * period ? 1 : t % period < on ? 1 : 0;
        break;
      }
      case 'pulse': {                                                                               // (one light going round the ring)
        const head = (t / (0.04 / speed)) % LEDS, width = Math.max(2, LEDS / 6);
        const delta = Math.abs(i - head), dist = Math.min(delta, LEDS - delta);
        level = Math.max(0, 1 - dist / width);
        break;
      }
      case 'rainbow': [cr, cg, cb] = hsv((t * speed / 3 + i / LEDS) % 1, 1, 1); break;             // (the hue itself goes round)
    }
    out[i * 3] = cr * level;
    out[i * 3 + 1] = cg * level;
    out[i * 3 + 2] = cb * level;
  }
}

/** A move's light at `t` seconds into it: the look that began last, a quarter of a second to come in over the one before. */
export function lightAt(keys: LightKey[], t: number, out: Float32Array, scratch: Float32Array): void {
  let now = 0;
  for (let i = 0; i < keys.length; i += 1) if (keys[i].t <= t) now = i;
  const key = keys[now] || RESTING;
  ringAt(key, t - key.t, out);
  const fade = (t - key.t) / 0.25;
  if (now > 0 && fade < 1) {
    const before = keys[now - 1];
    ringAt(before, t - before.t, scratch);
    for (let i = 0; i < out.length; i += 1) out[i] = scratch[i] + (out[i] - scratch[i]) * fade;
  }
}

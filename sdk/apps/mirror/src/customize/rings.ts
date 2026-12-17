// Colours for the light ring of the 3D robot. Live shows the robot's own colour; Match takes the shell's colour
// (a pattern's accents, all around the ring). The rest go around the ring as a gradient, some turning slowly.
// Live brightness and power always apply, and the physical robot is never changed.

export type Ring = { id: string; name: string; stops?: readonly string[]; spin?: boolean };

export const rings: readonly Ring[] = [
  { id: 'live', name: 'Live' },
  { id: 'match', name: 'Match' },
  { id: 'sunset', name: 'Sunset', stops: ['#ff6a00', '#ff2d6f', '#b43cff', '#ff2d6f'] },
  { id: 'aurora', name: 'Aurora', stops: ['#1dff8e', '#00c2ff', '#8a4dff', '#00c2ff'], spin: true },
  { id: 'ocean', name: 'Ocean', stops: ['#0047ff', '#00d5ff', '#00ffb4', '#00d5ff'] },
  { id: 'candy', name: 'Candy', stops: ['#ff5fcf', '#b28dff', '#6dffd0', '#b28dff'] },
  { id: 'ember', name: 'Ember', stops: ['#ff1e00', '#ff7a00', '#ffc400', '#ff7a00'] },
  { id: 'rainbow', name: 'Rainbow', stops: ['#ff0000', '#ffb000', '#7dff00', '#00ffd0', '#0060ff', '#b000ff'], spin: true },
];

/** The ring's colour at a share (0 to 1) of the way around, from its stops, closed into a loop. */
export function around(stops: readonly number[][], at: number): number[] {
  if (stops.length === 1) return stops[0];
  const x = ((at % 1) + 1) % 1 * stops.length;
  const i = Math.floor(x), t = x - i;
  const a = stops[i], b = stops[(i + 1) % stops.length];
  return a.map((v, k) => v + (b[k] - v) * t);
}

/** A small ring as the panel shows it, drawn in 2D. */
export function drawRing(stops: readonly string[] | undefined, size = 64) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const c = canvas.getContext('2d')!;
  const r = size / 2;
  c.fillStyle = '#1b1f25';
  c.beginPath();
  c.arc(r, r, r - 1, 0, Math.PI * 2);
  c.fill();
  const colours = stops?.length ? [...stops, stops[0]] : ['#ffb45c', '#ffb45c'];
  const conic = c.createConicGradient?.(-Math.PI / 2, r, r);
  if (conic) colours.forEach((colour, i) => conic.addColorStop(i / (colours.length - 1), colour));
  c.strokeStyle = conic ?? colours[0];
  c.lineWidth = size * 0.17;
  c.shadowColor = colours[0];
  c.shadowBlur = size * 0.12;
  c.beginPath();
  c.arc(r, r, r * 0.62, 0, Math.PI * 2);
  c.stroke();
  return canvas;
}

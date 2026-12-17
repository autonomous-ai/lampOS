import type { Link } from './link.ts';

/** Only an unmoved primary click on the model is a pat. Orbit drags are never pats. */
export function headPat(canvas: HTMLCanvasElement, link: Link, hit: (x: number, y: number) => boolean) {
  let down: PointerEvent | undefined;
  canvas.addEventListener('pointerdown', e => { down = e.isPrimary && e.button === 0 ? e : undefined; });
  canvas.addEventListener('pointercancel', () => { down = undefined; });
  canvas.addEventListener('pointermove', e => {
    if (down && Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) > 5) down = undefined;
  });
  canvas.addEventListener('click', e => {
    const start = down;
    down = undefined;
    if (!start || Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) > 5) return;
    if (link.state.phase !== 'open' || link.info?.name !== 'simulated lamp-bridge' ||
        ![...link.services.values()].some(s => s.name === 'sim/sense')) return;
    const rect = canvas.getBoundingClientRect();
    if (!hit(2 * (e.clientX - rect.left) / rect.width - 1, 1 - 2 * (e.clientY - rect.top) / rect.height)) return;
    void link.call('sim/sense', { sense: 'touch', value: 'pet' }).catch(error => link.onStatus?.(2, String(error)));
  });
}

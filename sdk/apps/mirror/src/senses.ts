import type { Link } from './link.ts';

/** Only the kit simulator advertises this panel. A real robot gets no extra subscriptions. */
export function simulatedRoom(link: Link, panel: HTMLElement) {
  const stops: (() => void)[] = [];
  const show = (name: string, value: string) => {
    panel.querySelector<HTMLElement>(`[data-sense="${name}"]`)!.textContent = value;
  };
  return (active: boolean) => {
    if (active === !panel.hidden) return;
    panel.hidden = !active;
    if (!active) {
      for (const stop of stops.splice(0)) stop();
      return;
    }
    show('people', 'Waiting for presence');
    show('air', 'Waiting for air');
    show('touch', 'No touch yet');
    show('level', 'Waiting for sound');
    show('sound', 'No sudden sound yet');
    const watch = (topic: string, read: (fields: Record<string, unknown>) => void) => {
      stops.push(link.subscribe(topic, message => {
        if (message && typeof message === 'object') read(message as Record<string, unknown>);
      }));
    };
    watch('room/presence', m => show('people', m.someone ? 'Someone is here' : 'Nobody here'));
    watch('air/state', m => show('air',
      `${m.feel} · CO₂ ${m.co2_ppm} ppm · ${m.temperature} °C · ${m.humidity}% RH · PM2.5 ${m.pm2_5} µg/m³`));
    watch('ears/level', m => show('level', `${m.level_db} dBFS`));
    watch('ears/sudden', m => show('sound', `Last sudden sound: ${m.peak_db} dBFS`));
    watch('controls/touch', m => show('touch', `Last touch: ${m.source}`));
    watch('controls/pet', () => show('touch', 'Last touch: pet on the head'));
  };
}

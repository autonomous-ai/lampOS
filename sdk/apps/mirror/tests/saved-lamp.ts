import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** A `pai sim` config folder whose lamp has its name already, so Mirror's first-run pop-up is not over the page. */
export function savedLamp(home: string) {
  mkdirSync(join(home, 'pai'), { recursive: true });
  writeFileSync(join(home, 'pai', 'sim-lamp.json'), JSON.stringify({ name: 'Lamp', skin: 'original', heard: true }));
}

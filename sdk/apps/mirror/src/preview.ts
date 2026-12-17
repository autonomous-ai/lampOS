// The ?person= preview: where a person goes and who they are. Pure, so the choice is tested without a browser.
import type { Action, PersonOptions } from './person.ts';
import { looks, type Look } from './looks.ts';

const SEATED = ['type', 'sit', 'lean', 'look', 'talk', 'wave', 'cards', 'write', 'read'];

/** At the morning desk (over the shoulder) or on the open floor (whole body, wide shot), with the asked look. */
export function previewPlan(asked: URLSearchParams):
  { at: 'desk'; action: string; look?: Look; shot: 'two' | 'wide' } | { at: 'floor'; options: PersonOptions; shot: 'wide' } {
  const action = asked.get('person') || 'type';
  const wanted = asked.get('look');
  const look = (looks as readonly string[]).includes(wanted ?? '') ? wanted as Look : undefined;
  const seated = SEATED.includes(action);
  if (!asked.has('floor') && (seated || ['stand', 'walk'].includes(action))) return { at: 'desk', action, look, shot: seated ? 'two' : 'wide' };
  const options: PersonOptions = action === 'plank'
    ? { at: { x: 1.75, y: -.73, z: .5 }, facing: -Math.PI / 2, action: 'plank', look }
    : { at: { x: 1.05, y: -.73, z: .25 }, facing: -.45, action: action as Action, look };
  return { at: 'floor', options, shot: 'wide' };
}

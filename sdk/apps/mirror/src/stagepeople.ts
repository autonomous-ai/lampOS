// The simulator's people, drawn in whatever room is open. pai sim keeps `sim/stage` with every person in the scene
// (sdk/scenes/<place>.json): a spot [x, z, facing in degrees] in room metres, a pose, a colour, and while walking a
// move {from, to, t0, takes}. Rooms need no code for them: each room puts its floor at y = -0.73 and its work
// surface at y = 0, and a seated person's spot is the seat of their chair. The person loads only once a scene has
// someone in it (person.ts, lazily), after the room's first picture.
import * as T from 'three';
import type { Action } from './person.ts';

export type StagePerson = {
  id: string; name?: string; colour?: string; pose?: string; speaking?: boolean; away?: boolean;
  /** Where they look ('lamp', 'screen'), and who they look like (a person.ts look; chosen by id when absent). */
  look?: string; appearance?: string;
  /** x, z and facing in degrees; an optional fourth number is the seat's height above the floor in metres. */
  at: [number, number, number, number?]; move?: { from: number[]; to: number[]; t0: number; takes: number };
};
type Person = Awaited<ReturnType<typeof import('./person.ts').addPerson>>;
type Host = { addPerson(options: import('./person.ts').PersonOptions): Promise<Person> };

export const FLOOR = -0.73;
/** The seat height the person's seated pose is drawn for, and a bar stool's. */
const CHAIR_SEAT = 0.45, STOOL_SEAT = 0.78;
// The robot stands at about (-0.42, 0, -0.1) in every room; a person looking at it looks at its head.
const ROBOT = new T.Vector3(-0.42, 0.3, -0.1);
const SEATED = new Set(['sit', 'type', 'lean', 'look', 'write', 'cards', 'read']);
// Poses of the upper body and face: the person keeps sitting or standing as they were.
const POSTURE = new Set(['clap', 'laugh', 'yawn', 'stretch', 'nod']);

/** The person's action for a stage pose. Unknown poses stand. */
export function actionOf(person: StagePerson, wasSeated: boolean): Action {
  const pose = person.pose ?? 'stand';
  if (person.move || pose === 'walk' || pose === 'leave') return 'stroll';
  // Speaking keeps the posture: seated people talk with their hands in place, standing ones gesture.
  if (person.speaking) return SEATED.has(pose) || (wasSeated && (pose === 'look' || POSTURE.has(pose))) ? 'talk' : 'gesture';
  const map: Record<string, Action> = {
    sit: 'sit', type: 'type', lean: 'lean', stand: 'stand', wave: 'wave', drink: 'toast', look: 'look', nod: 'nod',
    clap: 'clap', laugh: 'laugh', stretch: 'stretch', yawn: 'yawn', pat: 'wave', push: 'wave', knock: 'wave',
    dance: 'dance', squat: 'squat', plank: 'plank', cook: 'cook', write: 'write', cards: 'cards', toast: 'toast',
    luggage: 'luggage', gesture: 'gesture', read: 'read',
  };
  const action = map[pose] ?? 'stand';
  // look and wave keep the posture they start in; a seated look stays seated.
  return action === 'look' && !wasSeated ? 'look' : action;
}

const OTHERS = ['ana', 'ben', 'kim', 'elder', 'young', 'ren'] as const;
// Chosen only by name or appearance, never at random for an adult's name.
const NAMED_ONLY = ['teen'] as const;
// The scenes' people by first name, so a look fits a name when the scene names no appearance (Kenji isn't drawn as
// a young woman). Anyone else keeps a look chosen by their id.
const BY_NAME: Record<string, typeof OTHERS[number] | typeof NAMED_ONLY[number]> = {
  ana: 'ana', ben: 'ben', kim: 'kim', kenji: 'ren', mai: 'kim', priya: 'ana', lucia: 'young', maya: 'young',
  mia: 'teen', dana: 'kim', leo: 'ben', tom: 'elder', lee: 'elder',
};
/** Who a scene person looks like: their own `appearance` if the scene names one, the owner for 'you', otherwise a look
    chosen by their id, the same on every run. */
export function lookOf(person: StagePerson): import('./person.ts').Look {
  const own = person.appearance;
  if (own && (own === 'owner' || ([...OTHERS, ...NAMED_ONLY] as readonly string[]).includes(own))) return own as never;
  if (person.id === 'you') return 'owner';
  const first = (person.name ?? person.id).split(/\s/)[0].toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '');
  const named = BY_NAME[first] ?? BY_NAME[person.id.toLowerCase()] ?? OTHERS.find(look => look === person.id.toLowerCase());
  if (named) return named;
  let hash = 0;
  for (const c of person.id) hash = (hash * 31 + c.charCodeAt(0)) >>> 0;
  return OTHERS[hash % OTHERS.length];
}

/** A person's heading while walking: along the move; otherwise the spot's facing. */
export function headingOf(person: StagePerson) {
  const m = person.move;
  if (m && m.from.length >= 2 && m.to.length >= 2 && (m.to[0] !== m.from[0] || m.to[1] !== m.from[1]))
    return Math.atan2(m.to[0] - m.from[0], m.to[1] - m.from[1]);
  return T.MathUtils.degToRad(person.at[2] ?? 0);
}

type One = { person?: Person; loading?: Promise<void>; action?: Action; seated: boolean; seat?: number; data: StagePerson; said?: string; watching?: string };

/** What `name` is saying, from the stage's captions ("Ana says: …"), newest first. */
export function lineOf(lines: string[], name: string) {
  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i];
    if (typeof line === 'string' && line.startsWith(name + ' says: ')) return line.slice(name.length + 7);
  }
  return '';
}

export class StagePeople {
  private people = new Map<string, One>();
  private lines: string[] = [];
  private host: Host;
  /** The room's floor (sim/scene place.floor), -0.73 unless the place says otherwise. */
  floor = FLOOR;
  private scene: () => T.Scene | undefined;

  constructor(host: Host, scene: () => T.Scene | undefined) {
    this.host = host;
    this.scene = scene;
  }

  private scene_ = '';

  /** The newest sim/stage people (the away ones are already left out by the simulator). Another scene starts over. */
  show(list: StagePerson[], scene = this.scene_, lines: string[] = []) {
    this.lines = Array.isArray(lines) ? lines : [];
    if (scene !== this.scene_) {
      this.scene_ = scene;
      for (const one of this.people.values()) one.person?.dispose();
      this.people.clear();
    }
    const seen = new Set<string>();
    for (const data of list) {
      if (!data || typeof data.id !== 'string' || !Array.isArray(data.at) || data.away) continue;
      seen.add(data.id);
      const one = this.people.get(data.id) ?? { seated: false, data };
      one.data = data;
      this.people.set(data.id, one);
      if (one.person) this.apply(one);
      else one.loading ??= this.host.addPerson({
        at: { x: data.at[0], y: this.floor, z: data.at[1] }, facing: headingOf(data), robot: ROBOT,
        top: data.colour, action: 'stand', look: lookOf(data),
      }).then(person => {
        if (this.people.get(data.id) !== one) { person.dispose(); return; }
        one.person = person;
        this.apply(one, true);
        this.changed?.(this.shown);
      }, error => console.warn('Could not bring in', data.name ?? data.id, error)).finally(() => { one.loading = undefined; });
    }
    for (const [id, one] of this.people) if (!seen.has(id)) { one.person?.dispose(); this.people.delete(id); }
    this.listen();
    this.changed?.(this.shown);
  }

  /** Told the number of people drawn whenever it may have changed (the page shows it on the canvas for tests). */
  changed?: (shown: number) => void;

  // A group listens: whoever isn't speaking and has nowhere of their own to look turns to the nearest speaker within
  // 3.5 m (eyes first, then the head, as person.lookAt does), and back to their own business when the speaking stops.
  private listen() {
    const speakers = [...this.people.values()].filter(one => one.data.speaking && one.person);
    for (const one of this.people.values()) {
      const { person, data } = one;
      if (!person || data.speaking || data.move || (data.look && data.look !== '')) continue;
      let nearest: One | undefined, best = 3.5;
      for (const s of speakers) {
        const d = Math.hypot(s.data.at[0] - data.at[0], s.data.at[1] - data.at[1]);
        if (d < best) { best = d; nearest = s; }
      }
      const id = nearest?.data.id;
      if (id === one.watching) continue;
      one.watching = id;
      person.lookAt(nearest?.person?.model.getObjectByName('head')?.getWorldPosition(new T.Vector3()) ?? null);
    }
  }

  private apply(one: One, first = false) {
    const { person, data } = one;
    if (!person) return;
    const m = data.move;
    if (m && m.takes > 0 && m.from.length >= 2 && m.to.length >= 2)
      person.walkSpeed(Math.hypot(m.to[0] - m.from[0], m.to[1] - m.from[1]) / m.takes);
    const action = actionOf(data, one.seated);
    if (action !== one.action) {
      person.play(action);
      one.action = action;
      one.seated = POSTURE.has(data.pose ?? '') ? one.seated : SEATED.has(data.pose ?? '') && action !== 'stroll';
      one.seat = one.seated ? data.at[3] ?? this.pullChair(data) : CHAIR_SEAT;
    }
    // A high seat lifts the whole seated person; their feet then rest on its footrest.
    const lift = one.seated ? Math.max(0, (one.seat ?? CHAIR_SEAT) - CHAIR_SEAT) : 0;
    person.setSpot({ x: data.at[0], y: this.floor + lift, z: data.at[1] }, headingOf(data), first);
    // A speaker says their line and looks at whoever they speak to; a listener named by look turns to them too.
    const text = data.speaking ? lineOf(this.lines, data.name ?? data.id) || '…' : '';
    if (text !== (one.said ?? '')) { person.say(text && text !== '…' ? text : text ? 'mm hm, yes, and then' : null); one.said = text; }
    if (data.move) return;
    const other = data.look && this.people.get(data.look)?.person;
    if (other) person.lookAt(other.model.getObjectByName('head')?.getWorldPosition(new T.Vector3()) ?? ROBOT);
    else if (data.look === 'lamp') person.lookAt(ROBOT);
  }

  // A seated person's chair comes to them: the room's nearest chair, stool or seat within a metre. Returns the seat
  // height to draw them at: a stool's or bar seat's is higher.
  private pullChair(data: StagePerson): number {
    const scene = this.scene();
    if (!scene) return CHAIR_SEAT;
    const spot = new T.Vector3(data.at[0], 0, data.at[1]);
    let best: T.Object3D | undefined, distance = 1;
    scene.traverse(node => {
      if (!/chair|stool|seat/i.test(node.name) || node.userData.person) return;
      const d = Math.hypot(node.position.x - spot.x, node.position.z - spot.z);
      if (d < distance && node.parent && !/chair|stool|seat/i.test(node.parent.name)) { best = node; distance = d; }
    });
    if (best) {
      best.position.x = spot.x;
      best.position.z = spot.z;
      best.rotation.y = T.MathUtils.degToRad(data.at[2] ?? 0);
    }
    return best && /stool|bar/i.test(best.name) ? STOOL_SEAT : CHAIR_SEAT;
  }

  /** A voice started (or, with null, ended) a person's line: the mouth follows it for `seconds`. `who` is an id or a
      name. Later stage updates keep this line until the person stops speaking. */
  say(who: string, text: string | null, seconds?: number) {
    for (const one of this.people.values()) {
      if (one.data.id !== who && one.data.name !== who) continue;
      one.person?.say(text, seconds);
      one.said = text ? (lineOf(this.lines, one.data.name ?? one.data.id) || text) : '';
    }
  }

  /** How many scene people are drawn now (loaded and in the room). */
  get shown() { let n = 0; for (const one of this.people.values()) if (one.person) n++; return n; }

  clear() { this.show([]); }
}

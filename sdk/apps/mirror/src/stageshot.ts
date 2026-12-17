// Which camera shot Mirror takes from the simulator's stage: the scene's shot while a moment plays, or while no moment
// is set (someone the person brought in by hand, framed at the counter); the hero shot otherwise, so a finished
// moment's last shot never sticks.
const SHOTS = ['two', 'visit', 'wide', 'hero'] as const;
export type StageShot = typeof SHOTS[number];

export function stageShotOf(stage: { playing?: unknown; moment?: unknown; shot?: unknown }): StageShot {
  const live = stage.playing === true || stage.moment === null;
  return live && (SHOTS as readonly unknown[]).includes(stage.shot) ? stage.shot as StageShot : 'hero';
}

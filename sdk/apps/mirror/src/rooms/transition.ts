import {roomBytes} from './bytes.ts';
import {ROOMS, roomOf, type Room} from './index.ts';

// A step completes when its promise resolves. Cached steps finish immediately.
export async function prepare(room: Room, report: (percent: number) => void, background = false) {
  if (!room.load) return;
  let done = 0;
  const assets = room.procedural ? ['hdr'] : ['glb','hdr'];
  const complete = () => report(Math.round(++done * 60 / (assets.length + 1)));
  const code = room.load().then(module => { complete(); return module; });
  const priority = background ? 'low' : 'high';
  const files = assets.map(ext => roomBytes('rooms/' + room.id + '.' + ext, priority).then(complete));
  await Promise.all([code, ...files]);
  return code;
}

export function warm(id: string) {
  const room = roomOf(id);
  if (room?.load) void prepare(room, () => {}, true).catch(() => {}); // retry on selection
}

export function prefetchRooms() {
  if ((navigator as Navigator & {connection?: {saveData?: boolean}}).connection?.saveData) return;
  const queue = ROOMS.filter(room => room.load);
  function next() {
    const room = queue.shift();
    if (!room) return;
    const run = () => void prepare(room, () => {}, true).catch(() => {}).then(next);
    if (window.requestIdleCallback) window.requestIdleCallback(run);
    else setTimeout(run, 400);
  }
  next();
}

export function transition(room: Room) {
  const panel = document.getElementById('room-loading')!;
  const bar = panel.querySelector('progress')!;
  const label = panel.querySelector('span')!;
  panel.querySelector('img')!.src = room.picture;
  panel.classList.add('visible');
  bar.hidden = false;
  panel.dataset.room = room.id;
  function update(percent: number) {
    if (panel.dataset.room !== room.id) return;
    label.textContent = 'Loading ' + room.label + '… ' + percent + '%';
    bar.value = percent;
  }
  update(0);
  return update;
}

export function finishRoom(failed = false) {
  const panel = document.getElementById('room-loading')!;
  delete panel.dataset.room;
  if (failed) {
    panel.querySelector('span')!.textContent = 'Room unavailable. Choose another room or try again.';
    panel.querySelector('progress')!.hidden = true;
    setTimeout(() => { if (!panel.dataset.room) panel.classList.remove('visible'); }, 3500);
  } else panel.classList.remove('visible');
}

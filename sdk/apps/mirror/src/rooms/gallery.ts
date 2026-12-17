// The room gallery: one big picture per room in src/rooms/index.ts, between the morning office and Live. In the
// simulator a choice goes through the sim/scene service too, so the simulated senses and `pai sim scene <id>`
// change with it, and a room chosen from the terminal is followed here. Without a simulator a choice only changes
// what Mirror draws.
import type { Link } from '../link.ts';
import { HOME, ROOMS, roomOf } from './index.ts';

export function mountGallery(link: Link, chooseRoom: (id: string) => void, gallery: HTMLDialogElement) {
  const form = gallery.querySelector('form')!;
  const home = form.querySelector<HTMLButtonElement>('#home-room');
  const live = form.querySelector<HTMLButtonElement>('#live-room');
  if (home) home.dataset.room = HOME;
  if (live) live.dataset.room = 'live';
  const after = live ?? form.querySelector('.soon');
  for (const room of ROOMS) {
    if (!room.load) continue;
    const button = document.createElement('button');
    button.className = 'place';
    button.dataset.room = room.id;
    const img = document.createElement('img');
    img.src = room.picture;
    img.alt = '';
    img.decoding = 'async';
    button.append(img, room.label);
    form.insertBefore(button, after);
  }
  for (const button of form.querySelectorAll<HTMLButtonElement>('.place')) {
    const id = button.dataset.room;
    if (id && id !== 'live') button.onclick = () => void choose(id);
  }

  const simulated = () => [...link.services.values()].some(service => service.name === 'sim/scene');
  async function choose(id: string) {
    if (simulated()) {
      try {
        await link.call('sim/scene', { scene: id });
      } catch (error) {
        console.warn(`The simulator has no room ${id}; showing it in Mirror only`, error);
      }
    }
    chooseRoom(id);
  }

  // A room asked for in the address (?room=hotel-front-desk) opens first, and is asked of the simulator once it is
  // here. After that only a change of the simulator's room is followed, so a reconnect never pulls anyone out of Live.
  let wanted = roomOf(new URLSearchParams(location.search).get('room'))?.id;
  if (wanted) chooseRoom(wanted);
  let simScene = HOME;
  link.subscribe('sim/scene', message => {
    const name = (message as { name?: unknown })?.name;
    if (typeof name !== 'string') return;
    if (wanted && name !== wanted) {
      void choose(wanted);
      wanted = undefined;
      return;
    }
    wanted = undefined;
    if (name !== simScene && roomOf(name)) chooseRoom(name);
    simScene = name;
  });

  window.addEventListener('mirror:place', event => {
    const id = (event as CustomEvent<{ id: string }>).detail?.id;
    for (const button of form.querySelectorAll<HTMLButtonElement>('.place')) {
      button.setAttribute('aria-current', String(button.dataset.room === id));
    }
  });
}

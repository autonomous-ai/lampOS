import {warm} from './transition.ts';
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
    if (!id || id === 'live') continue;
    button.onpointerenter = button.onfocus = () => warm(id);
    button.onclick = event => {
      wanted = undefined;
      choose(id); // Stop Live capture synchronously, even before the spinner paints.
      if (!roomOf(id)?.load) return;
      event.preventDefault();
      button.classList.add('picking');
      requestAnimationFrame(() => requestAnimationFrame(() => {
        button.classList.remove('picking');
        if (gallery.open) gallery.close();
      }));
    };
  }

  const simulated = () => [...link.services.values()].some(service => service.name === 'sim/scene');
  // Release Live devices in the click handler, before waiting for the simulator.
  // Send one change at a time and coalesce rapid choices to the latest room.
  let sending: string | undefined;
  let queued: string | undefined;
  function choose(id: string) {
    chooseRoom(id);
    if (!simulated()) return;
    queued = id;
    if (!sending) void sendChoices();
  }
  async function sendChoices() {
    while (queued) {
      sending = queued;
      queued = undefined;
      try {
        await link.call('sim/scene', { scene: sending });
      } catch (error) {
        console.warn(`The simulator has no room ${sending}; showing it in Mirror only`, error);
      } finally {
        sending = undefined;
      }
    }
  }

  // Listen before the initial URL choice. A linked room can open before the simulator connects.
  const cards = [...form.querySelectorAll<HTMLButtonElement>('.place')];
  if (home) home.autofocus = true;
  window.addEventListener('mirror:place', event => {
    const id = (event as CustomEvent<{ id: string }>).detail.id;
    for (const card of cards) {
      card.autofocus = card.dataset.room === id;
      card.setAttribute('aria-current', String(card.autofocus));
    }
  });

  // Follow the actual grid as the window resizes. Only Enter, Space or a click enters a room.
  form.addEventListener('keydown', event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.isComposing) return;
    const visible = cards.filter(card => !card.disabled && card.getClientRects().length);
    const index = visible.findIndex(card => card === event.target);
    if (index < 0) return;
    const columns = visible.filter(card => card.offsetTop === visible[0].offsetTop).length;
    let next: number;
    switch (event.key) {
      case 'Home': next = 0; break;
      case 'End': next = visible.length - 1; break;
      case 'ArrowLeft': next = index - 1; break;
      case 'ArrowRight': next = index + 1; break;
      case 'ArrowUp': next = index - columns; break;
      case 'ArrowDown': next = index + columns; break;
      default: return;
    }
    event.preventDefault();
    visible[next]?.focus();
  });

  // A room asked for in the address (?room=hotel-front-desk) opens first, and is asked of the simulator once it is
  // here. After that only a change of the simulator's room is followed, so a reconnect never pulls anyone out of Live.
  let wanted = roomOf(new URLSearchParams(location.search).get('room'))?.id;
  if (wanted) chooseRoom(wanted);
  let simScene = HOME;
  link.subscribe('sim/scene', message => {
    const name = (message as { name?: unknown })?.name;
    if (typeof name !== 'string') return;
    if (wanted && name !== wanted) {
      choose(wanted);
      wanted = undefined;
      return;
    }
    wanted = undefined;
    // The simulator publishes the scene before replying. Our own echo may
    // already be obsolete if the user chose another room or re-entered Live.
    if (name !== sending && name !== simScene && roomOf(name)) chooseRoom(name);
    simScene = name;
  });

  // Office emits only for the current load. Restore the simulator too, in
  // order behind any selection still in flight. Never reopen Live on failure.
  window.addEventListener('mirror:room-error', event => {
    const previous = (event as CustomEvent<string>).detail;
    wanted = undefined;
    choose(previous === 'live' ? HOME : previous);
  });
}

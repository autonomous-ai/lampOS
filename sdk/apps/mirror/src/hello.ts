/** The first run of `pai sim`, with a relay key or without: name your lamp and pick a skin, in a pop-up over the page. A browser
    plays no sound before a click, so Done or Skip is that click: it gets sound, and the lamp says its name. It asks
    for no camera and no microphone: those stay behind Live. pai sim keeps the answer on disk (sim/lamp), so it is
    asked once, whichever browser opens. */
import { look, type Look } from './customize/look.ts';
import type { Link } from './link.ts';

/** Whether this browser has already been allowed the microphone. It only looks: nobody is asked, nothing is opened. */
export async function micGranted(): Promise<boolean> {
  try {
    return (await navigator.permissions.query({ name: 'microphone' as PermissionName })).state === 'granted';
  } catch {
    return false; // a browser that cannot say
  }
}

/** What Done and Skip do. Call it inside the click: `takeSpeaker` resolves once this page can play what is said next. */
export async function introduce(link: Pick<Link, 'call'>, takeSpeaker: () => Promise<boolean>, value: Look) {
  const speaker = takeSpeaker().catch(() => false);
  const [hears] = await Promise.all([micGranted(), speaker]);
  await link.call('sim/lamp', { ...value, introduce: true, hears });
  look.set(value);
}

export function firstRun(link: Link, takeSpeaker: () => Promise<boolean>) {
  const has = (name: string) => [...link.services.values()].some((service) => service.name === name);
  let box: HTMLElement | null = null, wanted = false, asking = false, done = false, keeping = 0;
  if (has('sim/lamp')) {
    // the name and skin on disk are this page's too, and what is changed in Customize goes back there
    link.call('sim/lamp', {}).then((reply) => {
      const kept = reply as { saved: boolean; name: string; skin: string };
      if (kept.saved) look.set({ name: kept.name, skin: kept.skin });
    }, () => {});
    look.onChange((value) => {
      window.clearTimeout(keeping);
      keeping = window.setTimeout(() => { link.call('sim/lamp', value).catch(() => {}); }, 400);
    });
  }
  const escape = (event: KeyboardEvent) => {
    event.stopPropagation(); // typing a name is not one of Mirror's shortcuts
    if (event.key === 'Escape') { done = true; close(); } // no click, so nothing is saved: asked again next time
  };
  const close = () => {
    if (!box) return;
    window.removeEventListener('keydown', escape, true);
    box.remove();
    box = null;
  };
  const ask = () => {
    box = document.createElement('div');
    box.id = 'sim-hello';
    box.innerHTML = `<form role="dialog" aria-modal="true" aria-labelledby="sim-name-q"><h2 id="sim-name-q">Name your lamp</h2>
      <input type="text" maxlength="28" placeholder="Lamp" autocomplete="off" dir="auto" aria-label="Your lamp's name">
      <h3>Pick a skin</h3><div class="skins" role="group" aria-label="Skin"></div>
      <button type="submit" class="done">Done</button><button type="button" class="skip">Skip</button>
      <p role="alert" hidden></p></form>`;
    const form = box.querySelector('form')!, input = box.querySelector('input')!, error = box.querySelector('p')!;
    let skin = 'original';
    const grid = box.querySelector('.skins')!;
    const tiles = [{ id: 'original', name: 'Original', swatch: () => document.createElement('i') }, ...look.skins()].map((one) => {
      const tile = document.createElement('button');
      tile.type = 'button';
      tile.setAttribute('aria-pressed', String(one.id === skin));
      tile.append(one.swatch(), one.name);
      tile.onclick = () => {
        skin = one.id;
        for (const other of tiles) other.setAttribute('aria-pressed', String(other === tile));
      };
      grid.append(tile);
      return tile;
    });
    const keep = (value: Look) => {
      introduce(link, takeSpeaker, value).then(() => { done = true; close(); }, (why: unknown) => {
        error.textContent = why instanceof Error ? why.message : String(why);
        error.hidden = false;
      });
    };
    form.onsubmit = (event) => {
      event.preventDefault();
      keep({ name: input.value.trim() || 'Lamp', skin });
    };
    box.querySelector<HTMLButtonElement>('.skip')!.onclick = () => keep({ name: 'Lamp', skin: 'original' });
    window.addEventListener('keydown', escape, true);
    document.body.append(box);
    input.focus();
  };
  return {
    /** On while Mirror's speaker is: a muted page asks nothing. */
    show(on: boolean) {
      wanted = on;
      if (!on) { close(); return; }
      if (done || asking || box || !has('sim/lamp')) return;
      asking = true;
      link.call('sim/lamp', {}).then((reply) => {
        if (wanted && !done && !box && !(reply as { saved: boolean }).saved) ask();
      }, () => {}).finally(() => { asking = false; });
    },
    /** The microphone has just been granted (Live): the lamp says it can hear, the first time ever. */
    heard() {
      if (has('sim/lamp')) link.call('sim/lamp', { hears: true }).catch(() => {});
    },
  };
}

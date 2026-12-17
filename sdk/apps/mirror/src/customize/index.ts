import type { Camera, Group } from 'three';
import { profile } from '../profile.ts';
import { painter } from './paint.ts';
import { pickRobot } from './pick.ts';
import { maxName, nameOf, preferences } from './preferences.ts';
import { catalog, drawTile, loadPhoto } from './tiles.ts';
import { patterns as patternNames, readCatalog, type Skin } from './catalog.ts';
import { adopt, download, fromLink, idFor, linkPart, photoSkin } from './maker.ts';
import { colours, drawChip, finishes } from './finishes.ts';
import { drawRing, rings } from './rings.ts';
import './panel.css';

export function customize(canvas: HTMLCanvasElement, openPanel: () => void,
  ringColours?: (stops?: readonly string[], spin?: boolean) => void) {
  const key = 'mirror.customize.v1.' + profile.id;
  const panel = document.querySelector<HTMLElement>('#customize-body')!;
  const badge = document.querySelector<HTMLButtonElement>('#lamp-name')!;
  panel.innerHTML = `
    <label for="display-name">Display name</label>
    <input id="display-name" maxlength="${maxName}" autocomplete="off" dir="auto" aria-describedby="name-help">
    <small id="name-help">Your wake word stays the same.</small>
    <div class="finish-label">Colour <span class="picked" id="picked-colour"></span><button type="button">Original</button></div>
    <div class="colours" role="group" aria-label="Robot colour"></div>
    <div class="finish-label">Finish <span class="picked" id="picked-finish"></span></div>
    <div class="colours coats" role="group" aria-label="Robot finish"></div>
    <button type="button" class="finish-label more" aria-expanded="false" aria-controls="patterns">Pattern <span class="picked" id="picked-pattern"></span></button>
    <div id="patterns" hidden>
      <div class="finishes" role="group" aria-label="Robot pattern"></div>
      <div class="skin-tools">
        <button type="button" data-do="make">Make your own</button>
        <button type="button" data-do="open">Open a file</button>
        <button type="button" data-do="link">Copy link</button>
        <button type="button" data-do="file">Save file</button>
        <button type="button" data-do="remove">Remove</button>
        <input type="file" accept=".json,application/json,image/*" hidden>
      </div>
      <form class="maker" hidden>
        <label>Name <input name="name" maxlength="24" autocomplete="off" required></label>
        <label>Pattern <select name="pattern"></select></label>
        <div class="maker-colours" role="group" aria-label="Skin colours"></div>
        <label>Shine <input type="range" name="shine" min="0" max="100"></label>
        <label>Metal <input type="range" name="metal" min="0" max="100"></label>
        <div class="maker-actions"><button type="button" data-do="shuffle">Shuffle</button>
          <button type="button" data-do="cancel">Cancel</button><button type="submit">Save</button></div>
      </form>
    </div>
    <div class="ring-part"><div class="finish-label">Ring <span class="picked" id="picked-ring"></span></div>
    <div class="colours rings" role="group" aria-label="Ring colour"></div></div>
    <small role="status">Saved here for the 3D robot only.</small>`;
  const input = panel.querySelector('input')!;
  const status = panel.querySelector<HTMLElement>('[role=status]')!;
  let raw = null;
  const unavailable = () => { status.textContent = 'Storage unavailable. Changes last until you reload.'; };
  try { raw = localStorage.getItem(key); } catch { unavailable(); }
  // Skins made or opened here, kept in this browser beside the build's own.
  const mineKey = 'mirror.customize.skins.v1.' + profile.id;
  let mine: Skin[] = [];
  try { mine = readCatalog(JSON.parse(localStorage.getItem(mineKey) ?? '[]'), { photos: true, taken: catalog.map(s => s.id) }); } catch { /* none yet */ }
  let draft: Skin | undefined;
  const skins = () => [...catalog, ...mine, ...(draft ? [draft] : [])];
  const saveMine = () => {
    try { localStorage.setItem(mineKey, JSON.stringify(mine)); } catch { unavailable(); }
  };
  const choice = preferences(raw, [...catalog, ...mine].map(s => s.id), profile.name, colours.map(c => c.id), finishes.map(f => f.id), rings.map(r => r.id));
  const save = () => {
    try { localStorage.setItem(key, JSON.stringify(choice)); } catch { unavailable(); }
  };
  const open = (edit = true) => {
    openPanel();
    if (!edit) return;
    input.focus();
    input.select();
  };

  // A tap leaves the swatches in view; a click or the keyboard goes straight to the name.
  badge.onclick = event => open((event as PointerEvent).pointerType !== 'touch');
  badge.title = 'Customize your robot';
  badge.dir = 'auto';
  badge.textContent = input.value = choice.name;
  input.placeholder = profile.name;
  input.oninput = () => {
    badge.textContent = choice.name = nameOf(input.value, profile.name);
    save();
  };
  input.onblur = () => { input.value = choice.name; };
  input.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) input.blur(); };

  let paint: ReturnType<typeof painter> | undefined;
  panel.querySelector<HTMLElement>('.ring-part')!.hidden = !ringColours;
  const pickedRing = panel.querySelector<HTMLElement>('#picked-ring')!;
  const pickedColour = panel.querySelector<HTMLElement>('#picked-colour')!;
  const pickedFinish = panel.querySelector<HTMLElement>('#picked-finish')!;
  const pickedPattern = panel.querySelector<HTMLElement>('#picked-pattern')!;
  // Patterns fold away to keep the pane short; they show when one is chosen or asked for.
  const more = panel.querySelector<HTMLButtonElement>('.more')!;
  const patterns = panel.querySelector<HTMLElement>('#patterns')!;
  const showPatterns = (open: boolean) => { patterns.hidden = !open; more.setAttribute('aria-expanded', String(open)); };
  more.onclick = () => showPatterns(patterns.hidden);
  showPatterns(choice.skin !== 'original');
  const pressed = new Map<string, HTMLButtonElement>();
  const coatChips = new Map<string, HTMLCanvasElement>();
  const press = (button: HTMLButtonElement, on: boolean) => button.setAttribute('aria-pressed', String(on));
  // The finish chips show the chosen colour, or the pattern's ground, or the factory shell.
  let chipsFor = '';
  let matchFor = '';
  function apply() {
    const skin = skins().find(s => s.id === choice.skin);
    tools.link.disabled = !skin || skin.pattern === 'photo';
    tools.file.disabled = !skin;
    // A greyed-out tool says why.
    tools.link.title = !skin ? 'Pick a pattern first' : skin.pattern === 'photo' ? 'A photo skin is too big for a link: use Save file' : 'Copy a link to this skin';
    tools.file.title = skin ? 'Download this skin\'s .json file' : 'Pick a pattern first';
    tools.remove.hidden = !mine.some(s => s.id === skin?.id);
    const colour = colours.find(c => c.id === choice.color);
    const finish = finishes.find(f => f.id === choice.finish);
    press(pressed.get('original')!, !skin && !colour && !finish);
    for (const [id, button] of pressed) if (id !== 'original') press(button, id === skin?.id || id === 'colour:' + colour?.id || id === 'finish:' + finish?.id);
    pickedColour.textContent = colour?.name ?? '';
    pickedPattern.textContent = skin?.name ?? '';
    pickedFinish.textContent = finish?.name ?? '';
    const ground = colour?.hex ?? skin?.colors[0] ?? '#e9e5dd';
    if (ground !== chipsFor) {
      chipsFor = ground;
      for (const f of finishes) coatChips.get(f.id)!.replaceWith(chip(drawChip(ground, f, 64), f.id));
    }
    // Match follows the shell: its colour, or a pattern's accents all around.
    const matched = colour ? [colour.hex] : skin?.colors.slice(1);
    const matchButton = pressed.get('ring:match')!;
    matchButton.disabled = !matched;
    matchButton.title = matched ? 'Match: the ring follows the robot\'s colours' : 'Match: pick a colour or a pattern first';
    if (String(matched) !== matchFor) {
      matchFor = String(matched);
      matchButton.querySelector('canvas')!.replaceWith(Object.assign(drawRing(matched, 64), { className: 'paint-chip' }));
    }
    const ring = rings.find(r => r.id === choice.ring)!;
    const stops = ring.id === 'match' ? matched : ring.stops;
    pickedRing.textContent = ring.id === 'match' && !matched ? 'Live' : ring.name;
    for (const r of rings) press(pressed.get('ring:' + r.id)!, r.id === (stops || ring.id === 'live' ? ring.id : 'live'));
    ringColours?.(stops, ring.spin);
    if (!skin && !colour && !finish) paint?.();
    else paint?.({ canvas: skin && drawTile(skin), color: colour?.hex, finish: finish ?? skin ?? finishes[1] });
    rove();
  }
  // Each row of swatches is one Tab stop, on its chosen swatch; arrow keys, Home and End move within it.
  const rows = () => [...panel.querySelectorAll<HTMLElement>('.colours, .finishes')];
  const swatchesOf = (row: Element) => [...row.querySelectorAll<HTMLButtonElement>(':scope > button')].filter(b => !b.disabled);
  function rove() {
    for (const row of rows()) {
      const all = swatchesOf(row);
      const on = all.find(b => b.getAttribute('aria-pressed') === 'true') ?? all[0];
      for (const b of all) b.tabIndex = b === on ? 0 : -1;
    }
  }
  panel.addEventListener('keydown', event => {
    const button = (event.target as Element).closest('button');
    const row = button?.parentElement;
    if (!button || !row || !rows().includes(row)) return;
    const all = swatchesOf(row);
    const at = all.indexOf(button as HTMLButtonElement);
    const across = all.filter(b => b.offsetTop === all[0].offsetTop).length || 1;   // (swatches in one line)
    const to = { ArrowRight: at + 1, ArrowLeft: at - 1, ArrowDown: at + across, ArrowUp: at - across, Home: 0, End: all.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    const next = all[Math.max(0, Math.min(all.length - 1, to))];
    for (const b of all) b.tabIndex = b === next ? 0 : -1;
    next.focus();
  });
  function chip(canvas: HTMLCanvasElement, id: string) {
    canvas.className = 'paint-chip';
    coatChips.set(id, canvas);
    return canvas;
  }
  function add(group: Element, key: string, label: string, swatch: HTMLCanvasElement, pick: () => void, named = true) {
    const button = document.createElement('button');
    button.type = 'button';
    button.title = label;
    if (named) button.append(swatch, label);
    else { button.append(swatch); button.setAttribute('aria-label', label); }
    button.onclick = () => { pick(); apply(); save(); };
    group.append(button);
    pressed.set(key, button);
  }
  const reset = panel.querySelector<HTMLButtonElement>('.finish-label button')!;
  reset.onclick = () => { choice.skin = 'original'; choice.color = choice.finish = null; choice.ring = 'live'; apply(); save(); };
  pressed.set('original', reset);
  for (const colour of colours) {
    const swatch = drawChip(colour.hex, finishes[1], 64);
    swatch.className = 'paint-chip';
    add(panel.querySelector('.colours')!, 'colour:' + colour.id, colour.name, swatch, () => {
      choice.color = colour.id;
      choice.skin = 'original';
      choice.finish ??= 'satin';
    }, false);
  }
  for (const f of finishes) {
    add(panel.querySelector('.coats')!, 'finish:' + f.id, f.name, chip(document.createElement('canvas'), f.id), () => { choice.finish = f.id; }, false);
  }
  for (const r of rings) {
    const swatch = drawRing(r.stops, 64);
    swatch.className = 'paint-chip';
    add(panel.querySelector('.rings')!, 'ring:' + r.id, r.name, swatch, () => { choice.ring = r.id; }, false);
  }
  const grid = panel.querySelector('.finishes')!;
  // Pattern thumbnails are drawn in idle time, one at a time, so they never hold up Mirror's first frames
  // (some patterns are hundreds of strokes), and are kept, so saving or removing a skin does not redraw them all.
  const thumbs = new WeakMap<Skin, HTMLCanvasElement>();
  const waiting: [Skin, HTMLCanvasElement][] = [];
  const idle = (run: () => void) => ('requestIdleCallback' in window ? requestIdleCallback(run, { timeout: 800 }) : setTimeout(run, 16));
  const drawNext = () => {
    const next = waiting.shift();
    if (!next) return;
    next[1].getContext('2d')?.drawImage(drawTile(next[0], 96), 0, 0);
    idle(drawNext);
  };
  const thumb = (skin: Skin) => {
    let swatch = skin.image ? undefined : thumbs.get(skin);   // (a photo skin redraws once its picture has decoded)
    if (!swatch) {
      swatch = document.createElement('canvas');
      swatch.width = swatch.height = 96;
      if (!waiting.length) idle(drawNext);
      waiting.push([skin, swatch]);
      thumbs.set(skin, swatch);
    }
    return swatch;
  };
  function renderPatterns() {
    for (const button of grid.querySelectorAll('button')) for (const [id, b] of pressed) if (b === button) pressed.delete(id);
    grid.replaceChildren();
    for (const skin of [...catalog, ...mine]) {
      const swatch = thumb(skin);
      swatch.className = 'finish-swatch';
      add(grid, skin.id, skin.name, swatch, () => { choice.skin = skin.id; choice.color = null; });
    }
  }
  const tools = Object.fromEntries([...panel.querySelectorAll<HTMLButtonElement>('.skin-tools button')]
    .map(b => [b.dataset.do!, b])) as Record<'make' | 'open' | 'link' | 'file' | 'remove', HTMLButtonElement>;
  const say = (text: string) => { status.textContent = text; };
  const keep = (skin: Skin, message: string) => {
    if (mine.length >= 12) return say('You have 12 skins of your own. Remove one first.');
    say(message);  // Storage errors below take precedence.
    mine.push(skin);
    saveMine();
    renderPatterns();
    choice.skin = skin.id;
    choice.color = null;
    showPatterns(true);
    apply();
    save();
  };
  const fileInput = panel.querySelector<HTMLInputElement>('.skin-tools input')!;
  tools.open.onclick = () => fileInput.click();
  fileInput.onchange = async () => {
    const file = fileInput.files?.[0];
    fileInput.value = '';
    if (!file) return;
    const taken = [...catalog, ...mine].map(s => s.id);
    try {
      let skin: Skin | undefined;
      if (file.type.startsWith('image/')) skin = await photoSkin(file, taken);
      else if (file.size <= 200_000) skin = adopt(JSON.parse(await file.text()), taken);
      if (!skin) return say('That file is not a skin. Open a skin\'s .json file or a picture.');
      if (skin.image) await loadPhoto(skin.image);
      keep(skin, `Added ${skin.name}.`);
    } catch (error) {
      say(error instanceof Error && error.message.startsWith('That') ? error.message : 'That file could not be read.');
    }
  };
  tools.link.onclick = async () => {
    const skin = skins().find(s => s.id === choice.skin);
    if (!skin) return;
    const link = location.origin + location.pathname + linkPart(skin);
    try {
      await navigator.clipboard.writeText(link);
      say(`Link copied. Whoever opens it in Mirror gets ${skin.name}.`);
    } catch {
      say(link);
    }
  };
  tools.file.onclick = () => {
    const skin = skins().find(s => s.id === choice.skin);
    if (skin) { download(skin); say(`Saved ${skin.id}.json. Open it in Customize to add it.`); }
  };
  tools.remove.onclick = () => {
    const gone = mine.find(s => s.id === choice.skin);
    if (!gone) return;
    mine = mine.filter(s => s !== gone);
    saveMine();
    renderPatterns();
    choice.skin = 'original';
    apply();
    save();
    say(`Removed ${gone.name}.`);
  };

  // The maker edits a copy and paints it live; Save keeps it, Cancel puts the last look back.
  const form = panel.querySelector<HTMLFormElement>('.maker')!;
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement & HTMLSelectElement;
  for (const name of patternNames) field('pattern').append(new Option(name[0].toUpperCase() + name.slice(1), name));
  const inks = Array.from({ length: 5 }, (_, i) => {
    const ink = Object.assign(document.createElement('input'), { type: 'color' });
    ink.setAttribute('aria-label', `Colour ${i + 1}`);
    form.querySelector('.maker-colours')!.append(ink);
    return ink;
  });
  let before = choice.skin;
  let editing: string | undefined;
  const fallback = ['#1d2b4f', '#f3d98b', '#b3122a', '#9caf88', '#eeece6'];
  tools.make.onclick = event => {
    const from = skins().find(s => s.id === choice.skin && s.pattern !== 'photo');
    const own = from && mine.includes(from);
    editing = own ? from.id : undefined;
    before = choice.skin;
    const colour = colours.find(c => c.id === choice.color)?.hex;
    draft = from ? { ...from, colors: [...from.colors] } : {
      id: '', name: 'My skin', pattern: 'stripes', colors: colour ? [colour, ...fallback.slice(1)] : [...fallback],
      roughness: 0.4, metalness: 0, seed: 1 + Math.floor(Math.random() * 1e6),
    };
    if (!own) draft.name = (from ? `My ${from.name}` : 'My skin').slice(0, 24);
    draft.id = editing ?? '-draft';
    field('name').value = draft.name;
    field('pattern').value = draft.pattern;
    inks.forEach((ink, i) => { ink.value = draft!.colors[i] ?? fallback[i]; });
    field('shine').value = String(Math.round(100 * (1 - draft.roughness)));
    field('metal').value = String(Math.round(100 * draft.metalness));
    form.hidden = false;
    tools.make.parentElement!.hidden = true;
    // A finger tap leaves the name alone: the phone's keyboard would cover the maker.
    if ((event as PointerEvent).pointerType !== 'touch') field('name').focus();
    else form.scrollIntoView({ block: 'nearest' });
    preview();
  };
  function preview() {
    if (!draft) return;
    draft.name = field('name').value.trim().slice(0, 24) || 'My skin';
    draft.pattern = field('pattern').value as Skin['pattern'];
    draft.colors = inks.map(ink => ink.value);
    draft.roughness = 1 - Number(field('shine').value) / 100;
    draft.metalness = Number(field('metal').value) / 100;
    choice.skin = draft.id;
    choice.color = null;
    apply();
  }
  form.oninput = preview;
  const close = () => {
    draft = undefined;
    form.hidden = true;
    tools.make.parentElement!.hidden = false;
  };
  form.querySelector<HTMLButtonElement>('[data-do=shuffle]')!.onclick = () => {
    if (draft) draft.seed = 1 + Math.floor(Math.random() * 1e6);
    preview();
  };
  form.querySelector<HTMLButtonElement>('[data-do=cancel]')!.onclick = () => {
    close();
    choice.skin = before;
    apply();
    tools.make.focus();
  };
  form.onsubmit = event => {
    event.preventDefault();
    if (!draft) return;
    preview();
    const made: Skin = { ...draft, id: editing ?? idFor(draft.name, [...catalog, ...mine].map(s => s.id)) };
    close();
    const message = `Saved ${made.name}. Copy link or Save file to share it.`;
    if (editing) {
      say(message);
      mine = mine.map(s => (s.id === editing ? made : s));
      saveMine();
      renderPatterns();
      choice.skin = made.id;
      apply();
      save();
    } else keep(made, message);
    tools.link.focus();
  };

  renderPatterns();
  // A shared link adds its skin once (the same skin again is only chosen) and leaves the address clean.
  const linked = fromLink(location.hash, [...catalog, ...mine].map(s => s.id));
  if (linked) {
    const same = (a: Skin, b: Skin) => JSON.stringify({ ...a, id: '' }) === JSON.stringify({ ...b, id: '' });
    const known = mine.find(s => same(s, linked));
    history.replaceState(null, '', location.pathname + location.search);
    const message = `${linked.name} came with the link. It is in your patterns now.`;
    if (known) {
      choice.skin = known.id;
      choice.color = null;
      showPatterns(true);
      say(message);
      save();
    } else keep(linked, message);
    open(false);   // (unfolded, so the person sees what came, without the keyboard)
    // On a small screen other panes sit above Customize: bring the new skin and its message into view.
    requestAnimationFrame(() => {
      status.scrollIntoView({ block: 'nearest' });
      // Prefer the swatch if a short pane cannot fit both. Leave a capacity warning in view.
      if (choice.skin === (known ?? linked).id) {
        grid.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest' });
      }
    });
  }
  apply();
  // Pictures decode before photo skins can paint.
  const pictures = mine.flatMap(s => (s.image ? [loadPhoto(s.image)] : []));
  if (pictures.length) void Promise.allSettled(pictures).then(() => { renderPatterns(); apply(); });
  return (model: Group, camera: Camera) => {
    paint = painter(model, profile.skinSlots.shell);
    // Follow the stage's quality: at low, the shell drops its costliest layers (see paint.ts).
    const follow = () => paint?.lite(canvas.dataset.quality === 'low');
    follow();
    new MutationObserver(follow).observe(canvas, { attributes: true, attributeFilter: ['data-quality'] });
    apply();
    // Leave the swatches visible instead of raising the keyboard on touchscreens.
    pickRobot(canvas, model, camera, pointer => open(pointer.pointerType === 'mouse'));
    canvas.dispatchEvent(new CustomEvent('mirror:model', { detail: { model, camera } }));
  };
}

import type { Camera, Group } from 'three';
import { profile } from '../profile.ts';
import { look } from './look.ts';
import { painter } from './paint.ts';
import { pickRobot } from './pick.ts';
import { maxName, nameOf, preferences } from './preferences.ts';
import { catalog, drawTile } from './tiles.ts';
import { colours, drawChip, finishes } from './finishes.ts';
import './panel.css';

export function customize(canvas: HTMLCanvasElement, openPanel: () => void, matchRing?: (color?: string) => void) {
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
    <div class="coats" role="group" aria-label="Robot finish"></div>
    <button type="button" class="finish-label more" aria-expanded="false" aria-controls="patterns">Pattern <span class="picked" id="picked-pattern"></span></button>
    <div class="finishes" id="patterns" role="group" aria-label="Robot pattern" hidden></div>
    <label class="match-ring"><input type="checkbox"> Match ring to colour</label>
    <small role="status">Saved here for the 3D robot only.</small>`;
  const input = panel.querySelector('input')!;
  const status = panel.querySelector<HTMLElement>('[role=status]')!;
  let raw = null;
  const unavailable = () => { status.textContent = 'Storage unavailable. Changes last until you reload.'; };
  try { raw = localStorage.getItem(key); } catch { unavailable(); }
  const choice = preferences(raw, catalog.map(s => s.id), profile.name, colours.map(c => c.id), finishes.map(f => f.id));
  const save = () => {
    try { localStorage.setItem(key, JSON.stringify(choice)); } catch { unavailable(); }
  };
  const open = (edit = true) => {
    openPanel();
    if (!edit) return;
    input.focus();
    input.select();
  };

  badge.onclick = () => open();
  badge.title = 'Customize your robot';
  badge.dir = 'auto';
  badge.textContent = input.value = choice.name;
  input.placeholder = profile.name;
  input.oninput = () => {
    badge.textContent = choice.name = nameOf(input.value, profile.name);
    save();
    look.changed(choice);
  };
  input.onblur = () => { input.value = choice.name; };
  input.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) input.blur(); };

  let paint: ReturnType<typeof painter> | undefined;
  const match = panel.querySelector<HTMLInputElement>('[type=checkbox]')!;
  match.parentElement!.hidden = !matchRing;
  match.checked = choice.match;
  match.onchange = () => {
    choice.match = match.checked;
    apply();
    save();
  };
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
  function apply() {
    const skin = catalog.find(s => s.id === choice.skin);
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
    const ring = colour?.hex ?? skin?.colors[1];
    match.disabled = !ring;
    matchRing?.(choice.match ? ring : undefined);
    if (!skin && !colour && !finish) paint?.();
    else paint?.({ canvas: skin && drawTile(skin), color: colour?.hex, finish: finish ?? skin ?? finishes[1] });
  }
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
    button.onclick = () => { pick(); apply(); save(); look.changed(choice); };
    group.append(button);
    pressed.set(key, button);
  }
  const reset = panel.querySelector<HTMLButtonElement>('.finish-label button')!;
  reset.onclick = () => { choice.skin = 'original'; choice.color = choice.finish = null; apply(); save(); look.changed(choice); };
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
    add(panel.querySelector('.coats')!, 'finish:' + f.id, f.name, chip(document.createElement('canvas'), f.id), () => { choice.finish = f.id; });
  }
  for (const skin of catalog) {
    const swatch = drawTile(skin, 96);
    swatch.className = 'finish-swatch';
    add(panel.querySelector('.finishes')!, skin.id, skin.name, swatch, () => { choice.skin = skin.id; choice.color = null; });
  }
  apply();
  look.attach({
    set(kept) {
      badge.textContent = choice.name = nameOf(kept.name, profile.name);
      if (document.activeElement !== input) input.value = choice.name;
      choice.skin = catalog.some(s => s.id === kept.skin) ? kept.skin : 'original';
      if (choice.skin !== 'original') { choice.color = null; showPatterns(true); }
      apply();
      save();
    },
    skins: () => catalog.map(s => ({ id: s.id, name: s.name, swatch: () => drawTile(s, 96) })),
  });
  return (model: Group, camera: Camera) => {
    paint = painter(model, profile.skinSlots.shell);
    apply();
    // Leave the swatches visible instead of raising the keyboard on touchscreens.
    pickRobot(canvas, model, camera, pointer => open(pointer.pointerType === 'mouse'));
    canvas.dispatchEvent(new CustomEvent('mirror:model', { detail: { model, camera } }));
  };
}

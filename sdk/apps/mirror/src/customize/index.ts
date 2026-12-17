import type { Camera, Group } from 'three';
import { profile } from '../profile.ts';
import { painter } from './paint.ts';
import { pickRobot } from './pick.ts';
import { maxName, nameOf, preferences } from './preferences.ts';
import { catalog, drawTile } from './tiles.ts';
import './panel.css';

export function customize(canvas: HTMLCanvasElement, openPanel: () => void, matchRing?: (color?: string) => void) {
  const key = 'mirror.customize.v1.' + profile.id;
  const panel = document.querySelector<HTMLElement>('#customize-body')!;
  const badge = document.querySelector<HTMLButtonElement>('#lamp-name')!;
  panel.innerHTML = `
    <label for="display-name">Display name</label>
    <input id="display-name" maxlength="${maxName}" autocomplete="off" dir="auto" aria-describedby="name-help">
    <small id="name-help">Your wake word stays the same.</small>
    <div class="finish-label">Skin <button type="button">Original</button></div>
    <div class="finishes" role="group" aria-label="Robot skin"></div>
    <label class="match-ring"><input type="checkbox"> Match ring to skin</label>
    <small role="status">Saved here for the 3D robot only.</small>`;
  const input = panel.querySelector('input')!;
  const status = panel.querySelector<HTMLElement>('[role=status]')!;
  const tiles = panel.querySelector('.finishes')!;
  let raw = null;
  const unavailable = () => { status.textContent = 'Storage unavailable. Changes last until you reload.'; };
  try { raw = localStorage.getItem(key); } catch { unavailable(); }
  const choice = preferences(raw, catalog.map(s => s.id), profile.name);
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
  };
  input.onblur = () => { input.value = choice.name; };
  input.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) input.blur(); };

  let paint: ReturnType<typeof painter> | undefined;
  const match = panel.querySelector<HTMLInputElement>('[type=checkbox]')!;
  match.parentElement!.hidden = !matchRing;
  match.checked = choice.match;
  function updateRing() {
    const skin = catalog.find(s => s.id === choice.skin);
    match.disabled = !skin;
    matchRing?.(choice.match ? skin?.colors[1] : undefined);
  }
  match.onchange = () => {
    choice.match = match.checked;
    updateRing();
    save();
  };
  const buttons = new Map<string, HTMLButtonElement>();
  function select(id: string) {
    const skin = catalog.find(s => s.id === id);
    choice.skin = id;
    for (const [item, button] of buttons) button.setAttribute('aria-pressed', String(item === id));
    updateRing();
    paint?.(skin && { ...skin, canvas: drawTile(skin) });
  }
  const reset = panel.querySelector('button')!;
  reset.onclick = () => { select('original'); save(); };
  buttons.set('original', reset);
  for (const skin of catalog) {
    const id = skin.id;
    const button = document.createElement('button');
    button.type = 'button';
    const swatch = drawTile(skin, 96);
    swatch.className = 'finish-swatch';
    button.append(swatch, skin.name);
    button.onclick = () => { select(id); save(); };
    tiles.append(button);
    buttons.set(id, button);
  }
  select(choice.skin);
  return (model: Group, camera: Camera) => {
    paint = painter(model, profile.skinSlots.shell);
    select(choice.skin);
    // Leave the swatches visible instead of raising the keyboard on touchscreens.
    pickRobot(canvas, model, camera, pointer => open(pointer.pointerType === 'mouse'));
    canvas.dispatchEvent(new CustomEvent('mirror:model', { detail: { model, camera } }));
  };
}

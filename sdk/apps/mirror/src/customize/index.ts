import type { Camera, Group } from 'three';
import { profile } from '../profile.ts';
import { painter } from './paint.ts';
import { pickRobot } from './pick.ts';
import { maxName, nameOf, preferences } from './preferences.ts';
import { catalog, drawTile } from './tiles.ts';
import './panel.css';

export function customize(canvas: HTMLCanvasElement, model: Group, camera: Camera, openPanel: () => void) {
  const key = 'mirror.customize.v1.' + profile.id;
  const panel = document.querySelector<HTMLElement>('#customize-body')!;
  const badge = document.querySelector<HTMLButtonElement>('#lamp-name')!;
  panel.innerHTML = `
    <label for="display-name">Display name</label>
    <input id="display-name" maxlength="${maxName}" autocomplete="off" dir="auto" aria-describedby="name-help">
    <small id="name-help">Shown here and in clips. Your wake word stays the same.</small>
    <div class="finish-label">Skin <span></span></div>
    <div class="finishes" role="group" aria-label="Robot skin"></div>
    <small role="status">Saved in this browser. Only the 3D robot changes.</small>`;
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
  const open = () => {
    openPanel();
    input.focus();
    input.select();
  };
  pickRobot(canvas, model, camera, open);
  badge.onclick = open;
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

  const paint = painter(model, profile.skinSlots.shell);
  const buttons = new Map<string, HTMLButtonElement>();
  function select(id: string) {
    const skin = catalog.find(s => s.id === id);
    choice.skin = id;
    panel.querySelector('.finish-label span')!.textContent = skin?.name ?? 'Original';
    for (const [item, button] of buttons) button.setAttribute('aria-pressed', String(item === id));
    paint(skin && { ...skin, canvas: drawTile(skin) });
  }
  for (const skin of [undefined, ...catalog]) {
    const id = skin?.id ?? 'original';
    const button = document.createElement('button');
    button.type = 'button';
    const swatch = skin ? drawTile(skin, 96) : document.createElement('div');
    swatch.className = 'finish-swatch';
    button.append(swatch, skin?.name ?? 'Original');
    button.onclick = () => { select(id); save(); };
    tiles.append(button);
    buttons.set(id, button);
  }
  select(choice.skin);
}

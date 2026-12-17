// Store only the layout, never topic data or media.
const key = 'mirror.layout.3';
const pane = (id: string) => document.getElementById('fold-' + id) as HTMLDetailsElement;
const columns = () => ['side','messages'].map(id => document.getElementById(id)!);
const panes = (column: Element) => Array.from(column.querySelectorAll<HTMLDetailsElement>(':scope > details'));
type Entry = { id: string; side: number; closed: boolean; folded: boolean };
let change = () => {};

function snapshot(): Entry[] {
  return columns().flatMap((column, side) => panes(column).map(section => ({
    id: section.id.slice(5), side, closed: section.hidden, folded: !section.open,
  })));
}

function persist() {
  try { localStorage.setItem(key, JSON.stringify(snapshot())); } catch { /* session only */ }
}

function save() {
  persist();
  change();
}

export function openPanel(name: string) {
  const section = pane(name);
  if (!section) return;
  document.body.classList.remove('clean');
  document.getElementById('panels')!.hidden = false;
  document.getElementById('panel-menu')!.hidePopover();
  section.hidden = false;
  section.open = true;
  save();
  section.querySelector('summary')!.focus({preventScroll:true});
  section.scrollIntoView({block:'nearest'});
}

export function mountPanels(sync: () => void, senses: readonly string[]) {
  // Detach unsupported panes before restoring layout or building the menu.
  for (const id of ['camera', 'sound', 'say', 'lamp', 'touch', 'feel']) {
    if (!senses.includes(id)) pane(id)?.remove();
  }
  const [left,right] = columns();
  const all = [...panes(left), ...panes(right)];
  const menu = document.getElementById('panel-menu')!;
  const items = new Map<HTMLDetailsElement, HTMLInputElement>();
  const defaults = snapshot();
  function restore(layout: Entry[]) {
    const entries = layout.filter(entry => all.includes(pane(entry.id)));
    // Place new panes next to their default neighbour without reordering saved ones.
    for (const [index, entry] of defaults.entries()) {
      if (entries.some(item => item.id === entry.id)) continue;
      const previous = defaults.slice(0,index).reverse().find(other => other.side === entry.side &&
        entries.some(item => item.id === other.id && item.side === entry.side));
      const after = previous ? entries.findIndex(item => item.id === previous.id) + 1 : 0;
      entries.splice(after, 0, entry);
    }
    for (const entry of entries) {
      const section = pane(entry.id);
      (entry.side === 1 ? right : left).append(section);
      section.open = !entry.folded;
      section.hidden = !!entry.closed;
    }
  }
  try {
    const current = localStorage.getItem(key);
    const previous = localStorage.getItem('mirror.layout.2');
    const saved: Entry[] = JSON.parse(current ?? previous ?? localStorage.getItem('mirror.layout.1') ?? '[]');
    // Replace the previous default arrangement once. Preserve deliberate moves and hides.
    const old = ['learn', 'camera', 'sound', 'lamp', 'customize', 'topics', 'publish'];
    const unchanged = saved.length === old.length && saved.every((e, i) =>
      e.id === old[i] && e.side === Number(i >= 3) && !e.closed && e.folded === (i >= 5));
    if (!current && unchanged) restore([]);
    else restore(current || previous ? saved : saved.filter(e => e.id !== 'learn' && e.id !== 'customize'));
  } catch { /* use defaults */ }
  // A reload can cancel the queued details toggle before it saves.
  window.addEventListener('pagehide', persist);
  const resetLayout = document.createElement('button');
  resetLayout.textContent = 'Reset layout';
  resetLayout.onclick = () => {
    restore(defaults.slice());
    document.body.classList.remove('clean');
    document.getElementById('panels')!.hidden = false;
    left.scrollTop = right.scrollTop = 0;
    save();
    menu.hidePopover();
  };
  menu.append(resetLayout);
  change = () => {
    for (const [section,input] of items) input.checked = !section.hidden;
    const visible = !document.getElementById('panels')!.hidden;
    const button = document.getElementById('inspect')!;
    button.setAttribute('aria-expanded',String(visible));
    button.querySelector('span')!.textContent = visible ? 'Hide all panes' : 'Show all panes';
    sync();
  };
  for (const section of all) {
    const title = section.querySelector('summary')!;
    const name = title.firstChild!.textContent!.trim();

    const label = document.createElement('label');
    const input = document.createElement('input');
    input.type = 'checkbox';
    label.className = 'pane-switch';
    label.append(name, input);
    menu.append(label);
    items.set(section,input);
    input.onchange = () => {
      if (input.checked) openPanel(section.id.slice(5));
      else { section.hidden = true; save(); }
    };
    section.ontoggle = save;
    title.title = 'Drag to rearrange · Alt + arrow keys to move';
    title.setAttribute('aria-keyshortcuts', 'Alt+ArrowUp Alt+ArrowDown Alt+ArrowLeft Alt+ArrowRight');
    title.onkeydown = event => {
      if (!event.altKey || event.ctrlKey || event.metaKey || !event.key.startsWith('Arrow')) return;
      event.preventDefault();
      const column = section.parentElement!;
      const visible = panes(column).filter(item => !item.hidden);
      const index = visible.indexOf(section);
      if (event.key === 'ArrowLeft' && column !== left) left.append(section);
      if (event.key === 'ArrowRight' && column !== right) right.append(section);
      if (event.key === 'ArrowUp') visible[index-1]?.before(section);
      if (event.key === 'ArrowDown') visible[index+1]?.after(section);
      const destination = section.parentElement!;
      const order = panes(destination).filter(item => !item.hidden);
      const side = destination === left ? 'left' : 'right';
      document.getElementById('pane-status')!.textContent =
        `${name}, ${side} column, ${order.indexOf(section)+1} of ${order.length}`;
      title.focus();
      save();
    };
    title.onpointerdown = down => {
      if (down.button || !down.isPrimary) return;
      const bounds = title.getBoundingClientRect();
      const ghost = document.createElement('div');
      ghost.className = 'drag-label';
      ghost.textContent = name;
      let target: HTMLElement | undefined;
      let before: Element | undefined;
      const reset = () => {
        title.onpointermove = title.onpointerup = title.onpointercancel = null;
        ghost.remove();
        section.classList.remove('moving');
        document.querySelector('.drop-before')?.classList.remove('drop-before');
        document.querySelector('.drop-end')?.classList.remove('drop-end');
      };
      title.setPointerCapture(down.pointerId);
      title.onpointercancel = reset;
      title.onpointermove = event => {
        if (!target && Math.hypot(event.clientX-down.clientX,event.clientY-down.clientY) < 6) return;
        section.classList.add('moving');
        if (!ghost.isConnected) document.body.append(ghost);
        ghost.style.cssText = `position:fixed;width:${bounds.width}px;left:${event.clientX-down.clientX+bounds.left}px;top:${event.clientY-down.clientY+bounds.top}px`;
        before?.classList.remove('drop-before');
        target?.classList.remove('drop-end');
        target = event.clientX < innerWidth / 2 ? left : right;
        before = panes(target).find(el => {
          const box = el.getBoundingClientRect();
          return !el.hidden && el !== section && event.clientY < box.top + box.height/2;
        });
        if (before) before.classList.add('drop-before');
        else target.classList.add('drop-end');
      };
      title.onpointerup = () => {
        reset();
        if (!target) return;
        const skip = (event: Event) => event.preventDefault();
        title.addEventListener('click',skip,{once:true});
        setTimeout(() => title.removeEventListener('click',skip),0);
        target.insertBefore(section,before ?? null);
        save();
      };
    };
  }
  change();
}

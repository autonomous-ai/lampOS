/** The robot's name and skin, between the Customize panel, which draws them, and whoever keeps them (`pai sim`, on
    disk). No imports: either side may come first. */
export type Look = { name: string; skin: string };
export type Skins = { id: string; name: string; swatch(): HTMLElement }[];
type Panel = { set(look: Look): void; skins(): Skins };

let panel: Panel | null = null, waiting: Look | null = null;
let listener: ((look: Look) => void) | null = null;

export const look = {
  attach(next: Panel) {
    panel = next;
    if (waiting) { next.set(waiting); waiting = null; }
  },
  set(value: Look) {
    if (panel) panel.set(value);
    else waiting = value;
  },
  skins: (): Skins => panel?.skins() ?? [],
  /** The person changed it in the panel. */
  changed(value: Look) { listener?.({ name: value.name, skin: value.skin }); },
  /** One keeper at a time: the last to ask. */
  onChange(keep: (look: Look) => void) { listener = keep; },
};

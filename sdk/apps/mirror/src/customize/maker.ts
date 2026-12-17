// Make your own skin, open one from a file (a skin's JSON or any photo) and share it as a file or a link.
// A link carries the skin in its #skin= part, which browsers never send to a server.
import { maxPhoto, readCatalog, type Skin } from './catalog.ts';

const hex = (n: number) => Math.round(n).toString(16).padStart(2, '0');

/** A lowercase id from a name, not one of `taken`. */
export function idFor(name: string, taken: readonly string[]) {
  const base = name.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32) || 'my-skin';
  let id = base;
  for (let n = 2; taken.includes(id) || id === 'original'; n++) id = `${base}-${n}`;
  return id;
}

/** A skin as the #skin= part of a link: its JSON in URL-safe base64. Photo skins travel as files instead. */
export function linkPart(skin: Skin) {
  const { image: _image, ...plain } = skin;
  const bytes = new TextEncoder().encode(JSON.stringify(plain));
  return '#skin=' + btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** The skin in a link's #skin= part, checked like any contribution, or undefined. */
export function fromLink(hash: string, taken: readonly string[]): Skin | undefined {
  const match = /^#skin=([A-Za-z0-9_-]{1,2000})$/.exec(hash);
  if (!match) return undefined;
  try {
    const text = atob(match[1].replace(/-/g, '+').replace(/_/g, '/'));
    const data = JSON.parse(new TextDecoder().decode(Uint8Array.from(text, ch => ch.charCodeAt(0))));
    return adopt(data, taken, false);
  } catch {
    return undefined;
  }
}

/** A skin from someone else, checked, with a fresh id if its id is taken here. */
export function adopt(data: unknown, taken: readonly string[], photos = true): Skin | undefined {
  if (!data || typeof data !== 'object') return undefined;
  const raw = data as Partial<Skin>;
  const id = typeof raw.id === 'string' && taken.includes(raw.id) ? idFor(raw.id, taken) : raw.id;
  return readCatalog([{ ...raw, id }], { photos, taken })[0];
}

/** Three to five colours that sum up a picture's pixels (r, g, b, a): its average first, then darkest to lightest. */
export function paletteOf(pixels: Uint8ClampedArray) {
  const all: number[][] = [];
  for (let i = 0; i < pixels.length; i += 4) if (pixels[i + 3] > 128) all.push([pixels[i], pixels[i + 1], pixels[i + 2]]);
  if (!all.length) return ['#808080', '#404040', '#c0c0c0'];
  const light = (p: number[]) => 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
  all.sort((a, b) => light(a) - light(b));
  const mean = (list: number[][]) => [0, 1, 2].map(k => list.reduce((sum, p) => sum + p[k], 0) / list.length);
  const colour = (p: number[]) => '#' + p.map(hex).join('');
  const out = [colour(mean(all))];
  for (let q = 0; q < 4; q++) out.push(colour(mean(all.slice(Math.floor(q * all.length / 4), Math.max(1, Math.floor((q + 1) * all.length / 4))))));
  return [...new Set(out)].length >= 3 ? out : [...out.slice(0, 1), '#404040', '#c0c0c0'];
}

/** A photo skin from a picture file: a small square JPEG of its middle, and colours from it. */
export async function photoSkin(file: File, taken: readonly string[]): Promise<Skin> {
  const bitmap = await createImageBitmap(file);
  const side = Math.min(bitmap.width, bitmap.height);
  const canvas = document.createElement('canvas');
  for (const [size, quality] of [[256, 0.85], [256, 0.7], [192, 0.7], [128, 0.7]] as const) {
    canvas.width = canvas.height = size;
    const c = canvas.getContext('2d')!;
    c.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, size, size);
    const image = canvas.toDataURL('image/jpeg', quality);
    if (image.length > maxPhoto) continue;
    const small = document.createElement('canvas');
    small.width = small.height = 24;
    small.getContext('2d')!.drawImage(canvas, 0, 0, 24, 24);
    const colors = paletteOf(small.getContext('2d')!.getImageData(0, 0, 24, 24).data);
    bitmap.close();
    const name = photoName(file.name);
    return { id: idFor(name, taken), name, pattern: 'photo', colors, roughness: 0.45, metalness: 0, seed: 1, image };
  }
  bitmap.close();
  throw new Error('That picture is too detailed to keep here.');
}

/** Save a skin as a .json file someone can open in their Customize, or add to the build's skins. */
export function download(skin: Skin) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(skin, null, 2) + '\n'], { type: 'application/json' }));
  const a = Object.assign(document.createElement('a'), { href: url, download: `${skin.id}.json` });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** A photo skin's name from its file's: "sunset_at-the.beach.jpg" is "Sunset at the beach"; a camera's own name
    ("IMG_2034.HEIC", "DSC01234", "PXL_20261217_101112") is "My photo". */
export function photoName(file: string) {
  const words = file.replace(/\.[^.]*$/, '').replace(/[_.-]+/g, ' ').replace(/\s+/g, ' ').trim();
  if (!words || /^(img|dscn?|dcim|pxl|photo|image|screenshot|whatsapp image) ?\d/i.test(words)) return 'My photo';
  return (words[0].toUpperCase() + words.slice(1)).slice(0, 24).trim();
}

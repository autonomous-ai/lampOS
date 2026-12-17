export const patterns = ['chips', 'brushed', 'grain', 'veins', 'stripes', 'pixel', 'spray', 'stars', 'foil', 'petals', 'waves', 'weave'] as const;
export type Skin = {
  id: string; name: string; pattern: typeof patterns[number] | 'photo';
  colors: string[]; roughness: number; metalness: number; seed: number;
  /** A photo skin's picture, a small JPEG (only in skins made in this browser or shared as a file). */
  image?: string;
};

const fraction = (n: unknown) => typeof n === 'number' && n >= 0 && n <= 1;
export const maxPhoto = 90_000;
const photo = (v: unknown) => typeof v === 'string' && v.length <= maxPhoto && /^data:image\/jpeg;base64,[A-Za-z0-9+/]+=*$/.test(v);

/** Ignore malformed or duplicate contributions without breaking the robot view. Each skin comes back as a clean copy
    of the known fields only. Photo skins are accepted only where asked (a person's own file, never the build). */
export function readCatalog(files: unknown[], { photos = false, taken = [] as readonly string[] } = {}): Skin[] {
  const ids = new Set(['original', ...taken]);
  const out: Skin[] = [];
  for (const file of files) {
    const s = file as Partial<Skin> | null;
    const pictured = photos && s?.pattern === 'photo' && photo(s.image);
    if (typeof s?.id !== 'string' || !/^[a-z0-9-]{1,40}$/.test(s.id) || ids.has(s.id) ||
        typeof s.name !== 'string' || !s.name.trim() || s.name.length > 24 ||
        !(pictured || patterns.includes(s.pattern as typeof patterns[number])) || (!pictured && s.image !== undefined) ||
        !Number.isSafeInteger(s.seed) || !fraction(s.roughness) || !fraction(s.metalness) ||
        !Array.isArray(s.colors) || s.colors.length < 3 || s.colors.length > 8 ||
        !s.colors.every(v => typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v))) continue;
    ids.add(s.id);
    const { id, name, pattern, colors, roughness, metalness, seed, image } = s as Skin;
    out.push({ id, name, pattern, colors: [...colors], roughness, metalness, seed, ...(pictured ? { image } : {}) });
  }
  return out;
}

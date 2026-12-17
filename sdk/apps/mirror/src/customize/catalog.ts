const patterns = ['chips', 'brushed', 'grain', 'veins', 'stripes', 'pixel', 'spray', 'stars', 'foil', 'petals', 'waves', 'weave'] as const;
export type Skin = {
  id: string; name: string; pattern: typeof patterns[number];
  colors: string[]; roughness: number; metalness: number; seed: number;
};

const fraction = (n: unknown) => typeof n === 'number' && n >= 0 && n <= 1;

/** Ignore malformed or duplicate contributions without breaking the robot view. */
export function readCatalog(files: unknown[]): Skin[] {
  const ids = new Set(['original']);
  return files.filter((file): file is Skin => {
    const s = file as Partial<Skin> | null;
    if (typeof s?.id !== 'string' || !/^[a-z0-9-]+$/.test(s.id) || ids.has(s.id) ||
        typeof s.name !== 'string' || !s.name.trim() || s.name.length > 24 ||
        !s.pattern || !patterns.includes(s.pattern) || !Number.isSafeInteger(s.seed) ||
        !fraction(s.roughness) || !fraction(s.metalness) ||
        !Array.isArray(s.colors) || s.colors.length < 3 || s.colors.length > 8 ||
        !s.colors.every(v => typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v))) return false;
    ids.add(s.id);
    return true;
  });
}

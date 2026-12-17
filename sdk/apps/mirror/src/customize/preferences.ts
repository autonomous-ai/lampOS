export const maxName = 28;

export function nameOf(value: unknown, defaultName: string) {
  if (typeof value !== 'string') return defaultName;
  return value.replace(/[\u0000-\u001f\u007f-\u009f‪-‮⁦-⁩]/g, '')
    .slice(0, maxName).replace(/[\ud800-\udbff]$/, '').trim() || defaultName;
}

/** A pattern skin or a plain colour (never both), a finish for either, and a ring colour. Unknown ids fall back to the factory look. */
export function preferences(raw: string | null, ids: string[], defaultName: string, colours: string[] = [], finishes: string[] = [], rings: string[] = []) {
  let data;
  try { data = JSON.parse(raw ?? '{}'); } catch { /* Ignore damaged local settings. */ }
  const color = colours.includes(data?.color) ? data.color as string : null;
  return {
    name: nameOf(data?.name, defaultName),
    // (Version 1 kept a "match ring" checkbox; it becomes the Match ring.)
    ring: rings.includes(data?.ring) ? data.ring as string : data?.match === true && rings.includes('match') ? 'match' : 'live',
    skin: !color && ids.includes(data?.skin) ? data.skin as string : 'original',
    color, finish: finishes.includes(data?.finish) ? data.finish as string : null,
  };
}

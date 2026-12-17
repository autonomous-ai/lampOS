export const maxName = 28;

export function nameOf(value: unknown, defaultName: string) {
  if (typeof value !== 'string') return defaultName;
  return value.replace(/[\u0000-\u001f\u007f-\u009f‪-‮⁦-⁩]/g, '')
    .slice(0, maxName).replace(/[\ud800-\udbff]$/, '').trim() || defaultName;
}

/** A pattern skin or a plain colour (never both), and a finish for either. Unknown ids fall back to the factory look. */
export function preferences(raw: string | null, ids: string[], defaultName: string, colours: string[] = [], finishes: string[] = []) {
  let data;
  try { data = JSON.parse(raw ?? '{}'); } catch { /* Ignore damaged local settings. */ }
  const color = colours.includes(data?.color) ? data.color as string : null;
  return {
    match: data?.match === true, name: nameOf(data?.name, defaultName),
    skin: !color && ids.includes(data?.skin) ? data.skin as string : 'original',
    color, finish: finishes.includes(data?.finish) ? data.finish as string : null,
  };
}

import { profile } from '../profile.ts';

export const key = 'mirror.customize.v1.' + profile.id;
export const defaultName = profile.name;
export const maxName = 28;

export function nameOf(value: unknown) {
  if (typeof value !== 'string') return defaultName;
  return value.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g, '')
    .slice(0, maxName).replace(/[\ud800-\udbff]$/, '').trim() || defaultName;
}

export function preferences(raw: string | null, ids: string[]) {
  let data;
  try { data = JSON.parse(raw ?? '{}'); } catch { /* Ignore damaged local settings. */ }
  return { name: nameOf(data?.name), skin: ids.includes(data?.skin) ? data.skin as string : 'original' };
}

// Which pairing `lampos/ros` connects with: a kit program names a lamp by its host (`connect('lamp-xxxx.local')` or `LAMP=lamp-xxxx.local`);
// ours are paired by id. (The Python port's `lampos.ros.door.choose`.)

// The pairing to use, and the address to dial instead of its kept one (or null): `[pairing, address]`.
//
// `lamp` is a pairing's id, else a pairing's kept host (with or without `:port`), else (with exactly one pairing) an address for that one: the
// pin still says it is that lamp. With nothing named (no `lamp`, no `host`), `LAMP` names it the same way, else the only pairing. A pairing
// of null says nobody here is paired for that name.
export function choose(keyring, lamp = null, host = null) {
  const pairings = keyring.pairings();
  let name = lamp ?? null;
  if (host === null && name === null) name = (process.env.LAMP ?? '').trim() || null;
  if (name !== null) {
    if (Object.hasOwn(pairings, name)) return [pairings[name], host];
    const bare = (name.match(/:/g) ?? []).length === 1 ? name.slice(0, name.lastIndexOf(':')) : name;
    const all = Object.values(pairings);
    const kept = all.find((each) => each.host === name || each.host === bare);
    if (kept) return [kept, host];
    if (all.length === 1) return [all[0], host ?? name];
    return [null, host];
  }
  return [keyring.pairing(null), host];
}

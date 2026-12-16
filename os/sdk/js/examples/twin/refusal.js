// A refusal said once per kind, then as "x N": a lamp that refuses every step of a drag the same way (a lease it ended: `lease_lost`) was a
// flood of lines, several a second. The first is said at once; the repeats are counted and said again as ONE line ("... x 5", `again`: the page
// replaces its newest line) at most every `every` ms; after `forget` ms of quiet the same refusal is news again.
export function createRefusals(tell, { now = () => Date.now(), every = 2_000, forget = 60_000 } = {}) {
  const seen = new Map();
  return (text) => {
    const at = now();
    const was = seen.get(text);
    if (!was || at - was.at > forget) { seen.set(text, { n: 1, at, shown: at }); tell({ type: 'said', text }); return; }
    was.n += 1;
    was.at = at;
    if (at - was.shown >= every) { was.shown = at; tell({ type: 'said', text: `${text} x ${was.n}`, again: true }); }
  };
}

// After the lamp says the lease is gone, no new lease is asked for by a drag's own steps for `quiet` ms; the person's next action (a slider let
// go: `final`) asks again.
export const LEASE_GONE = new Set(['lease_lost', 'no_lease']);
export const leaseQuiet = ({ goneAt, final, at, quiet = 5_000 }) => Boolean(goneAt) && !final && at - goneAt < quiet;

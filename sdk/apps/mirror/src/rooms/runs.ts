// Rooms that react to a moment clear what it showed when the simulator starts another run.
// The simulator's sim/stage carries the run number. The first one a room sees only says which
// run is on, because the room may open in the middle of it.

/** Returns a function that takes each sim/stage message and answers whether a new run began. */
export function runWatcher() {
  let last: unknown;
  let seen = false;
  return (stage: unknown): boolean => {
    const run = (stage as { run?: unknown } | null)?.run;
    if (!seen) {
      seen = true;
      last = run;
      return false;
    }
    if (run === last) return false;
    last = run;
    return true;
  };
}

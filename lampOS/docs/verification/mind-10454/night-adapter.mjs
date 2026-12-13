import assert from 'node:assert/strict';
import { normalize } from './adapter.mjs';

// A startup diagnostic can precede every block in a segment. Keep its time
// for continuity review, but never treat it as an answer or a route receipt.
export function nightAdapter(raw, arm, blocks) {
  const sessionLost = [];
  const posts = [];
  const interrupted = [];
  for (const line of raw.split('\n')) {
    if (!line.trim()) continue;
    const x = JSON.parse(line);
    if (x.reason === 'session_lost') {
      assert(arm === 'claude' && Object.keys(x).length === 2);
      assert(Number.isFinite(x.time) && x.time >= 1e9 && x.time < 1e10);
      sessionLost.push(x.time * 1000);
    } else if (x.status === 499) {
      // Only the pre-output interruption shape observed in c7677748052.
      assert(arm === 'claude' && x.engine === arm && x.chat === true);
      assert(Number.isFinite(x.time) && x.time >= 1e9 && x.time < 1e10);
      assert(x.chars === 0 && x.first_ms === null && Number.isFinite(x.interrupt_ms) && x.interrupt_ms > 0);
      for (const key of ['calls', 'kind', 'reason']) assert(!Object.hasOwn(x, key));
      assert(x.resume === undefined || typeof x.resume === 'boolean');
      assert(x.done_ms === undefined || (Number.isFinite(x.done_ms) && x.done_ms >= 0));
      assert(x.tools === undefined || (Number.isSafeInteger(x.tools) && x.tools >= 0));
      interrupted.push({
        at: x.time * 1000, arm, status: 499, first_ms: null, tool: false,
        resume: x.resume ?? false, interrupt_ms: x.interrupt_ms,
      });
    } else {
      posts.push(line);
    }
  }
  return {
    posts: normalize(posts.join('\n'), arm).concat(interrupted).sort((a, b) => a.at - b.at).filter((x) =>
      blocks.some((b) => x.at >= b.start_ms && x.at < b.end_ms),
    ),
    sessionLost,
  };
}

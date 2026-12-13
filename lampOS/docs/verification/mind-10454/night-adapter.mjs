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
      // A 499 can precede output or interrupt an open text stream. Neither proves delivery.
      assert(arm === 'claude' && x.engine === arm && x.chat === true);
      assert(Number.isFinite(x.time) && x.time >= 1e9 && x.time < 1e10);
      assert(Number.isFinite(x.interrupt_ms) && x.interrupt_ms > 0);
      if (x.chars === 0) assert(x.first_ms === null);
      else {
        assert(Number.isSafeInteger(x.chars) && x.chars > 0);
        assert(Number.isFinite(x.first_ms) && x.first_ms >= 0);
        assert(Number.isFinite(x.done_ms) && x.first_ms <= x.done_ms);
      }
      for (const key of ['calls', 'kind', 'reason']) assert(!Object.hasOwn(x, key));
      assert(x.resume === undefined || typeof x.resume === 'boolean');
      assert(x.done_ms === undefined || (Number.isFinite(x.done_ms) && x.done_ms >= 0));
      assert(x.tools === undefined || (Number.isSafeInteger(x.tools) && x.tools >= 0));
      interrupted.push({
        at: x.time * 1000, arm, status: 499, first_ms: x.first_ms, tool: false,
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

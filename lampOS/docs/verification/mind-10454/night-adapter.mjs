import assert from 'node:assert/strict';
import { normalize } from './adapter.mjs';

// A startup diagnostic can precede every block in a segment. Keep its time
// for continuity review, but never treat it as an answer or a route receipt.
export function nightAdapter(raw, arm, blocks) {
  const sessionLost = [];
  const posts = [];
  for (const line of raw.split('\n')) {
    if (!line.trim()) continue;
    const x = JSON.parse(line);
    if (x.reason === 'session_lost') {
      assert(arm === 'claude' && Object.keys(x).length === 2);
      assert(Number.isFinite(x.time) && x.time >= 1e9 && x.time < 1e10);
      sessionLost.push(x.time * 1000);
    } else {
      posts.push(line);
    }
  }
  return {
    posts: normalize(posts.join('\n'), arm).filter((x) =>
      blocks.some((b) => x.at >= b.start_ms && x.at < b.end_ms),
    ),
    sessionLost,
  };
}

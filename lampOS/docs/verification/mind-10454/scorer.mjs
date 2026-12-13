// Materialize the reviewed #9658 readers outside the checkout. Never run the holder.
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const source = 'd9bed9571c9967b63fbff33086333657d5819569';
const follow = 'followups-reply-9658';
const acoustic = 'friday-acoustic-pairs-9658';
export function prepare(dir) {
  const root = join(dir, 'readers');
  mkdirSync(root, { mode: 0o700 });
  for (const [folder, files] of [
    [follow, ['reply_time', 'last_voiced']],
    [acoustic, ['event_playout', 'event_questions', 'whole_answer']],
  ]) {
    mkdirSync(join(root, folder));
    for (const file of files) {
      const name = folder + '/' + file + '.py';
      const content = execFileSync('git', ['show', source + ':lampOS/docs/verification/' + name], {
        cwd: fileURLToPath(new URL('.', import.meta.url)),
        stdio: ['ignore', 'pipe', 'ignore'],
      });
      writeFileSync(join(root, name), content, { flag: 'wx' });
    }
  }
  return (name, ...args) =>
    execFileSync('python3.12', ['-IB', join(root, follow, name + '.py'), ...args], {
      encoding: 'utf8',
      timeout: 45000,
      stdio: ['ignore', 'pipe', 'ignore'],
    });
}

export function stats(values) {
  const v = values.filter(Number.isFinite).sort((a, b) => a - b);
  const n = v.length;
  return {
    n,
    median_ms: n ? (v[(n - 1) >> 1] + v[n >> 1]) / 2 : null,
    p90_ms: n ? v[Math.ceil(n * 0.9) - 1] : null,
  };
}

export function score(dir, reader, plays, stages, prejoined = false) {
  assert(plays.length);
  const ep = join(dir, 'endpoints.tsv');
  const st = join(dir, 'stages.jsonl');
  const lines = ['n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp'];
  for (const [i, p] of plays.entries()) {
    assert(/^[A-Za-z0-9_-]+$/.test(p.id) && Number.isSafeInteger(p.last) && p.last > 0);
    assert([p.start, p.end].every((t) => /^\d{10}(\.\d{1,9})?$/.test(t)));
    assert(+p.end > +p.start && (!i || +plays[i - 1].end < +p.start));
    lines.push([i + 1, p.id, p.last, p.start, p.end].join('\t'));
  }
  writeFileSync(ep, lines.join('\n') + '\n', { flag: 'wx' });
  writeFileSync(st, stages.map((a) => JSON.stringify({ a })).join('\n') + '\n', { flag: 'wx' });
  const result = JSON.parse(reader('reply_time', dir, ep, st));
  assert(result.measure.endsWith('(from answer_stages)') && result.rows.length === plays.length);
  return result.rows.map((r, i) => {
    const p = plays[i];
    assert(r.play === i + 1 && r.clip === p.id);
    const matched = stages.filter(
      (a) =>
        a.turn === r.request &&
        Number.isFinite(a.decided_at_us) &&
        (prejoined
          ? p.target_request === r.request
          : Math.abs(a.decided_at_us - r.verdict_at_us) <= 2000),
    );
    if (prejoined && r.last_voiced_to_answer_start_ms != null) assert(matched.length === 1);
    const a = matched.length === 1 ? matched[0] : {};
    const diff =
      Number.isFinite(a.chat_first_ms) && Number.isFinite(a.words_ms)
        ? a.chat_first_ms - a.words_ms
        : null;
    return {
      block: p.block,
      id: p.id,
      basis: r.basis,
      request: r.request ?? null,
      answer_ms: r.last_voiced_to_answer_start_ms ?? null,
      sound_ms: r.last_voiced_to_first_sound_ms ?? null,
      cue: r.cued ?? null,
      chat_first_ms: a.chat_first_ms ?? null,
      words_to_chat_ms: diff,
    };
  });
}

export function stagesOf(raw) {
  const stages = [];
  for (const line of raw.split('\n').filter(Boolean)) {
    const row = JSON.parse(line);
    const a = row.a ?? (row.kind === 'answer_stages' ? row : null);
    if (!a) continue;
    const clean = {};
    for (const key of [
      'turn',
      'decided_at_us',
      'words_ms',
      'chat_first_ms',
      'cue_ms',
      'first_answer_audio_ms',
    ]) {
      if (a[key] != null) {
        assert(Number.isSafeInteger(a[key]) && a[key] >= 0);
        clean[key] = a[key];
      }
    }
    // A cancelled or superseded line can lack a decision stamp. Leave it
    // unmatched without throwing away other turns from this window.
    if (!('turn' in clean && 'decided_at_us' in clean)) continue;
    stages.push(clean);
  }
  return stages;
}

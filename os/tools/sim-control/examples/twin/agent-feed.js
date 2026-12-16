// What a program asked of the lamp, from the lamp's own journal line (lamp-control's `journal.rs`): the computer's id, its
// paired name as the lamp writes it (a plain word, else "a name the door doesn't write"), the op and the lamp's answer.
// The page shows it as a caption beside the lamp, so a team sees its agent (an OpenClaw, a script, lamp-mcp) move the lamp.
// Only ACTIONS are shown: reads, subscriptions and lease renewals are noise, and the viewer's own panel is marked `own`
// (its calls are the page's, not an agent's). A line holds no spoken words (a `say` is its length and a tag), so nothing a
// person said goes on the page. Pure: no I/O, no clock.

// Ops that are not something done to the lamp.
const QUIET = new Set(['get', 'subscribe', 'unsubscribe', 'hello', 'pair', 'lease.renew', 'sound.list', 'skill.list', 'app.list',
  'notes.get', 'notes.list', 'service.read', 'camera.snapshot', 'camera.stream', 'microphone.stream', 'speaker.stream']);
// `lamp-control: c_ID (name): op (fields): TAIL`; the TAIL is how the lamp answered (session.rs `answered`, `journal_answer`):
//   `ok, to the ring, 0.2 ms`           answered at once, ok
//   `refused: no_grant`                 answered at once, refused with its code
//   `handed to the skill helper`        taken, the answer comes later (listen.set, turn.end, service.write ...)
//   `handed to the body, closing`
//   and later, as its own line without the fields:  `lamp-control: c_ID (name): op: answered ok` / `answered refused: CODE`
const LINE = /^(?:pai|lamp)-control: (c_[0-9a-f]+)(?: \(([^)]*)\))?: ([a-z][a-z.]*)(?: \((.*?)\))?: (.+)$/;

/** The tail of a line as `{ phase, ok, why }`, or null when it is none of the lamp's answers. */
function outcomeOf(tail) {
  let m = /^ok(?:[,:]\s*.*)?$/.exec(tail);
  if (m) return { phase: 'done', ok: true };
  m = /^refused(?::\s*([a-z_]+))?(?:,.*)?$/.exec(tail);
  if (m) return { phase: 'done', ok: false, why: m[1] };
  m = /^failed(?:[,:]\s*(.*))?$/.exec(tail);
  if (m) return { phase: 'done', ok: false, why: m[1] || 'failed' };
  if (/^handed to /.test(tail)) return { phase: 'handed', ok: true };
  m = /^answered (ok|refused(?::\s*([a-z_]+))?)\b/.exec(tail);
  if (m) return m[1] === 'ok' ? { phase: 'answered', ok: true } : { phase: 'answered', ok: false, why: m[2] };
  return null;
}

export const WITHHELD = "a name the door doesn't write";

/** The caption for one journal line, or null when the line is not an action. `viewerId` is the page's own computer. */
export function parseJournalLine(line, viewerId = null) {
  const m = LINE.exec(String(line).trim());
  if (!m) return null;
  const [, client, name, op, fields, tail] = m;
  if (QUIET.has(op)) return null;
  // The line that ends a run of the same command in a second ("ok, to the ring, again 3 times", journal.rs `repeated`) counts the
  // action already captioned: it is not another one.
  if (/, again (?:once|\d+ times)$/.test(tail.trim())) return null;
  const outcome = outcomeOf(tail.trim());
  if (!outcome) return null;
  const { phase, ok, why } = outcome;
  return {
    client,
    name: name && name !== WITHHELD ? name : undefined,
    op,
    fields: fields ?? '',
    ok,
    ...(phase !== 'done' ? { phase } : {}),
    ...(why ? { why } : {}),
    own: client === viewerId,
  };
}

/** The words for a caption: `openclaw asked: gesture nod`, or `c_ab12: light (warm, level 3)` when the name is withheld. */
export function captionOf(entry) {
  // A program paired as `openclaw` (the plain word the lamp writes) is shown as OpenClaw: the hackathon's one brain.
  const who = /openclaw/i.test(entry.name ?? '') ? 'OpenClaw' : (entry.name ?? entry.client);
  const what = entry.fields ? `${entry.op} (${entry.fields})` : entry.op;
  if (!entry.ok) return `${who}: ${what}, refused${entry.why ? ` (${entry.why})` : ''}`;
  return entry.phase === 'answered' ? `${who}: ${what}, done` : `${who}: ${what}`;
}

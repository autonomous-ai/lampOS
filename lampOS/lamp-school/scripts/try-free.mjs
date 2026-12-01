// The free AI's whole way, tried with the real Claude Code and no key: a stand-in on this computer for the lamp
// project's relay to DeepSeek (server/ais.ts RELAY) that speaks Anthropic's Messages API (a stream), asked through the
// backend's own way to it (server/llm.ts) by a real turn. The stand-in is no model: asked first, it calls the lamp's
// try_move tool with one nod; given the tool's answer, it says a line. So this shows that Claude Code, pointed at the
// backend by its environment, reaches what the backend asks through it, that the tools still work on such a turn, and
// what was sent on (the backend's key as a bearer, the backend's model).
//   node scripts/try-free.mjs
//   node scripts/try-free.mjs --refuse=401      the stand-in takes no key: what the person is then told, and how soon
//   node scripts/try-free.mjs --refuse=429      the stand-in's limit for the day is reached: the same
// With a relay key in data/deepseek.key, a real chat on DeepSeek is: node server/index.ts, then
// node scripts/try-agent.mjs --ai=deepseek "..."
import { createServer } from 'node:http';
import { serve } from '../server/index.ts';

const seen = [];
const refuse = Number(process.argv.find((one) => one.startsWith('--refuse='))?.slice(9)) || 0;
const sse = (response, events) => {
  response.writeHead(200, { 'content-type': 'text/event-stream' });
  for (const event of events) response.write(`event: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`);
  response.end();
};
const message = (model) => ({ type: 'message_start', message: { id: `msg_${seen.length}`, type: 'message', role: 'assistant', model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 10, output_tokens: 1 } } });
const over = (why) => [{ type: 'message_delta', delta: { stop_reason: why, stop_sequence: null }, usage: { output_tokens: 12 } }, { type: 'message_stop' }];
const standIn = createServer((request, response) => {
  let raw = '';
  request.on('data', (piece) => { raw += piece; });
  request.on('end', () => {
    const body = JSON.parse(raw || '{}');
    const last = body.messages?.[body.messages.length - 1];
    const answered = Array.isArray(last?.content) && last.content.some((block) => block.type === 'tool_result');
    const tool = (body.tools || []).find((one) => /try_move$/.test(one.name));
    seen.push({ auth: request.headers.authorization, key: request.headers['x-api-key'], model: body.model, stream: Boolean(body.stream), tools: (body.tools || []).map((one) => one.name), answered });
    if (refuse) { response.writeHead(refuse, { 'content-type': 'text/plain' }); response.end('no'); return; }
    if (!body.stream) {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end(JSON.stringify({ id: 'msg_plain', type: 'message', role: 'assistant', model: body.model, content: [{ type: 'text', text: 'Lamp' }], stop_reason: 'end_turn', stop_sequence: null, usage: { input_tokens: 5, output_tokens: 1 } }));
      return;
    }
    if (tool && !answered) {
      sse(response, [message(body.model),
        { type: 'content_block_start', index: 0, content_block: { type: 'tool_use', id: 'toolu_stand_in_1', name: tool.name, input: {} } },
        { type: 'content_block_delta', index: 0, delta: { type: 'input_json_delta', partial_json: JSON.stringify({ parts: [{ clip: 'nod' }], light: [{ color: '#7ad7ff', effect: 'breathing' }] }) } },
        { type: 'content_block_stop', index: 0 }, ...over('tool_use')]);
      return;
    }
    sse(response, [message(body.model),
      { type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } },
      { type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: tool ? 'One small nod, from the stand-in. Bigger?' : 'I have no tools on this turn.' } },
      { type: 'content_block_stop', index: 0 }, ...over('end_turn')]);
  });
});
await new Promise((done) => standIn.listen(0, '127.0.0.1', done));
const backend = await serve({ port: 0, deepseek: { key: 'the-stand-ins-key', url: `http://127.0.0.1:${standIn.address().port}`, model: 'deepseek-stand-in' } });
const at = `http://127.0.0.1:${backend.port}`;
const health = await fetch(`${at}/api/health`).then((r) => r.json());
console.log(`offered: ${health.ais.map((one) => `${one.name} (${one.note})`).join(', ')}; usual: ${health.ai}`);
const chat = await fetch(`${at}/api/chats`, { method: 'POST' }).then((r) => r.json());
const began = performance.now();
const response = await fetch(`${at}/api/chats/${chat.id}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text: 'nod once', ai: 'deepseek' }) });
const events = (await response.text()).split('\n\n').filter((block) => block.startsWith('data: ')).map((block) => JSON.parse(block.slice(6)));
for (const event of events) {
  console.log(`  ${event.type}${event.type === 'attempt' ? ` ${event.n}: ${event.report.seconds} s, light ${event.motion.light.map((key) => `${key.effect} ${key.color}`).join(', ')}` : ''}${event.text ? `: ${event.text}` : ''}${event.what ? `: ${event.what}` : ''}${event.message ? `: ${event.message}` : ''}`);
}
console.log(`the turn took ${((performance.now() - began) / 1000).toFixed(1)} s; the stand-in was asked ${seen.length} time(s):`);
for (const one of seen) console.log(`  ${one.auth}${one.key ? `, x-api-key ${one.key}` : ''}, model ${one.model}, ${one.stream ? 'stream' : 'whole'}, ${one.tools.length} tool(s)${one.answered ? ', with the tool\'s answer' : ''}`);
const sentRight = seen.every((one) => one.auth === 'Bearer the-stand-ins-key' && !one.key && one.model === 'deepseek-stand-in');
const said = events.find((event) => event.type === 'error')?.message || '';
const ok = refuse
  ? sentRight && !events.some((event) => event.type === 'attempt') && /^The free AI (has no key that works|has reached its limit for today)/.test(said)
  : sentRight && events.some((event) => event.type === 'attempt') && events.some((event) => event.type === 'text');
console.log(ok ? (refuse ? `PASS: the person is told in plain words: ${said}` : 'PASS: a real Claude Code turn went through to the stand-in, tried a move and spoke.') : 'FAIL');
await backend.close();
standIn.closeAllConnections();
standIn.close();
process.exit(ok ? 0 : 1);

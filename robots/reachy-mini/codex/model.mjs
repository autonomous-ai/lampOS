// Offline Responses fixture. Return a different word from anything in the ask.
import { createServer } from 'node:http';
import { writeFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';

assert.notEqual(process.getuid(), 0);
createServer(async (req, res) => {
  assert.equal(req.method, 'POST');
  assert.equal(req.url, '/v1/deepseek/responses');
  let raw = '';
  for await (const chunk of req) raw += chunk;
  const body = JSON.parse(raw);
  assert.ok(JSON.stringify(body.input).includes('Reachy check 5617'));
  assert.ok(raw.includes('Test Mini') && raw.includes('/etc/lampOS/robot.toml'));
  const item = {type:'message', id:'msg_1', role:'assistant', status:'completed',
    content:[{type:'output_text', text:'REACHY_OK_9284', annotations:[]}]};
  const events = [
    {type:'response.created', response:{id:'resp_1', status:'in_progress'}},
    {type:'response.output_item.done', output_index:0, item},
    {type:'response.completed', response:{id:'resp_1', status:'completed', output:[item],
      usage:{input_tokens:100, output_tokens:6, total_tokens:106}}},
  ];
  res.writeHead(200, {'Content-Type':'text/event-stream'});
  for (const event of events) res.write('data: ' + JSON.stringify(event) + '\n\n');
  res.end('data: [DONE]\n\n');
}).listen(7741, '127.0.0.1', () => writeFileSync('/tmp/model-ready', 'yes'));

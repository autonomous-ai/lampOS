// How fast the bus layer is on this lamp: connect, the first message of a subscribe, the steady rate, a service call's round trip, a publish read back on
// a second connection; each min / median / max over N runs, with its boundaries printed under the table (src/ros/latency.js). Needs the `bus` grant.
// Silent: its calls are body/gaze and light/request. Say a word on the lamp only with --speak.
//
//   node examples/ros-latency.js [--lamp ID_OR_ADDRESS] [--runs 20] [--seconds 5] [--rate-runs 3] [--speak] [--json]
import { parseArgs } from 'node:util';
import { format, measure } from 'lampos/ros/latency';

const { values } = parseArgs({ options: { lamp: { type: 'string' }, runs: { type: 'string' }, seconds: { type: 'string' }, 'rate-runs': { type: 'string' }, speak: { type: 'boolean' }, json: { type: 'boolean' } } });
const number = (text, fallback) => (text === undefined ? fallback : Number(text));
const result = await measure({
  lamp: values.lamp,
  runs: number(values.runs, 20),
  seconds: number(values.seconds, 5),
  rateRuns: number(values['rate-runs'], 3),
  speak: Boolean(values.speak),
  progress: (step) => { if (!values.json) process.stderr.write(`... ${step}\n`); },
});
console.log(values.json ? JSON.stringify(result) : format(result));

// The ops and events of control.schema.json that no entry of controls.js names yet, ONE list, each with its reason.
// test/controls-cover.test.js fails for any op or event that is in neither the entries nor here, and for a line here
// whose op or event an entry now names (delete the line when the row is written). Reasons: 'row not written yet'
// (the SDK has the method), 'SDK internal' (the client does it itself), or what keeps a row from being made.
const YET = 'row not written yet';
export const COVERAGE_EXCEPTIONS = [
  { kind: 'op', name: 'pair', reason: 'SDK internal: Lamp.pair runs it once, before any row' },
  { kind: 'op', name: 'hello', reason: 'SDK internal: Lamp.connect sends it; its answer is lamp.language and the grants' },
  { kind: 'op', name: 'subscribe', reason: 'SDK internal: lamp.on() sends it for the event log' },
  { kind: 'op', name: 'unsubscribe', reason: 'SDK internal: lamp.off() sends it' },
  { kind: 'op', name: 'lease.renew', reason: `${YET} (a Lease renews itself inside withLease; no row asks for it alone)` },
  { kind: 'op', name: 'think.fast', reason: `${YET} (a question to the lamp's model; the twin has no model to ask)` },
  { kind: 'op', name: 'ros', reason: 'not a control: it switches the connection to the ROS-style session (docs/ros-door.md), after which the twin could send no door op' },
  { kind: 'op', name: 'pose', reason: `${YET} (lamp.pose takes a JPEG of the program's own; the virtual lamp has no NPU)` },
  { kind: 'op', name: 'service.read', reason: 'the virtual lamp has no service to read (needs a <service>-read grant and lamp-services)' },
  { kind: 'op', name: 'service.write', reason: 'the virtual lamp has no service to write (needs a <service>-write grant and lamp-services)' },
  { kind: 'op', name: 'app.push', reason: `${YET} (lamp.pushApp needs an app package of the developer's own, a format 2 .tar; the try-it app ships none)` },
  { kind: 'op', name: 'app.list', reason: `${YET} (lamp.apps lists the pushed apps; none without app.push)` },
  { kind: 'op', name: 'app.remove', reason: `${YET} (lamp.removeApp takes off a pushed app; none without app.push)` },
  { kind: 'event', name: 'person.stood_up', reason: 'lamp-sim has no verb for a person standing up yet' },
  { kind: 'event', name: 'name.heard', reason: 'lamp-sim has no name.heard verb yet (L1 plans a canned one)' },
  { kind: 'event', name: 'button', reason: 'lamp-sim has no button verb' },
  { kind: 'event', name: 'lamp.changed', reason: "comes with the lamp's own life (talking, paused, private, asleep, lease), not reliably with any one button: seen on 75c9 with a turn start once, not the next time" },
  { kind: 'event', name: 'body.state', reason: 'drawn by the twin itself, not logged (twelve a second)' },
  { kind: 'event', name: 'time', reason: 'noise: not logged, and nothing a button makes' },
];

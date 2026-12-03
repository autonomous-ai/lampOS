// Which lamp a Mirror page reads, and where Enter takes it (`npm test`): a page served by a lamp reads that lamp
// only, as the bridge's origin check (#9502) allows, and opens another lamp's own Mirror; a page from loopback
// reads any lamp with ?lamp=.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PORT, foreignTo, hostPort, isLoopback, mirrorOf, servingLamp, switchTo } from '../../src/address.ts';

const at = (host: string, protocol = 'http:') => ({ protocol, host, hostname: host.replace(/:\d+$/, '').replace(/^\[|\]$/g, '') });

test("loopback is the bridge's: localhost, 127.0.0.0/8 and ::1, not a name under .localhost", () => {
  for (const host of ['localhost', 'LOCALHOST', '127.0.0.1', '127.1.2.3', '::1', '[::1]', 'localhost.', '[::ffff:7f00:1]']) assert.equal(isLoopback(host), true, host);
  for (const host of ['lamp-a.localhost', '192.168.1.20', 'lamp-dbda.local', '128.0.0.1', '::2', '::ffff:c0a8:114']) assert.equal(isLoopback(host), false, host);
  assert.equal(new URL('http://[::ffff:127.0.0.1]:5280/').hostname, '[::ffff:7f00:1]', "a browser's own writing of it");
});

test("an address as typed is host:port, the bridge's port when none is given", () => {
  assert.equal(PORT, 8765);
  assert.equal(hostPort('192.168.1.20'), '192.168.1.20:8765');
  assert.equal(hostPort(' Lamp-DBDA.local:9000 '), 'lamp-dbda.local:9000');
  assert.equal(hostPort('http://lamp-b.local:8765/?lamp=x'), 'lamp-b.local:8765');
  assert.equal(hostPort('ws://10.0.0.5:8765/'), '10.0.0.5:8765');
  assert.equal(hostPort('fe80::1'), '[fe80::1]:8765');
  assert.equal(hostPort('[fe80::1]:9000'), '[fe80::1]:9000');
  for (const bad of ['', '  ', 'a b', 'lamp:0', 'lamp:70000', 'user@lamp', 'lamp:x']) assert.equal(hostPort(bad), null, bad);
});

test("a page served by a lamp opens another lamp's own Mirror; one from loopback reads it with ?lamp=", () => {
  const lamp = at('192.168.1.20:8765');
  assert.equal(servingLamp(lamp), '192.168.1.20:8765');
  assert.deepEqual(switchTo(lamp, '192.168.1.20:8765', '192.168.1.21'), { navigate: 'http://192.168.1.21:8765/' });
  assert.deepEqual(switchTo(lamp, '192.168.1.20:8765', '192.168.1.20'), null, 'the lamp it shows already');
  assert.deepEqual(switchTo(lamp, '192.168.1.21:8765', '192.168.1.21'), { navigate: 'http://192.168.1.21:8765/' },
    'asked for another lamp, which it cannot read: Enter opens that lamp\'s own');
  assert.deepEqual(switchTo(lamp, '192.168.1.21:8765', '192.168.1.20'), { navigate: 'http://192.168.1.20:8765/' }, 'and its own, back');
  assert.equal(servingLamp(at('lamp-a.example')), 'lamp-a.example:80', 'a page at a port named by its scheme');
  assert.equal(servingLamp(at('lamp-a.example', 'https:')), 'lamp-a.example:443');
  assert.equal(servingLamp(at('[fe80::1]:8765')), '[fe80::1]:8765');
  const laptop = at('127.0.0.1:5280');
  assert.equal(servingLamp(laptop), null);
  assert.deepEqual(switchTo(laptop, '192.168.1.20:8765', '192.168.1.21'), { lamp: '192.168.1.21:8765' });
  assert.deepEqual(switchTo(laptop, '192.168.1.20:8765', 'not an address'), null);
  assert.equal(mirrorOf('lamp-b.local:8765', 'https:'), 'https://lamp-b.local:8765/');
  assert.equal(servingLamp({ protocol: 'file:', host: '', hostname: '' }), null);
});

test("?lamp= naming another lamp on a lamp's page is said to be refused, and nothing else is", () => {
  const lamp = at('192.168.1.20:8765');
  assert.equal(foreignTo(lamp, '192.168.1.21'), "192.168.1.21:8765 takes only its own page and pages on this computer, not 192.168.1.20:8765's");
  assert.equal(foreignTo(lamp, '192.168.1.20:8765'), null, 'its own');
  assert.equal(foreignTo(lamp, null), null);
  assert.equal(foreignTo(at('localhost:8765'), '192.168.1.21'), null, 'a page on this computer reads any lamp');
});

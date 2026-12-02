// The container's door relay (tools/virtual-lamp/door-relay.mjs): only the default gateway is let through, and it is a byte pipe.
import assert from 'node:assert/strict';
import net from 'node:net';
import { test } from 'node:test';
import { gatewayOf, makeAllow, plain, resolveHost, startRelay } from '../../../tools/virtual-lamp/door-relay.mjs';

const ROUTE = 'Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n' +
  'eth0\t00000000\t010011AC\t0003\t0\t0\t0\t00000000\t0\t0\t0\n' +
  'eth0\t000011AC\t00000000\t0001\t0\t0\t0\x00FFFF\t0\t0\t0\n';

test('the default gateway is read from the routing table (little-endian hex)', () => {
  assert.equal(gatewayOf(ROUTE), '172.17.0.1');
  assert.equal(gatewayOf('Iface\tDestination\tGateway\tFlags\n'), undefined);
  assert.equal(gatewayOf('Iface\tDestination\tGateway\tFlags\neth0\t000011AC\t00000000\t0001\n'), undefined);
  assert.equal(plain('::ffff:172.17.0.1'), '172.17.0.1');
});

const listening = (server) => new Promise((resolve) => server.on('listening', () => resolve(server.address().port)));

async function through(allow, log) {
  // The loopback door: it answers what it is sent, with the peer it saw.
  const door = net.createServer((socket) => socket.on('data', (chunk) => socket.end(`door saw ${plain(socket.remoteAddress)}: ${chunk}`)));
  door.listen(0, '127.0.0.1');
  const doorPort = await listening(door);
  const relay = startRelay({ listen: { host: '127.0.0.1', port: 0 }, target: { host: '127.0.0.1', port: doorPort }, allow, log });
  const relayPort = await listening(relay);
  try {
    return await new Promise((resolve) => {
      const client = net.connect(relayPort, '127.0.0.1');
      let said = '';
      client.on('connect', () => client.write('hello'));
      client.on('data', (chunk) => { said += chunk; });
      client.on('close', () => resolve(said));
      client.on('error', () => resolve(said));
    });
  } finally {
    relay.close();
    door.close();
  }
}

test('the rule names why a peer is let in: the gateway, or an address host.docker.internal resolves to; anyone else is not', () => {
  const allow = makeAllow({ gateway: '172.17.0.1', named: () => ['192.168.65.254'] });
  assert.equal(allow('172.17.0.1'), 'the default gateway');
  assert.equal(allow('::ffff:172.17.0.1'), 'the default gateway');
  assert.equal(allow('192.168.65.254'), 'host.docker.internal');
  assert.equal(allow('172.17.0.5'), undefined);
  assert.equal(makeAllow({})('172.17.0.1'), undefined); // no gateway found and the name does not resolve: nobody
});

test('a name that does not resolve gives no addresses, one that does gives its IPv4 ones', async () => {
  assert.deepEqual(await resolveHost('nothing.invalid', async () => { throw new Error('ENOTFOUND'); }), []);
  assert.deepEqual(await resolveHost('host.docker.internal', async (name, options) => {
    assert.deepEqual(options, { all: true, family: 4 });
    return [{ address: '192.168.65.254', family: 4 }];
  }), ['192.168.65.254']);
});

test('a connection the rule lets in reaches the loopback door, which sees loopback, and the first one of an address says which rule', async () => {
  const lines = [];
  assert.equal(await through(makeAllow({ named: () => ['127.0.0.1'] }), (line) => lines.push(line)), 'door saw 127.0.0.1: hello');
  assert.deepEqual(lines, ['let 127.0.0.1 in: host.docker.internal']);
  assert.equal(await through(makeAllow({ gateway: '127.0.0.1' })), 'door saw 127.0.0.1: hello');
});

test('a connection from anyone else is dropped before the door is reached, and said', async () => {
  const lines = [];
  assert.equal(await through(makeAllow({ gateway: '172.17.0.1', named: () => ['192.168.65.254'] }), (line) => lines.push(line)), '');
  assert.equal(lines.length, 1);
  assert.match(lines[0], /^dropped a connection from 127\.0\.0\.1/);
  assert.equal(await through(makeAllow({})), '');
});

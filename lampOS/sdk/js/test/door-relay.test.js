// The container's door relay (tools/virtual-lamp/door-relay.mjs): only the default gateway is let through, and it is a byte pipe.
import assert from 'node:assert/strict';
import net from 'node:net';
import { test } from 'node:test';
import { gatewayOf, plain, startRelay } from '../../../tools/virtual-lamp/door-relay.mjs';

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

async function through(gateway) {
  // The loopback door: it answers what it is sent, with the peer it saw.
  const door = net.createServer((socket) => socket.on('data', (chunk) => socket.end(`door saw ${plain(socket.remoteAddress)}: ${chunk}`)));
  door.listen(0, '127.0.0.1');
  const doorPort = await listening(door);
  const relay = startRelay({ listen: { host: '127.0.0.1', port: 0 }, target: { host: '127.0.0.1', port: doorPort }, gateway });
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

test('a connection from the gateway reaches the loopback door, which sees loopback', async () => {
  assert.equal(await through('127.0.0.1'), 'door saw 127.0.0.1: hello');
});

test('a connection from anyone else is dropped before the door is reached', async () => {
  assert.equal(await through('172.17.0.1'), '');
  assert.equal(await through(undefined), '');
});

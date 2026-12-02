// The container's door relay: what makes the camera, the microphone and the speaker reachable from a program on THIS computer.
//
// Docker's published port reaches the container from its bridge gateway (172.x), which lamp-control does not count as the lamp's own network
// (control/src/server.rs `is_local`: loopback, or a peer on a physical interface; a container's eth0 is neither), so it refused the camera, the
// microphone and the speaker to every SDK program of the person. The door therefore listens on the container's loopback only, and this relay
// listens on the container's own address (where Docker delivers the published port) and pipes each connection to the loopback door: lamp-control
// sees loopback, as it does for the lamp itself or an ssh tunnel the owner gave. The launcher publishes on 127.0.0.1 only, and this relay takes
// ONLY connections from the container's default gateway (the host side of that published port): another container on the same bridge is dropped.
// A byte pipe: TLS, the pairing and every refusal are the lamp's own, unchanged.
//
//     node door-relay.mjs LISTEN_ADDRESS PORT        (the entrypoint runs it; the door is on 127.0.0.1:PORT)
import { readFileSync } from 'node:fs';
import net from 'node:net';
import { fileURLToPath } from 'node:url';

// The default gateway of the routing table text (/proc/net/route: tab-separated, the destination and the gateway in little-endian hex).
export function gatewayOf(routeText) {
  for (const line of routeText.split('\n').slice(1)) {
    const [, destination, gateway, flags] = line.trim().split(/\s+/);
    if (destination === '00000000' && gateway && gateway !== '00000000' && (Number.parseInt(flags, 16) & 2) !== 0) {
      const octets = gateway.match(/../g).map((hex) => Number.parseInt(hex, 16)).reverse();
      return octets.join('.');
    }
  }
  return undefined;
}

// A peer's address as the text of an IPv4 address (an IPv4-mapped IPv6 address is the IPv4 one).
export const plain = (address = '') => address.replace(/^::ffff:/i, '');

// Listens on `listen` (host, port) and pipes each connection from `gateway` to `target`; any other peer is dropped before a byte is read.
export function startRelay({ listen, target, gateway, log = () => {} }) {
  const server = net.createServer((client) => {
    if (!gateway || plain(client.remoteAddress) !== gateway) {
      log(`dropped a connection from ${plain(client.remoteAddress)}: only the gateway ${gateway ?? '(none found)'} is let through`);
      client.destroy();
      return;
    }
    const door = net.connect(target.port, target.host);
    const end = () => { client.destroy(); door.destroy(); };
    client.on('error', end).on('close', end);
    door.on('error', end).on('close', end);
    client.pipe(door);
    door.pipe(client);
  });
  server.listen(listen.port, listen.host);
  return server;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [host, port] = process.argv.slice(2);
  if (!host || !/^\d+$/.test(port ?? '')) { console.error('usage: door-relay.mjs LISTEN_ADDRESS PORT'); process.exit(2); }
  const gateway = gatewayOf(readFileSync('/proc/net/route', 'utf8'));
  if (!gateway) console.error('door-relay: no default gateway found: the relay lets nobody through');
  const server = startRelay({ listen: { host, port: Number(port) }, target: { host: '127.0.0.1', port: Number(port) }, gateway, log: (line) => console.error(`door-relay: ${line}`) });
  server.on('listening', () => console.error(`door-relay: ${host}:${port} to 127.0.0.1:${port}, from the gateway ${gateway ?? '(none)'} only`));
  server.on('error', (error) => { console.error(`door-relay: ${error.message}`); process.exit(1); });
}

// A computer's pairing with its lamps: its Ed25519 key (0600) and, per lamp,
// the client id, grants and the pin of its certificate (its full SHA-256), in
// ~/.config/lampos/ or $LAMPOS_HOME. The code itself is never kept.
import { createHash, createHmac, generateKeyPairSync, createPrivateKey, createPublicKey, sign } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const b64 = (bytes) => Buffer.from(bytes).toString('base64');
// Strict base64; with `length`, exactly that many bytes.
export function unb64(text, length) {
  if (typeof text !== 'string' || !/^[A-Za-z0-9+/]*={0,2}$/.test(text) || text.length % 4) throw new Error('not base64');
  const bytes = Buffer.from(text, 'base64');
  if (length !== undefined && bytes.length !== length) throw new Error(`${bytes.length} bytes, not ${length}`);
  return bytes;
}

// Each proof names what it is for, so one made for pairing can never stand as
// a hello's (docs/control.md).
export const PAIR = Buffer.from('lampos/v1/pair\0', 'ascii');
export const HELLO = Buffer.from('lampos/v1/hello\0', 'ascii');

// Pairing's proof: HMAC-SHA256 keyed with the code's ASCII digits, over PAIR,
// the pin's 32 bytes, the 32 key bytes, then the welcome's 32 nonce bytes
// (docs/control.md). With the pin inside, a proof relayed through a host in
// the middle fails at the real lamp.
export const proof = (code, pin, key, nonce) =>
  createHmac('sha256', Buffer.from(code, 'ascii')).update(Buffer.concat([PAIR, pin, key, nonce])).digest();

// The certificate's pin: its full SHA-256, 64 lowercase hex, as the owner's
// app shows it with the pairing code.
export const pinOf = (der) => createHash('sha256').update(der).digest('hex');
export const isPin = (text) => typeof text === 'string' && /^[0-9a-f]{64}$/.test(text);

export function home() {
  return process.env.LAMPOS_HOME || join(homedir(), '.config', 'lampos');
}

// A name or address of this computer itself: where one host and port is one lamp (the container or a relay's near end).
export function isLoopback(host) {
  const name = String(host).replace(/^\[|\]$/g, '').toLowerCase();
  return name === 'localhost' || name === '::1' || name.startsWith('127.');
}

// Whether an older pairing's refusal (`code`) at `host` lets `lamp pair` remove it. `unpaired`: the lamp itself says this computer is no longer
// paired with it, anywhere. `wrong_lamp`: another certificate answers at the address: only at a loopback host, where the address is one lamp
// (a virtual lamp that restarted). On a LAN the old lamp may simply have moved (DHCP gave its address to another): its pairing is kept.
export function oldPairingIsForgotten(code, host) {
  return code === 'unpaired' || (code === 'wrong_lamp' && isLoopback(host));
}

export class Keyring {
  constructor(folder = home()) { this.folder = folder; }

  // The folder, this user's alone (0700) whatever the umask: anyone who could
  // write in it could swap a lamp's host and pin, or the key (harness-reviewer's
  // P2 on #3761).
  ownFolder() {
    mkdirSync(this.folder, { recursive: true, mode: 0o700 });
    chmodSync(this.folder, 0o700);
  }

  key() {
    const path = join(this.folder, 'key');
    if (existsSync(path)) return createPrivateKey(readFileSync(path));
    const { privateKey } = generateKeyPairSync('ed25519');
    this.ownFolder();
    writeFileSync(path, privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600, flag: 'wx' });
    return privateKey;
  }

  // The raw 32 bytes of the public key.
  public() {
    const der = createPublicKey(this.key()).export({ type: 'spki', format: 'der' });
    return der.subarray(der.length - 32);
  }

  // Hello's signature: over HELLO, then the welcome's nonce.
  hello(nonce) { return sign(null, Buffer.concat([HELLO, nonce]), this.key()); }

  pairings() {
    const path = join(this.folder, 'lamps.json');
    return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : {};
  }

  remember(pairing) {
    const kept = this.pairings();
    const pairings = { ...kept, [pairing.lamp]: pairing };
    this.ownFolder();
    const path = join(this.folder, 'lamps.json');
    rmSync(`${path}.new`, { force: true });
    writeFileSync(`${path}.new`, JSON.stringify(pairings, null, 2), { mode: 0o600, flag: 'wx' });
    renameSync(`${path}.new`, path);
  }

  // Drop this computer's pairing with `lamp` (null when there is none). The lamp still lists this computer until its owner
  // removes it in the app. The computer's key goes with the last pairing; with others left it stays.
  forget(lamp) {
    const pairings = this.pairings();
    if (!Object.hasOwn(pairings, lamp)) return null; // an id such as `__proto__` is not a pairing
    const gone = pairings[lamp];
    delete pairings[lamp];
    const path = join(this.folder, 'lamps.json');
    if (Object.keys(pairings).length) {
      rmSync(`${path}.new`, { force: true });
      writeFileSync(`${path}.new`, JSON.stringify(pairings, null, 2), { mode: 0o600, flag: 'wx' });
      renameSync(`${path}.new`, path);
    } else {
      rmSync(path, { force: true });
      rmSync(join(this.folder, 'key'), { force: true });
    }
    return gone;
  }

  // The pairing with `lamp`, or the only one there is.
  pairing(lamp) {
    const pairings = this.pairings();
    if (lamp) return pairings[lamp] ?? null;
    const all = Object.values(pairings);
    return all.length === 1 ? all[0] : null;
  }
}

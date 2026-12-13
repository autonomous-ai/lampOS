// The try-it app: ONE command that starts a virtual lamp, the 3D twin, a control panel that drives the lamp
// through the SDK, buttons for what happens in the room, and a log of the lamp's events, and prints ONE URL
// for a browser on this network (a phone, a laptop).
//
//   node examples/twin/try.js [--lamp-sim PATH] [--bin-dir DIR] [--twin-port N] [--glb PATH] [--no-open]
//        [--camera] [--microphone | --page-audio] [--controls] [--real-voice[=second]] [--no-speaker] [--lan] [--lan-address IP]
//
// The lamp takes a computer's own sound (`speaker.stream`, played on this computer's speakers) unless --no-speaker.
//
// --page-audio     the BROWSER is the lamp's microphone and speaker (audio.js: the page asks its own permission; lamp-sim --page-audio takes
//                  the sound, so a laptop or a container with no host microphone can still talk to the lamp). Anyone with the page's link
//                  (the token in it) can then speak to the lamp from their browser; it is off unless given.
//
// --controls, --real-voice[=second]  passed to `lamp-sim run`: the real lamp-controls beside the lamp, and the real lamp-voice (=second: its second
//                  route, on your own keys or a team's relay key; `lamp-sim keys set relay`). The voice needs lamp-voice and lamp-controls in --bin-dir.
//
// --lan-address IP  the one network address the page is served on (default: the first real Ethernet or Wi-Fi address,
//                  never a Docker, VM or VPN one; the others are listed). It must be one of this computer's own.
//
// A REAL lamp instead: `node examples/twin/try.js --real --host H` (code and pin in LAMP_TRY_CODE / LAMP_TRY_PIN or a prompt)
// or `--real --keyring DIR` (add `--local` to serve the page on 127.0.0.1 only, not on the network); see real.js. Add `--reach-map A.json[,B.json] [--reach-shrink N]`
// (server.js's) to check every arm and head goal against a reach map: the page only, the lamp's own limits unchanged. No lamp-sim, no stimuli; every
// row says if the lamp or the run cannot do it.
//
// --lamp-sim PATH  the lamp-sim binary (default: `lamp-sim` on the PATH; lamp-body and lamp-control beside it)
// The lamp lives in a private folder of its own (~/.lampsim-try-PID, 0700) that Ctrl-C removes, and listens on
// 127.0.0.1 only: only this program reaches it. The page is on this computer only and needs no key, unless you add --lan (a phone on your
// network): then it is the one thing on the network, and it answers only with the token in its URL (printed once). The camera and the microphone are OFF unless you give --camera /
// --microphone (the host's, opened by lamp-sim only while the lamp's own mark is on): then the lamp has the grant
// and the page can show the room, over plain HTTP, to anyone on your network who has the link when the page is served on the LAN (`--lan`); on 127.0.0.1 only this computer sees it. Without them the
// lamp has neither grant, so no picture of the room is ever on the page. It is the SDK, unchanged: each button is one SDK call, or one
// `lamp-sim` stimulus (someone arrives, a phrase, a tap, the air), and the log shows the call and the lamp's
// own answer, a refusal in its words. For a program of your own on the same lamp: LAMPOS_HOME=<folder>/sdk.
import { execFile } from 'node:child_process';
import { rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mintPairing, pairingLine, parseArguments, portFree, start } from './virtual-lamp.js';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const freePort = () => new Promise((resolve, reject) => {
  const probe = createServer();
  probe.once('error', reject);
  probe.listen(0, '127.0.0.1', () => { const { port } = probe.address(); probe.close(() => resolve(port)); });
});

if (process.argv[1] === fileURLToPath(import.meta.url) && process.argv.slice(2).includes('--real')) {
  // A real lamp (real.js): no lamp-sim, no stimuli; the code and pin from the environment or a hidden prompt.
  const { runReal } = await import('./real.js');
  await runReal(process.argv.slice(2));
} else if (process.argv[1] === fileURLToPath(import.meta.url)) {
  let options;
  try { options = parseArguments(process.argv.slice(2)); } catch (error) { console.error(`${error.message}\nusage: see the top of this file`); process.exit(2); }
  const dir = join(homedir(), `.lampsim-try-${process.pid}`);
  let ending = false;
  let running;
  const clean = () => rmSync(dir, { recursive: true, force: true });
  try {
    // The host camera and microphone are off unless asked for, because the page is on the network.
    const camera = options.flags.some((f) => f === '--camera' || f.startsWith('--camera='));
    const microphone = options.flags.includes('--microphone');
    options.dir = dir;
    // This run's folder goes at the end; the models lamp-sim fetches once (the same-voice check's) stay for the next run.
    options.models ??= join(homedir(), '.cache', 'lampos-sim', 'models');
    options.port ??= String(await freePort());
    options['twin-port'] ??= String((await portFree(8737)) ? 8737 : await freePort());
    options.flags.push('--try');
    running = await start(options, (line) => console.log(line));
    // lamp-sim starts with one person in front of the lamp; the room starts empty here, so "someone arrives" is an arrival.
    await new Promise((resolve) => execFile(options['lamp-sim'] ?? 'lamp-sim', ['people', '0', dir], () => resolve()));
    const on = [camera && 'CAMERA', microphone && 'MICROPHONE'].filter(Boolean).join(' and ');
    console.log(running.network
      ? `\n  Open this on any device on your network:\n\n    ${running.network}\n\n  (the token in it is the key; Ctrl-C stops everything)`
      : `\n  Open this on this computer:\n\n    ${running.url}\n\n  (no key: the page answers only to this computer, and only to its own address; add --lan for a phone; Ctrl-C stops everything)`);
    console.log(on ? (running.network ? `  ${on} ON: anyone on your network who has this link (the token in it) can see the room${camera ? "'s camera" : ''}, over plain HTTP.\n` : `  ${on} ON, for this computer's page only.\n`) : '  The camera and the microphone are off.\n');
    if (options.flags.includes('--page-audio') && running.network) console.log('  PAGE AUDIO ON: the page asks your browser for the microphone and plays the lamp\'s voice; anyone on your network who has this link can speak to the lamp from their browser.\n');
    // To pair a program of your own, the command a real lamp takes (`lamp pair CODE --pin PIN --host H --port N`): a fresh code, shown HERE, in this terminal,
    // and never written to a file or a log. In a container this terminal is `docker logs`, so the launcher (tools/virtual-lamp-docker.sh) prints it instead.
    if (!process.env.LAMPOS_CONTAINER) {
      try {
        const given = await mintPairing(options['lamp-sim'] ?? 'lamp-sim', dir, options['bin-dir'] ? ['--bin-dir', options['bin-dir']] : []);
        console.log(`  To pair a program of your own (the same command as for a real lamp; this code lives 5 minutes, \`tools/virtual-lamp.sh pair\` makes another):\n\n    ${pairingLine({ ...given, port: options.port })}\n`);
      } catch (error) { console.log(`  (no pairing code now: ${error.message}; \`tools/virtual-lamp.sh pair\` tries again)`); }
    }
    // The lamp's parts end with lamp-sim, a moment after it; the folder goes once they are gone.
    const end = async (code) => {
      ending = true;
      running.stop();
      await Promise.race([running.closed.catch(() => {}), sleep(5_000)]);
      await sleep(1_500);
      clean();
      process.exit(code);
    };
    process.on('SIGINT', () => end(0));
    process.on('SIGTERM', () => end(0));
    await running.closed;
  } catch (error) {
    if (ending) await sleep(60_000); // the Ctrl-C path is cleaning up and will exit
    console.error(`try: ${error.message}`);
    // Whatever ended (the twin, a crash), the lamp's parts are stopped before the folder goes.
    running?.stop();
    if (running) await Promise.race([running.closed.catch(() => {}), sleep(5_000)]);
    await sleep(2_000);
    clean();
    process.exit(1);
  }
}

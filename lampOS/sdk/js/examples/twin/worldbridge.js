// The twin server's end of the room stream: mujoco-body writes one JSON frame per line to a Unix socket; each line goes on to the pages.
// A socket that is not there is not an error (no MuJoCo body): it is tried again every two seconds, and nothing is said.
import net from 'node:net';

export const createWorldBridge = ({ path, send, connect = net.connect, later = setTimeout, every = 2000, longest = 64 * 1024 }) => {
  let stopped = false; let socket; let timer; let last = null;
  const open = () => {
    if (stopped) return;
    let held = '';
    socket = connect(path);
    socket.setEncoding?.('utf8');
    socket.on('data', (chunk) => {
      held += chunk;
      const lines = held.split('\n');
      held = lines.pop();
      if (held.length > longest) held = ''; // a line with no end is not a frame: drop it, keep the link
      for (const line of lines) if (line && line.length <= longest) { last = line; send(line); }
    });
    socket.on('error', () => {});
    socket.on('close', () => { if (!stopped) timer = later(open, every); });
  };
  open();
  return { newest: () => last, stop() { stopped = true; clearTimeout(timer); socket?.destroy?.(); } };
};

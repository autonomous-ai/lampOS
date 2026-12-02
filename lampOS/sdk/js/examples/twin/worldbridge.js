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

// The other way: the wall camera's pictures, one JPEG at a time, to the body's Unix socket as [4-byte big-endian length][JPEG]. Only the newest matters, so a
// picture is dropped when nobody listens or the socket is slow; nothing is queued and nothing is written to a file.
export const createScreenFeed = ({ path, connect = net.connect, later = setTimeout, every = 2000, biggest = 300 * 1024 }) => {
  let stopped = false; let socket = null; let up = false; let timer;
  const open = () => {
    if (stopped) return;
    up = false; socket = connect(path);
    socket.on('connect', () => { up = true; });
    socket.on('error', () => {});
    socket.on('close', () => { up = false; if (!stopped) timer = later(open, every); });
  };
  open();
  return {
    send(jpeg) {
      if (!up || jpeg.length === 0 || jpeg.length > biggest || jpeg[0] !== 0xff || jpeg[1] !== 0xd8 || socket.writableLength > biggest) return false;
      const head = Buffer.alloc(4); head.writeUInt32BE(jpeg.length);
      socket.write(Buffer.concat([head, jpeg]));
      return true;
    },
    // "Screen off": a frame of length 0, so the body drops its last picture at once (it also drops it on its own when no picture comes).
    clear() { if (!up) return false; socket.write(Buffer.alloc(4)); return true; },
    stop() { stopped = true; clearTimeout(timer); socket?.destroy?.(); },
  };
};

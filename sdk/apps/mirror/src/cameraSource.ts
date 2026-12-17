import type { Link } from './link.ts';

/** The id labels a capture, never grants access. The simulator checks the socket. */
export function cameraSource(link: Pick<Link, 'subscribe' | 'publish' | 'state'>, show: (label: string) => void) {
  let turn: { id: string; active: boolean; stop: () => void } | undefined;
  function release() {
    if (!turn) return;
    turn = undefined;
    // A closing socket must never interrupt local capture teardown.
    if (link.state.phase !== 'open') return;
    try { link.publish('sim/camera', { on: false }); }
    catch { /* The simulator also releases the lease on disconnect or timeout. */ }
  }
  function revoke() {
    const old = turn;
    turn = undefined;
    old?.stop();
  }
  link.subscribe('sim/camera/source', message => {
    const { source, id } = message as { source: string; id: string };
    if (source === 'webcam' && turn && turn.id === id) {
      turn.active = true;
      show('Webcam · this tab');
    } else {
      // A retained or earlier announcement may precede our own acknowledgement.
      if (turn?.active) revoke();
      show(source === 'head' ? 'The robot’s view' : source === 'webcam' ? 'Webcam · other tab (hidden)' : source === 'test-card' ? 'Simulator test card' : 'Camera off');
    }
  });
  return {
    start(stop: () => void) {
      const id = crypto.randomUUID();
      turn = { id, active: false, stop };
      link.publish('sim/camera', { on: true, id });
    },
    release,
    disconnected() {
      revoke();
      show('');
    },
  };
}

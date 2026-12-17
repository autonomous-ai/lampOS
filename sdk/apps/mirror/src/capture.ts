// Each Live input has its own switch. Do not obtain a camera stream until all
// outstanding microphone questions have settled, even when a late grant arrives.
export function cameraGate(start: () => void, stop: () => void) {
  let wanted = false;
  let pending = 0;
  return {
    enable(on: boolean) {
      wanted = on;
      if (!on) stop();
      else if (!pending) start();
    },
    async microphone<T>(request: () => Promise<T>) {
      pending++;
      if (wanted) stop();
      try {
        return await request();
      } finally {
        if (--pending === 0 && wanted) start();
      }
    },
  };
}

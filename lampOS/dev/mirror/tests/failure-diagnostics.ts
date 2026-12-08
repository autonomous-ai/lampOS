// Temporary evidence for #9808: observe the three failing hosted cases without changing their behavior or bounds.
import { test as base } from '@playwright/test';
import { writeFileSync } from 'node:fs';
export { expect, type Page, type WebSocket } from '@playwright/test';

const TITLES = new Set([
  '16. Only what the page shows is read: a row is read while open, the camera while its pane is',
  'Mirror shows the lamp live: pose, camera, topics, a service call, publish, captions and sound',
  '13. A refused subscription whose row is closed before its retry leaves no timer running',
]);
const CAPACITY = 4096;
const EXTRACT_MS = 2000;

/** Overwrite oldest entries, retaining both order and the number lost. */
function ring<T>(capacity: number) {
  const entries: T[] = [];
  let total = 0;
  return {
    push(entry: T) { entries[total++ % capacity] = entry; },
    snapshot() {
      const start = total > capacity ? total % capacity : 0;
      return { total, dropped: Math.max(0, total - capacity), entries: [...entries.slice(start), ...entries.slice(0, start)] };
    },
  };
}

/** This deadline is in the test runner, never a page timer (review13 counts page setTimeout calls). */
async function bounded<T>(work: Promise<T>): Promise<T | { extractionError: string }> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      work.catch((error: unknown) => ({ extractionError: String(error) })),
      new Promise<{ extractionError: string }>((resolve) => {
        timer = setTimeout(() => resolve({ extractionError: `page extraction exceeded ${EXTRACT_MS} ms` }), EXTRACT_MS);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

// Kept self-contained: Playwright serializes this function into the page before application scripts run.
function observePage(capacity: number) {
  const events: object[] = [];
  let total = 0;
  const record = (kind: string, data: object = {}) => {
    events[total++ % capacity] = { t: performance.now(), kind, ...data };
  };
  const topics = ['ears/level', 'mic2/audio', 'mirror/test'];
  type LinkState = {
    wanted: Map<string, Set<unknown>>;
    subscriptions: Map<number, { topic: string; channel: number; heard: boolean }>;
    refusals: Map<string, { why: string; retryAt: number; retriedAt?: number }>;
  };
  const rows = () => topics.map((topic) => {
    const row = document.querySelector<HTMLElement>(`.topic[data-topic="${topic}"]`);
    const head = row?.querySelector('button');
    const rect = head?.getBoundingClientRect();
    // Read snapshots only: refusalOf() would expire state as a side effect.
    const link = window.mirror?.link as unknown as LinkState | undefined;
    const refusal = link?.refusals.get(topic);
    return {
      topic, present: !!row, hidden: row?.hidden, expanded: head?.getAttribute('aria-expanded'),
      preview: row?.querySelector('.preview')?.textContent?.slice(0, 2048),
      rect: rect ? { x: rect.x, y: rect.y, width: rect.width, height: rect.height } : null,
      readers: link?.wanted.get(topic)?.size ?? 0,
      refusal: refusal ? { ...refusal, why: refusal.why.slice(0, 2048) } : null,
      subscriptions: link ? [...link.subscriptions].filter(([, value]) => value.topic === topic)
        .slice(0, 16).map(([id, value]) => ({ id, ...value })) : [],
    };
  });
  const frames = { requested: 0, entered: 0, completed: 0, lastStart: 0, lastEnd: 0, maxGap: 0, maxDuration: 0 };
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => {
    const requested = performance.now();
    const request = ++frames.requested;
    return raf((stamp) => {
      const start = performance.now();
      const gap = frames.entered ? start - frames.lastStart : null;
      frames.entered += 1;
      frames.lastStart = start;
      frames.maxGap = Math.max(frames.maxGap, gap ?? 0);
      record('raf-start', { request, requested, stamp, gap });
      try { callback(stamp); } finally {
        frames.lastEnd = performance.now();
        frames.completed += 1;
        const duration = frames.lastEnd - start;
        frames.maxDuration = Math.max(frames.maxDuration, duration);
        record('raf-end', { request, duration });
      }
    });
  };
  const intervals: { id: number; delay?: number; stack: string; source: string; calls: number; completed: number;
    lastStart: number; lastEnd: number; maxGap: number; maxDuration: number }[] = [];
  const interval = window.setInterval.bind(window);
  let nextInterval = 0;
  window.setInterval = ((callback: TimerHandler, delay?: number, ...args: unknown[]) => {
    // Metadata is capped independently so a full event ring cannot lose interval identity.
    if (typeof callback !== 'function' || intervals.length >= 32) return interval(callback, delay, ...args);
    const state = { id: ++nextInterval, delay, stack: (new Error().stack ?? '').slice(0, 1024),
      source: String(callback).slice(0, 512), calls: 0, completed: 0, lastStart: performance.now(), lastEnd: 0, maxGap: 0, maxDuration: 0 };
    intervals.push(state);
    return interval(() => {
      const start = performance.now();
      const gap = start - state.lastStart;
      state.calls += 1;
      state.lastStart = start;
      state.maxGap = Math.max(state.maxGap, gap);
      record('interval-start', { id: state.id, delay, gap });
      try { callback.apply(window, args); } finally {
        state.lastEnd = performance.now();
        state.completed += 1;
        const duration = state.lastEnd - start;
        state.maxDuration = Math.max(state.maxDuration, duration);
        record('interval-end', { id: state.id, duration });
      }
    }, delay);
  }) as typeof window.setInterval;
  const longtasks = { count: 0, maxDuration: 0, supported: PerformanceObserver.supportedEntryTypes.includes('longtask') };
  if (longtasks.supported) {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        longtasks.count += 1;
        longtasks.maxDuration = Math.max(longtasks.maxDuration, entry.duration);
        record('longtask', { start: entry.startTime, duration: entry.duration });
      }
    }).observe({ type: 'longtask', buffered: true });
  }
  document.addEventListener('click', (event) => {
    const target = event.target instanceof Element ? event.target : null;
    record('click', { topic: target?.closest('.topic')?.getAttribute('data-topic'), rows: rows() });
  }, true);
  document.addEventListener('visibilitychange', () => record('visibility', { state: document.visibilityState }));
  document.addEventListener('DOMContentLoaded', () => {
    record('domready', { visibility: document.visibilityState });
    const box = document.querySelector('#topics');
    if (!box) return;
    new MutationObserver((mutations) => {
      const relevant = mutations.some((mutation) => {
        const target = mutation.target instanceof Element ? mutation.target : mutation.target.parentElement;
        return topics.includes(target?.closest('.topic')?.getAttribute('data-topic') ?? '')
          && (mutation.type === 'attributes' || !!target?.closest('.preview'));
      });
      if (relevant) record('row-mutation', { rows: rows() });
    }).observe(box, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['aria-expanded', 'hidden'] });
  });
  const NativeSocket = window.WebSocket;
  window.WebSocket = class extends NativeSocket {
    constructor(url: string | URL, protocols?: string | string[]) {
      super(url, protocols);
      this.addEventListener('message', (event: MessageEvent<unknown>) => {
        if (typeof event.data === 'string') record('socket-text', { text: event.data.slice(0, 2048), length: event.data.length });
        else if (event.data instanceof ArrayBuffer) {
          const view = new DataView(event.data);
          record('socket-binary', { bytes: view.byteLength, op: view.byteLength ? view.getUint8(0) : null,
            subscription: view.byteLength >= 5 && view.getUint8(0) === 1 ? view.getUint32(1, true) : null });
        }
      });
    }
  };
  Object.assign(window, { __mirrorFailureDiagnostics: () => {
    const start = total > capacity ? total % capacity : 0;
    return { timeOrigin: performance.timeOrigin, now: performance.now(), userAgent: navigator.userAgent,
      visibility: document.visibilityState, rows: rows(), frames, intervals, longtasks,
      events: { total, dropped: Math.max(0, total - capacity), entries: [...events.slice(start), ...events.slice(0, start)] } };
  } });
}

export const test = base.extend<{ failureDiagnostics: void }>({
  failureDiagnostics: [async ({ page }, use, testInfo) => {
    if (!TITLES.has(testInfo.title)) { await use(); return; }
    const external = ring<object>(CAPACITY);
    const errors = ring<object>(64);
    const record = (kind: string, data: object) => external.push({ receivedAt: performance.now(), kind, ...data });
    const onError = (error: Error) => errors.push({ receivedAt: performance.now(), kind: 'pageerror', message: error.message.slice(0, 4096) });
    page.on('pageerror', onError);
    const onConsole = (message: import('@playwright/test').ConsoleMessage) => {
      if (message.type() === 'error' || message.type() === 'warning') {
        errors.push({ receivedAt: performance.now(), kind: 'console', type: message.type(), text: message.text().slice(0, 4096) });
      }
    };
    page.on('console', onConsole);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Network.enable');
    cdp.on('Network.webSocketCreated', (event) => record('socket', { requestId: event.requestId, url: event.url.slice(0, 2048) }));
    for (const name of ['Network.webSocketFrameSent', 'Network.webSocketFrameReceived'] as const) {
      cdp.on(name, (event) => {
        const frame = event.response;
        const binary = frame.opcode === 2 ? Buffer.from(frame.payloadData.slice(0, 24), 'base64') : null;
        record(name, { requestId: event.requestId, timestamp: event.timestamp, opcode: frame.opcode,
          payloadLength: frame.payloadData.length,
          text: frame.opcode === 1 ? frame.payloadData.slice(0, 2048) : undefined,
          op: binary?.length ? binary[0] : undefined,
          subscription: binary && binary.length >= 5 && binary[0] === 1 ? binary.readUInt32LE(1) : undefined });
      });
    }
    cdp.on('Network.webSocketFrameError', (event) => record('socket-error', { ...event, errorMessage: event.errorMessage.slice(0, 2048) }));
    cdp.on('Network.webSocketClosed', (event) => record('socket-closed', event));
    await page.addInitScript(observePage, CAPACITY);
    try { await use(); } finally {
      const externalPath = testInfo.outputPath('failure-external.json');
      const saveExternal = () => writeFileSync(externalPath, JSON.stringify({ title: testInfo.title, status: testInfo.status,
        nodeTimeOrigin: performance.timeOrigin, nodeNow: performance.now(), errors: errors.snapshot(), events: external.snapshot() }, null, 2));
      // Save external evidence BEFORE asking a possibly wedged page for anything.
      saveExternal();
      testInfo.attachments.push({ name: 'failure-external', path: externalPath, contentType: 'application/json' });
      const browser = await bounded(page.evaluate(() => {
        const read = (window as unknown as { __mirrorFailureDiagnostics?: () => unknown }).__mirrorFailureDiagnostics;
        return read ? read() : { extractionError: 'page instrumentation unavailable' };
      }));
      const browserPath = testInfo.outputPath('failure-browser.json');
      writeFileSync(browserPath, JSON.stringify(browser, null, 2));
      testInfo.attachments.push({ name: 'failure-browser', path: browserPath, contentType: 'application/json' });
      saveExternal();
      page.off('pageerror', onError);
      page.off('console', onConsole);
      // Do not await browser teardown: it must not extend the bounded page extraction.
      void cdp.detach().catch(() => undefined);
    }
  }, { auto: true, timeout: 10_000 }],
});

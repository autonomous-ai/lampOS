// The clip panel: after ● Record stops, or from a moment's "🎬 Clip this run?",
// it loops the clip over the room with trim handles and a title card, then
// Share…, Save or Discard. Nothing leaves this computer unless the person shares it.
import { compose, score, SIZES, type Card, type Format } from './clip-card.ts';
import { cueAt, runSpan, silentIn, trim, type Run, type Span } from './clip-pick.ts';
import { copyRange, encoders, renderRange, type Snapshot } from './clip-render.ts';
import './clip.css';

type Job = { key: string; controller: AbortController; promise: Promise<Blob>; blob?: Blob; progress: number };

const TAG = '#LampHackathon';
const SILENT = 'No sound in this clip: no voice or microphone stream reached Mirror while it recorded.';
const clock = (us: number) => {
  const s = Math.max(0, Math.round(us / 1e6));
  return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0');
};
const slug = (text: string) => text.normalize('NFKD').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40);

export function mountClip(opened: (open: boolean) => void = () => {}) {
  const button = document.querySelector<HTMLButtonElement>('#record')!;
  const panel = document.createElement('dialog');
  panel.id = 'clip-panel';
  panel.setAttribute('aria-labelledby', 'clip-title');
  panel.innerHTML = `<div class="clip-body">
    <header><h2 id="clip-title">Clip</h2><span class="clip-pick"></span>
      <div class="clip-format" role="group" aria-label="Shape">
        <button type="button" data-format="wide" aria-pressed="true" title="Landscape, for X and YouTube">16:9</button>
        <button type="button" data-format="tall" aria-pressed="false" title="Vertical, for phones, Reels and TikTok">9:16</button>
      </div></header>
    <div class="clip-screen"><video playsinline disablepictureinpicture></video><canvas aria-hidden="true"></canvas></div>
    <div class="clip-trim">
      <div class="clip-track">
        <div class="clip-selection"></div><i class="clip-head"></i>
        <button type="button" class="clip-handle" data-edge="start" role="slider" aria-label="Clip start"></button>
        <button type="button" class="clip-handle" data-edge="end" role="slider" aria-label="Clip end"></button>
      </div>
      <span class="clip-length"></span>
    </div>
    <footer><button type="button" class="clip-discard">Discard</button><p class="clip-note" role="status" aria-live="polite"></p>
      <button type="button" class="clip-save">Save</button><button type="button" class="clip-share" autofocus>Share…</button></footer></div>`;
  document.body.append(panel);
  const toast = document.createElement('div');
  toast.id = 'clip-toast';
  toast.hidden = true;
  toast.innerHTML = '<span></span><button type="button" class="clip-toast-open">🎬 Clip this run?</button><button type="button" aria-label="Dismiss">×</button>';
  document.body.append(toast);
  // Esc and Discard are one key or click away: a discarded clip can come back for a moment.
  const undoToast = document.createElement('div');
  undoToast.id = 'clip-undo';
  undoToast.hidden = true;
  undoToast.setAttribute('role', 'status');
  undoToast.innerHTML = '<span>Clip discarded.</span><button type="button">Undo</button>';
  document.body.append(undoToast);

  const $ = <T extends Element>(selector: string, root: ParentNode = panel) => root.querySelector<T>(selector)!;
  const video = $<HTMLVideoElement>('video');
  const screen = $<HTMLElement>('.clip-screen');
  const overlayCanvas = $<HTMLCanvasElement>('.clip-screen canvas');
  const overlay = overlayCanvas.getContext('2d')!;
  let format: Format = 'wide';
  function shape(next: Format) {
    format = next;
    screen.dataset.format = next;
    [overlayCanvas.width, overlayCanvas.height] = SIZES[next];
    for (const choice of panel.querySelectorAll<HTMLButtonElement>('button[data-format]')) {
      choice.setAttribute('aria-pressed', String(choice.dataset.format === next));
    }
  }
  shape('wide');
  for (const choice of panel.querySelectorAll<HTMLButtonElement>('button[data-format]')) {
    choice.onclick = () => {
      shape(choice.dataset.format as Format);
      note.textContent = resting();
      // Paint the new shape at once, even while the preview is paused.
      if (snap) paint(overlay, card(), snap.span.start + video.currentTime * 1e6, video);
      soon();
    };
  }
  const track = $<HTMLElement>('.clip-track');
  const selection = $<HTMLElement>('.clip-selection');
  const head = $<HTMLElement>('.clip-head');
  const handles = { start: $<HTMLButtonElement>('[data-edge=start]'), end: $<HTMLButtonElement>('[data-edge=end]') };
  const lengthLabel = $<HTMLElement>('.clip-length');
  const pickLabel = $<HTMLElement>('.clip-pick');
  const note = $<HTMLElement>('.clip-note');
  const saveButton = $<HTMLButtonElement>('.clip-save');
  const discardButton = $<HTMLButtonElement>('.clip-discard');
  let kept = false;
  // What the note says when nothing else needs saying.
  // Judged on the selection: trimming away the only sound makes a silent clip too.
  const resting = () => snap?.audible && silentIn(snap.audible, selected) ? SILENT : '';
  const shareButton = $<HTMLButtonElement>('.clip-share');

  let snap: Snapshot | undefined;
  let selected: Span = { start: 0, end: 0 };
  let run: Run | undefined;
  let previewURL = '', downloadURL = '';
  let job: Job | undefined;
  let waiting = false, dragging = false, later = 0, toastTimer = 0;
  // True only while the person waits on Save or Share…: a background render stays quiet.
  let asked = false;

  function card(): Card {
    const name = document.getElementById('lamp-name')?.textContent?.trim() || 'Robot';
    // Customize marks the chosen skin's tile; Original has no tile in the grid.
    const skin = document.body.dataset.skin
      || document.querySelector('#customize-body .finishes [aria-pressed=true]')?.textContent?.trim() || undefined;
    const room = document.querySelector('#room span')?.textContent?.trim() || undefined;
    const covered = run && run.start < selected.end && (run.end ?? Infinity) > selected.start;
    return covered ? { name, skin, room, title: run!.title, met: run!.met, total: run!.total } : { name, skin, room };
  }
  const length = () => (selected.end - selected.start) / 1e6;
  /** One picture of the clip at time `at`. The wide preview draws only the overlay above the video. */
  function paint(ctx: CanvasRenderingContext2D, c: Card, at: number, source?: CanvasImageSource, shapeOf = format) {
    const t = Math.max(selected.start, Math.min(at, selected.end));
    if (ctx === overlay) ctx.clearRect(0, 0, overlayCanvas.width, overlayCanvas.height);
    const picture = shapeOf === 'wide' && ctx === overlay ? undefined : source;
    compose(ctx, shapeOf, picture, c, (t - selected.start) / 1e6, length(), cueAt(snap!.cues, t));
  }

  // The trim strip: where things happened, the selection and the playhead.
  const fraction = (t: number) => snap ? (t - snap.span.start) / (snap.span.end - snap.span.start) : 0;
  function layout() {
    if (!snap) return;
    const a = fraction(selected.start) * 100, b = fraction(selected.end) * 100;
    selection.style.left = a + '%';
    selection.style.width = (b - a) + '%';
    handles.start.style.left = a + '%';
    handles.end.style.left = b + '%';
    const total = snap.span.end - snap.span.start;
    for (const [edge, handle] of Object.entries(handles)) {
      const t = edge === 'start' ? selected.start : selected.end;
      handle.setAttribute('aria-valuemin', '0');
      handle.setAttribute('aria-valuemax', String(Math.round(total / 1e6)));
      handle.setAttribute('aria-valuenow', String(Math.round((t - snap.span.start) / 1e6)));
      handle.setAttribute('aria-valuetext', clock(t - snap.span.start));
    }
    lengthLabel.textContent = clock(selected.end - selected.start);
  }
  function seekToStart() {
    if (snap) video.currentTime = (selected.start - snap.span.start) / 1e6;
  }
  function frame(_now: number, meta: VideoFrameCallbackMetadata) {
    if (!snap || !panel.open) return;
    const at = snap.span.start + meta.mediaTime * 1e6;
    if (!dragging && (at >= selected.end - 20_000 || at < selected.start - 250_000)) seekToStart();
    paint(overlay, card(), at, video);
    head.style.left = fraction(at) * 100 + '%';
    video.requestVideoFrameCallback(frame);
  }
  video.addEventListener('ended', () => { seekToStart(); void video.play().catch(() => {}); });
  // A seek while paused (a trim handle being dragged) may bring no frame callback:
  // repaint the title card and captions for the picture now showing.
  video.addEventListener('seeked', () => {
    if (!snap || !panel.open || !video.paused) return;
    const at = snap.span.start + video.currentTime * 1e6;
    paint(overlay, card(), at, video);
    head.style.left = fraction(at) * 100 + '%';
  });

  // A saved clip is rendered once per selection and reused by Share… and Save.
  const jobKey = () => selected.start + ':' + selected.end + ':' + format + ':' + JSON.stringify(card());
  function prepare() {
    const key = jobKey();
    if (job?.key === key) return job.promise;
    job?.controller.abort();
    const source = snap!, range = { ...selected }, c = card(), shapeOf = format;
    const controller = new AbortController();
    const current: Job = { key, controller, promise: Promise.resolve(new Blob()), progress: 0 };
    const render = (config: VideoEncoderConfig) => renderRange(source, range,
      (ctx, picture, t) => paint(ctx, c, range.start + t * 1e6, picture, shapeOf), done => {
      current.progress = done;
      if (asked && job === current) note.textContent = 'Preparing your clip… ' + Math.round(done * 100) + '%';
    }, controller.signal, config);
    current.promise = (async () => {
      for (const config of encoders(source.fps, SIZES[shapeOf])) {
        if (controller.signal.aborted) break;
        if (!(await VideoEncoder.isConfigSupported(config).catch(() => undefined))?.supported) continue;
        const began = performance.now();
        try {
          const blob = await render(config);
          console.debug('Clip rendered', { encoder: config.hardwareAcceleration ?? 'any', ms: Math.round(performance.now() - began), seconds: (range.end - range.start) / 1e6 });
          return blob;
        } catch (error) {
          if (controller.signal.aborted) throw error;
          console.warn('Clip render failed with', config.hardwareAcceleration ?? 'any', 'encoder', error);
        }
      }
      throw new Error('No encoder rendered the clip');
    })().catch(error => {
      if (controller.signal.aborted) throw error;
      // Without a working decoder, keep the encoded samples as they are.
      console.warn('Clip render failed, saving without the title card', error);
      return copyRange(source, range);
    });
    current.promise.then(blob => { current.blob = blob; }, () => {});
    job = current;
    return current.promise;
  }
  function soon() {
    clearTimeout(later);
    later = window.setTimeout(() => { if (panel.open && !dragging) void prepare().catch(() => {}); }, 900);
  }

  function filename() {
    const c = card();
    return [slug(c.name) || 'robot', c.title ? slug(c.title) : 'clip', ...(format === 'tall' ? ['vertical'] : [])].join('-') + '.mp4';
  }
  function postText() {
    const c = card();
    return c.title
      ? `${c.name} · ${c.title} ${score(c)}, built with PhysicalAI ${TAG}`.replace(/ +,/, ',')
      : `${c.name}, built with PhysicalAI ${TAG}`;
  }
  function download(file: File) {
    if (downloadURL) URL.revokeObjectURL(downloadURL);
    const url = downloadURL = URL.createObjectURL(file);
    const a = document.createElement('a');
    a.href = url;
    a.download = file.name;
    a.click();
    window.setTimeout(() => { if (downloadURL === url) { URL.revokeObjectURL(url); downloadURL = ''; } }, 60_000);
  }
  async function ready(): Promise<File | undefined> {
    waiting = !job?.blob || job.key !== jobKey();
    saveButton.disabled = shareButton.disabled = true;
    if (waiting) note.textContent = 'Preparing your clip…';
    asked = true;
    try {
      const blob = await prepare();
      return new File([blob], filename(), { type: 'video/mp4' });
    } catch (error) {
      if ((error as Error)?.name !== 'AbortError') note.textContent = 'Could not make the clip. Try again.';
      return undefined;
    } finally {
      asked = false;
      saveButton.disabled = shareButton.disabled = false;
    }
  }
  // Popups and the share sheet need a recent click. A long render may outlast it.
  const activated = () => navigator.userActivation?.isActive ?? !waiting;

  saveButton.onclick = async () => {
    const file = await ready();
    if (!file) return;
    download(file);
    note.textContent = `Saved ${file.name} to your Downloads.`;
    done();
  };
  shareButton.onclick = async () => {
    const file = await ready();
    if (!file) return;
    const text = postText();
    if (navigator.canShare?.({ files: [file] })) {
      if (!activated()) { note.textContent = 'Your clip is ready. Press Share… again.'; return; }
      try {
        await navigator.share({ files: [file], text, title: card().title ?? card().name });
        note.textContent = 'Shared.';
        done();
        return;
      } catch (error) {
        if ((error as Error)?.name === 'AbortError') { note.textContent = resting(); return; }
        if ((error as Error)?.name === 'NotAllowedError') { note.textContent = 'Your clip is ready. Press Share… again.'; return; }
      }
    }
    // No file sharing here: save the video and open a ready post to attach it to.
    download(file);
    const post = new URL('https://x.com/intent/post');
    post.searchParams.set('text', text);
    note.textContent = `Saved ${file.name}. Attach the video you just saved to your post. `;
    const link = document.createElement('a');
    link.href = post.href;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
    link.textContent = 'Open the post on X';
    note.append(link);
    if (activated()) window.open(post, '_blank', 'noopener,noreferrer');
    done();
  };

  // Trim handles: drag, or arrows (Shift for 2 s), Home and End.
  function move(edge: 'start' | 'end', to: number) {
    if (!snap) return;
    selected = trim(snap.span, selected, edge, to);
    layout();
    note.textContent = resting();
    soon();
  }
  for (const [edge, handle] of Object.entries(handles) as ['start' | 'end', HTMLButtonElement][]) {
    handle.onpointerdown = event => {
      handle.setPointerCapture(event.pointerId);
      dragging = true;
      video.pause();
    };
    handle.onpointermove = event => {
      if (!dragging || !snap || !handle.hasPointerCapture(event.pointerId)) return;
      const box = track.getBoundingClientRect();
      const f = Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
      move(edge, snap.span.start + f * (snap.span.end - snap.span.start));
      // Scrub to the edge being moved so the person sees where it lands.
      video.currentTime = ((edge === 'start' ? selected.start : selected.end - 100_000) - snap.span.start) / 1e6;
    };
    handle.onpointerup = handle.onpointercancel = () => {
      if (!dragging) return;
      dragging = false;
      seekToStart();
      void video.play().catch(() => {});
    };
    handle.onkeydown = event => {
      const step = event.shiftKey ? 2e6 : 5e5;
      const at = edge === 'start' ? selected.start : selected.end;
      const to = { ArrowLeft: at - step, ArrowDown: at - step, ArrowRight: at + step, ArrowUp: at + step,
        Home: -Infinity, End: Infinity }[event.key];
      if (to === undefined) return;
      event.preventDefault();
      move(edge, to);
      seekToStart();
    };
  }

  /** Open the panel on `range` of `next`, playing at once. */
  function show(next: Snapshot, range: Span, chosen?: Run) {
    // Opening a clip hides any offer's toast. Only that offer's own clip consumes it:
    // another run's offer stays pending and shows when this panel closes.
    clearTimeout(toastTimer);
    toast.hidden = true;
    if (offered?.snap === next) pending = false;
    if (undoable && undoable.snap !== next) { clearTimeout(undoTimer); undoable = undefined; undoToast.hidden = true; }
    job?.controller.abort();
    job = undefined;
    snap = next;
    selected = { ...range };
    run = chosen;
    pickLabel.textContent = run ? run.title + (score(card()) ? ' · ' + score(card()) : '') : '';
    // Say so before someone shares a clip that turns out to be silent.
    note.textContent = resting();
    kept = false;
    discardButton.textContent = 'Discard';
    if (previewURL) URL.revokeObjectURL(previewURL);
    previewURL = URL.createObjectURL(copyRange(next));
    video.src = previewURL;
    if (!panel.open) { panel.showModal(); opened(true); }
    layout();
    seekToStart();
    video.requestVideoFrameCallback(frame);
    // Autoplay with sound can be refused: fall back to a muted loop.
    void video.play().catch(() => { video.muted = true; return video.play(); }).catch(() => {});
    soon();
  }
  panel.addEventListener('close', () => {
    opened(false);
    clearTimeout(later);
    job?.controller.abort();
    job = undefined;
    video.pause();
    video.removeAttribute('src');
    video.load();
    if (previewURL) URL.revokeObjectURL(previewURL);
    previewURL = '';
    const dropped = !kept && snap ? { snap, range: { ...selected }, run } : undefined;
    if (!kept && offered && snap === offered.snap) dropOffer();
    snap = undefined;
    run = undefined;
    button.focus({ preventScroll: true });
    if (dropped) offerUndo(dropped); else showToast();
  });
  // Kept for a few seconds after Discard or Esc, then let go with its pictures.
  const UNDO_MS = 8000;
  let undoable: { snap: Snapshot; range: Span; run?: Run } | undefined, undoTimer = 0;
  function offerUndo(dropped: NonNullable<typeof undoable>) {
    undoable = dropped;
    undoToast.hidden = false;
    clearTimeout(undoTimer);
    undoTimer = window.setTimeout(endUndo, UNDO_MS);
  }
  function endUndo() {
    clearTimeout(undoTimer);
    undoable = undefined;
    undoToast.hidden = true;
    showToast();
  }
  undoToast.querySelector('button')!.onclick = () => {
    const back = undoable;
    // Not endUndo(): a waiting run's offer would flash up only to be covered by the panel.
    clearTimeout(undoTimer);
    undoable = undefined;
    undoToast.hidden = true;
    if (back) show(back.snap, back.range, back.run); else showToast();
  };
  // Once saved or shared, Discard becomes Done. Esc or Discard drops the clip;
  // a stray click on the room does nothing.
  function done() {
    kept = true;
    discardButton.textContent = 'Done';
  }
  discardButton.onclick = () => panel.close();

  // A moment's run, captured while it played, is offered once it ends. Its
  // pictures are kept for a few minutes, or until the next run replaces them.
  let offered: { snap: Snapshot; run: Run } | undefined, pending = false, keepTimer = 0;
  function hideToast() {
    clearTimeout(toastTimer);
    toast.hidden = true;
    pending = false;
  }
  function dropOffer() {
    hideToast();
    clearTimeout(keepTimer);
    offered = undefined;
    delete document.body.dataset.runClip;
    window.dispatchEvent(new CustomEvent('mirror:clip-ready', { detail: { ready: false } }));
  }
  // When the moment player's result card shows its own 🎬 Clip, that is the one place to clip.
  const player = () => [...document.querySelectorAll<HTMLElement>('#moments button')]
    .some(button => button.offsetParent !== null && button.textContent?.includes('🎬'));
  function showToast() {
    // An Undo offer holds the place: the run's offer waits, still pending, until it ends.
    if (!offered || !pending || panel.open || player() || undoable) return;
    const { met, total } = offered.run;
    $<HTMLElement>('span', toast).textContent = !total ? '' : met === total ? `Nice, ${met} of ${total}.` : `${met} of ${total}.`;
    toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(hideToast, 20_000);
  }
  function openOffer() {
    if (!offered) return false;
    const { snap: taken, run: chosen } = offered;
    show(taken, runSpan(taken.span, chosen), chosen);
    return true;
  }
  $<HTMLButtonElement>('.clip-toast-open', toast).onclick = openOffer;
  $<HTMLButtonElement>('[aria-label=Dismiss]', toast).onclick = hideToast;
  // The moment player's 🎬 Clip: {moment, title, score, since, until} in performance.now() ms.
  window.addEventListener('mirror:clip', event => {
    const detail = (event as CustomEvent).detail ?? {};
    const since = Number(detail.since), until = Number(detail.until);
    const run = offered?.run;
    if (!run || run.end === undefined) return;
    // Claim it only for the run we captured: the two spans overlap, give or take 2 s.
    if (Number.isFinite(since) && since > run.end / 1000 + 2000) return;
    if (Number.isFinite(until) && until < run.start / 1000 - 2000) return;
    event.preventDefault();
    openOffer();
  });
  function offer(taken: Snapshot, chosen: Run, announce = true) {
    offered = { snap: taken, run: chosen };
    pending = announce;
    clearTimeout(keepTimer);
    keepTimer = window.setTimeout(dropOffer, 5 * 60_000);
    // Tell the moment player a clip of this run is ready, so its result card can offer it.
    document.body.dataset.runClip = 'ready';
    window.dispatchEvent(new CustomEvent('mirror:clip-ready', { detail: { ready: true, title: chosen.title } }));
    showToast();
  }
  // A new run or room hides an earlier offer's toast. The clip stays for the player's 🎬 Clip.
  function quiet() {
    hideToast();
  }
  window.addEventListener('mirror:place', quiet);
  return { show, offer, quiet };
}

// The clip's title card, burned-in captions and small mark. The panel's preview
// and the saved MP4 draw with this one function, so what you see is what you share.
import type { Cue } from './clip-pick.ts';

export const WIDTH = 1280, HEIGHT = 720;
// Robot lines warm, people's lines blue (as in the Sound pane), the story white.
const CUE_COLOURS = { robot: '#ffe7bf', person: '#d4efff', story: '#f6f7fb' } as const;
export type Card = { name: string; skin?: string; title?: string; met?: number; total?: number; room?: string };

const ease = (x: number) => x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x);
/** How visible the card is t seconds into a clip of `length` seconds. */
export function cardAlpha(t: number, length: number) {
  // Shown in full from the first picture: X, Messages and file browsers use it as the
  // clip's thumbnail, so it should already say whose robot this is and what it did.
  const opening = 1 - ease((t - 3.4) / .5);
  // A long enough clip ends on the result again.
  const closing = length >= 8 ? ease((t - (length - 2.6)) / .4) : 0;
  return Math.max(opening, closing);
}

export function score(card: Card) {
  return card.total ? (card.met === card.total ? '✓ ' : '') + card.met + '/' + card.total : '';
}

function title(ctx: CanvasRenderingContext2D, card: Card, alpha: number) {
  const second = card.title ? card.title + (score(card) ? '  ' + score(card) : '') : card.room ?? '';
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.translate(0, (1 - alpha) * 10);
  ctx.textBaseline = 'alphabetic';
  ctx.font = '650 36px system-ui, sans-serif';
  const nameWidth = ctx.measureText(card.name).width;
  ctx.font = '500 24px system-ui, sans-serif';
  const skin = card.skin ? '  ·  ' + card.skin : '';
  const skinWidth = ctx.measureText(skin).width;
  const secondWidth = ctx.measureText(second).width;
  const width = Math.min(680, Math.max(nameWidth + skinWidth, secondWidth) + 56);
  const height = second ? 116 : 76;
  ctx.fillStyle = '#10151cd6';
  ctx.strokeStyle = '#ffffff36';
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.roundRect(36, 34, width, height, 22);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = '#ffb547';
  ctx.fillRect(36 + 22, 34 + 22, 4, height - 44);
  ctx.fillStyle = '#fffaf2';
  ctx.font = '650 36px system-ui, sans-serif';
  ctx.fillText(card.name, 74, 82, width - 60);
  if (skin) {
    ctx.fillStyle = '#e5d9c6';
    ctx.font = '500 24px system-ui, sans-serif';
    ctx.fillText(skin, 74 + Math.min(nameWidth, width - 60), 82, Math.max(0, width - 60 - nameWidth));
  }
  if (second) {
    ctx.font = '500 24px system-ui, sans-serif';
    ctx.fillStyle = card.total && card.met === card.total ? '#9ef0b8' : '#ffe2b5';
    ctx.fillText(second, 74, 124, width - 60);
  }
  ctx.restore();
}

function mark(ctx: CanvasRenderingContext2D) {
  ctx.save();
  ctx.globalAlpha = .88;
  ctx.font = '600 20px system-ui, sans-serif';
  ctx.textAlign = 'right';
  ctx.textBaseline = 'middle';
  ctx.shadowColor = '#000b';
  ctx.shadowBlur = 6;
  ctx.fillStyle = '#ffffff';
  ctx.fillText('PhysicalAI', WIDTH - 30, HEIGHT - 32);
  const x = WIDTH - 30 - ctx.measureText('PhysicalAI').width - 18;
  ctx.shadowBlur = 0;
  ctx.fillStyle = '#ffb547';
  ctx.beginPath(); ctx.arc(x, HEIGHT - 32, 9, 0, 7); ctx.fill();
  ctx.fillStyle = '#0b0e17';
  ctx.beginPath(); ctx.arc(x, HEIGHT - 32, 4.5, 0, 7); ctx.fill();
  ctx.restore();
}

function caption(ctx: CanvasRenderingContext2D, cue: Cue) {
  ctx.save();
  ctx.font = '500 30px system-ui, sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  const width = Math.min(960, ctx.measureText(cue.text).width + 48);
  ctx.fillStyle = '#111820d0';
  ctx.beginPath(); ctx.roundRect((WIDTH - width) / 2, 584, width, 62, 18); ctx.fill();
  ctx.fillStyle = CUE_COLOURS[cue.who];
  ctx.fillText(cue.text, WIDTH / 2, 616, width - 40);
  ctx.restore();
}

/** Draw the overlay for second t of a clip `length` seconds long onto a 1280×720 context. */
export function drawCard(ctx: CanvasRenderingContext2D, card: Card, t: number, length: number, cue?: Cue) {
  if (cue) caption(ctx, cue);
  mark(ctx);
  const alpha = cardAlpha(t, length);
  if (alpha > 0) title(ctx, card, alpha);
}

// A vertical clip for phones: the whole 16:9 picture stays sharp in the middle,
// over a blurred, darkened fill of itself, with the title above and captions below.
export type Format = 'wide' | 'tall';
export const SIZES: Record<Format, [number, number]> = { wide: [WIDTH, HEIGHT], tall: [HEIGHT, WIDTH] };
const TALL_W = HEIGHT, TALL_H = WIDTH;
const PICTURE_H = Math.round(TALL_W * 9 / 16), PICTURE_Y = Math.round((TALL_H - PICTURE_H) / 2);

function lines(ctx: CanvasRenderingContext2D, text: string, width: number, most: number) {
  const words = text.split(/\s+/), out: string[] = [];
  let line = '';
  for (const word of words) {
    const next = line ? line + ' ' + word : word;
    if (line && ctx.measureText(next).width > width) { out.push(line); line = word; } else line = next;
  }
  if (line) out.push(line);
  return out.slice(-most);
}

// Made on first use, so this module also loads where there is no document (unit tests).
let tiny: HTMLCanvasElement | undefined;

function tall(ctx: CanvasRenderingContext2D, source: CanvasImageSource, card: Card, cue?: Cue) {
  // The fill: the middle of the same picture shrunk to a few pixels and stretched
  // back over the frame, which blurs it at almost no cost, then dimmed.
  const crop = HEIGHT * 9 / 16;
  if (!tiny) { tiny = document.createElement('canvas'); tiny.width = 18; tiny.height = 32; }
  tiny.getContext('2d')!.drawImage(source, (WIDTH - crop) / 2, 0, crop, HEIGHT, 0, 0, tiny.width, tiny.height);
  ctx.save();
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(tiny, 0, 0, TALL_W, TALL_H);
  ctx.restore();
  ctx.fillStyle = '#0b0e17a6';
  ctx.fillRect(0, 0, TALL_W, TALL_H);
  ctx.drawImage(source, 0, PICTURE_Y, TALL_W, PICTURE_H);
  // The title stays for the whole clip: on a phone it is the headline.
  ctx.save();
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.fillStyle = '#fffaf2';
  ctx.font = '700 56px system-ui, sans-serif';
  ctx.fillText(card.name, TALL_W / 2, 250, TALL_W - 80);
  ctx.font = '500 30px system-ui, sans-serif';
  if (card.skin) {
    ctx.fillStyle = '#e5d9c6';
    ctx.fillText(card.skin, TALL_W / 2, 300, TALL_W - 80);
  }
  const second = card.title ? card.title + (score(card) ? '  ' + score(card) : '') : card.room ?? '';
  if (second) {
    ctx.font = '600 34px system-ui, sans-serif';
    ctx.fillStyle = card.total && card.met === card.total ? '#9ef0b8' : '#ffe2b5';
    ctx.fillText(second, TALL_W / 2, card.skin ? 360 : 312, TALL_W - 80);
  }
  if (cue) {
    ctx.font = '500 36px system-ui, sans-serif';
    ctx.fillStyle = CUE_COLOURS[cue.who];
    lines(ctx, cue.text, TALL_W - 100, 3).forEach((line, i) => ctx.fillText(line, TALL_W / 2, PICTURE_Y + PICTURE_H + 90 + i * 50));
  }
  // The small mark, centred near the foot.
  ctx.font = '600 26px system-ui, sans-serif';
  const word = ctx.measureText('PhysicalAI').width;
  const x = TALL_W / 2 + 16;
  ctx.globalAlpha = .9;
  ctx.fillStyle = '#ffffff';
  ctx.fillText('PhysicalAI', x, TALL_H - 90);
  ctx.fillStyle = '#ffb547';
  ctx.beginPath(); ctx.arc(x - word / 2 - 22, TALL_H - 99, 11, 0, 7); ctx.fill();
  ctx.fillStyle = '#0b0e17';
  ctx.beginPath(); ctx.arc(x - word / 2 - 22, TALL_H - 99, 5.5, 0, 7); ctx.fill();
  ctx.restore();
}

/** Paint one finished picture of the clip: the room from `source` plus its overlay. */
export function compose(ctx: CanvasRenderingContext2D, format: Format, source: CanvasImageSource | undefined,
  card: Card, t: number, length: number, cue?: Cue) {
  if (format === 'tall') { if (source) tall(ctx, source, card, cue); return; }
  if (source) ctx.drawImage(source, 0, 0, WIDTH, HEIGHT);
  drawCard(ctx, card, t, length, cue);
}

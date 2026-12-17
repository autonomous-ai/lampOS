// The clip's title card, burned-in captions and small mark. The panel's preview
// and the saved MP4 draw with this one function, so what you see is what you share.
import type { Cue } from './clip-pick.ts';

export const WIDTH = 1280, HEIGHT = 720;
export type Card = { name: string; skin?: string; title?: string; met?: number; total?: number; room?: string };

const ease = (x: number) => x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x);
/** How visible the card is t seconds into a clip of `length` seconds. */
export function cardAlpha(t: number, length: number) {
  const opening = ease(t / .4) * (1 - ease((t - 3.4) / .5));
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
  ctx.fillStyle = cue.who === 'robot' ? '#ffe7bf' : '#d4efff';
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

import { readCatalog, type Skin } from './catalog.ts';

/** Decoded pictures of photo skins, by their data URL. */
export const photos = new Map<string, HTMLImageElement>();
export async function loadPhoto(url: string) {
  if (photos.has(url)) return;
  const image = new Image();
  image.src = url;
  await image.decode();
  photos.set(url, image);
}

export const catalog = readCatalog(Object.values(import.meta.glob('./skins/*.json', { eager: true, import: 'default' })));

/** Canvas coordinates are independent of resolution so swatches match the model. */
export function drawTile(skin: Skin, size = 512) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const c = canvas.getContext('2d')!;
  c.scale(size / 512, size / 512);
  let seed = skin.seed;
  const random = () => ((seed = Math.imul(1664525, seed) + 1013904223 >>> 0) / 4294967296);
  const colors = skin.colors;
  c.fillStyle = colors[0];
  c.fillRect(0, 0, 512, 512);
  const tau = Math.PI * 2;
  const ink = (i: number) => colors[1 + i % (colors.length - 1)];
  const dot = (x: number, y: number, r: number) => {
    c.beginPath();
    c.arc(x, y, r, 0, tau);
    c.fill();
  };
  // Repeat over edges, including the corners, for seamless wrapping.
  function repeat(draw: () => void) {
    const start = seed;
    for (const x of [-512, 0, 512]) for (const y of [-512, 0, 512]) {
      seed = start;
      c.save();
      c.translate(x, y);
      draw();
      c.restore();
    }
  }
  switch (skin.pattern) {
    case 'brushed':
    case 'grain':
    case 'veins': {
      const wood = skin.pattern === 'grain';
      const metal = skin.pattern === 'brushed';
      repeat(() => {
        for (let i = 0; i < (metal ? 650 : wood ? 135 : 18); i++) {
          const y = random() * 512;
          c.strokeStyle = ink(i);
          c.lineWidth = metal ? 1 : 1 + random() ** 4 * 9;
          c.globalAlpha = .08 + random() * .45;
          c.beginPath();
          for (let x = 0; x <= 512; x += metal ? 512 : 4) {
            const a = tau * x / 512;
            const curl = 17 * Math.sin(a + y * .012) + 4 * Math.sin(3 * a + y * .03);
            const offset = metal ? 0 : wood ? curl : -x + 2 * curl + 3 * Math.sin(13 * a) + random() * 6;
            c.lineTo(x, y + offset);
          }
          c.stroke();
        }
      });
      break;
    }
    case 'foil': {
      const g = c.createLinearGradient(0, 0, 256, 256);
      [...colors, colors[0]].forEach((color, i) => g.addColorStop(i / colors.length, color));
      // Two mirrored bands meet at the tile edges.
      for (let x = 0; x < 2; x++) for (let y = 0; y < 2; y++) {
        c.save();
        c.translate(x * 512, y * 512);
        c.scale(x ? -1 : 1, y ? -1 : 1);
        c.fillStyle = g;
        c.fillRect(0, 0, 256, 256);
        c.restore();
      }
      break;
    }
    case 'stripes':
      colors.slice(1).forEach((color, i) => {
        c.strokeStyle = color;
        c.lineWidth = 34;
        c.beginPath();
        for (let x = 0; x <= 512; x += 4) c.lineTo(x, 136 + 34*i + 65*Math.sin(tau*x/512));
        c.stroke();
      });
      break;
    case 'pixel':
      for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
        const row = (y + Math.round(2 * Math.sin(tau*x/16)) + 16) % 8;
        c.fillStyle = ink(row);
        if (row < 3 || random() < .14) c.fillRect(32*x, 32*y, 32, 32);
      }
      break;
    case 'stars':
      repeat(() => {
        for (let i = 0; i < 14; i++) {
          const x = random()*512, y = x + random()*170 - 85;
          const g = c.createRadialGradient(x, y, 0, x, y, 165);
          g.addColorStop(0, ink(i % (colors.length - 2)) + 'dd');
          g.addColorStop(1, colors[0] + '00');
          c.fillStyle = g;
          dot(x, y, 165);
        }
        c.fillStyle = colors.at(-1)!;
        for (let i = 0; i < 320; i++) {
          const x = random()*512, y = random()*512;
          dot(x, y, 1 + 3 * random() ** 4);
          if (i < 8) {
            c.fillRect(x-9, y-1, 18, 2);
            c.fillRect(x-1, y-9, 2, 18);
          }
        }
      });
      break;
    case 'spray':
      repeat(() => {
        for (let i = 0; i < 13; i++) {
          c.save();
          c.translate(random()*512, random()*512);
          c.rotate(random()*tau);
          c.lineCap = 'round';
          c.lineWidth = 6 + random()*24;
          c.fillStyle = c.strokeStyle = ink(i);
          c.beginPath();
          c.moveTo(-120, 20);
          c.lineTo(26, -60);
          c.lineTo(-20, 35);
          c.quadraticCurveTo(60, -30, 140, 10);
          c.stroke();
          for (let j = 0; j < 55; j++) dot(random()*190-95, random()*100-50, random()*4);
          c.restore();
        }
      });
      break;
    case 'petals':
      for (let i = 0; i < 16; i++) {
        c.save();
        c.translate(64 + i%4*128, 64 + Math.floor(i/4)*128);
        c.rotate(random()*tau);
        c.fillStyle = ink(i % 2);
        for (let k = 0; k < 6; k++) {
          c.rotate(tau/6);
          c.beginPath();
          c.ellipse(34, 0, 19 + random()*8, 9 + random()*6, .18, 0, tau);
          c.fill();
        }
        c.fillStyle = colors.at(-1)!;
        dot(0, 0, 10);
        c.restore();
      }
      break;
    case 'waves':
      for (let row = 0; row <= 9; row++) for (let col = -1; col <= 4; col++) {
        const x = 128*col + 64*(row%2), y = 64*row;
        c.fillStyle = colors[0];
        dot(x, y, 84);
        c.lineWidth = 5;
        for (let i = 0; i < 7; i++) {
          c.strokeStyle = ink(i);
          c.beginPath();
          c.arc(x, y, 78 - i*11, Math.PI, tau);
          c.stroke();
        }
      }
      break;
    case 'weave':
      for (let y = 0; y < 512; y += 8) for (let x = 0; x < 512; x += 8) {
        const warp = (x+y)%16 === 0;
        const band = (warp ? x : y)%128;
        if (band >= 80) continue;
        c.fillStyle = ink(band < 48 ? 0 : band < 64 ? 1 : 2);
        c.fillRect(x, y, warp ? 6 : 8, warp ? 8 : 6);
      }
      break;
    case 'photo': {
      // Four mirrored copies make any picture tile without seams.
      const image = photos.get(skin.image ?? '');
      if (image) for (const [x, y] of [[1, 1], [-1, 1], [1, -1], [-1, -1]]) {
        c.save();
        c.translate(256, 256);
        c.scale(x, y);
        c.drawImage(image, 0, 0, 256, 256);
        c.restore();
      }
      break;
    }
    case 'chips':
      for (let i = 0; i < 300; i++) {
        c.save();
        const r = 3 + random() ** 2 * 17;
        c.translate(r + random() * (512 - 2*r), r + random() * (512 - 2*r));
        c.rotate(random() * Math.PI);
        c.fillStyle = colors[1 + i % (colors.length - 1)];
        c.beginPath();
        c.moveTo(-r, -r * .23);
        c.lineTo(.4*r, -.7*r);
        c.lineTo(r, .3*r);
        c.lineTo(-.55*r, .8*r);
        c.fill();
        c.restore();
      }
  }
  return canvas;
}

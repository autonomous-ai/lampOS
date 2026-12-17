// node scripts/daylight.mjs brown_photostudio_02_1k.hdr
// Downsample in linear light before encoding the RGBE panorama for the lamp.
import { readFileSync, writeFileSync } from 'node:fs';
import { HDRLoader } from 'three/examples/jsm/loaders/HDRLoader.js';
import { FloatType } from 'three';

const { width, height, data } = new HDRLoader().setDataType(FloatType).parse(Uint8Array.from(readFileSync(process.argv[2])).buffer);
if (width !== 1024 || height !== 512) throw Error('Expected a 1K equirectangular panorama');
const parts = [Buffer.from('#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 64 +X 128\n')];
for (let y = 0; y < 64; y++) {
  const row = Buffer.alloc(512);
  for (let x = 0; x < 128; x++) {
    const rgb = [0, 0, 0];
    for (let dy = 0; dy < 8; dy++) for (let dx = 0; dx < 8; dx++) {
      const i = ((8 * y + dy) * width + 8 * x + dx) * 4;
      for (let c = 0; c < 3; c++) rgb[c] += data[i+c] / 64;
    }
    const exponent = Math.ceil(Math.log2(Math.max(...rgb)));
    if (!Number.isFinite(exponent)) continue;
    for (let c = 0; c < 3; c++) row[128*c+x] = Math.round(255 * rgb[c] / 2 ** exponent);
    row[384+x] = exponent + 128;
  }
  parts.push(Buffer.from([2, 2, 0, 128]));
  for (let i = 0; i < row.length; i += 128) parts.push(Buffer.from([128]), row.subarray(i, i+128));
}
writeFileSync('public/daylight.hdr', Buffer.concat(parts));

// Make a room's gallery picture: node scripts/room-picture.mjs <room id> public/rooms/<room id>.jpg
// Needs Mirror built (npm run build) and served at 127.0.0.1:8898 (.venv/bin/python dev/fake_bridge.py --port 8898).
// It renders on this computer's GPU with every pane and control hidden, then saves a 640 x 400 JPEG.
import { chromium } from '@playwright/test';
import sharp from 'sharp';
const [room, out] = process.argv.slice(2);
const b = await chromium.launch({ channel: 'chrome', args: ['--enable-gpu', '--use-angle=metal', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 });
await p.goto(`http://127.0.0.1:8898/?room=${room}`);
await p.evaluate(() => window.mirror.ready);
await p.waitForFunction(r => document.querySelector('#stage')?.dataset.place === r, room, { timeout: 30000 });
await p.keyboard.press('t');
await p.addStyleTag({ content: 'body > *:not(main), #devices, #replay-actions, #bar, #panels, .toast, #captions-float { visibility: hidden !important; }' });
await p.waitForTimeout(5000);
const png = await p.locator('#stage').screenshot();
await sharp(png).resize(640, 400, { fit: 'cover' }).jpeg({ quality: 80, mozjpeg: true }).toFile(out);
await b.close();

// Offline runtime. Only the artist's build needs Chrome, the asset checkout and Basis Universal.
import { motion } from './person-motion.mjs';
import { clips } from './person-clips.mjs';
import { chromium } from '@playwright/test';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS, KHRTextureBasisu } from '@gltf-transform/extensions';
import { meshopt, prune, resample } from '@gltf-transform/functions';
import { MeshoptEncoder } from 'meshoptimizer';

const revision = '1435345c66da752e0e7a3b6cbae2c09bb1766c98';
const maker = resolve(process.env.AVATAR_MAKER || '.model/maker');
mkdirSync('.model', { recursive: true });
if (!existsSync(maker)) {
  execFileSync('git', ['init', maker]);
  execFileSync('git', ['-C', maker, 'fetch', '--depth=1', 'https://github.com/ffunch/vrm-avatar-maker.git', revision]);
  execFileSync('git', ['-C', maker, 'checkout', '--detach', revision]);
}
if (execFileSync('git', ['-C', maker, 'rev-parse', 'HEAD']).toString().trim() !== revision)
  throw Error('Wrong avatar maker revision');
// The art direction's owner at the desk: a plain knit top, trousers and simple
// short hair, all CC0 pieces listed in the maker's ASSETS.md.
const look = {
  skin: { tone: .26, color: null },
  hair: { style: process.env.PERSON_HAIR || 'short04', color: '#2f211b' },
  outfit: null, top: 'toigo_fisherman_sweater', bottom: 'toigo_wool_pants', shoes: 'shoes02',
  ...JSON.parse(process.env.PERSON_LOOK || '{}'),
};
// Dye the top and trousers, keeping each texture's knit and folds.
// The top is dyed a light neutral: Mirror tints it per person (sage by default, a scene's colour otherwise).
const topBase = '#d6d0c4';
const dye = { [look.top]: topBase, [look.bottom]: process.env.PERSON_BOTTOM || '#3b3a38' };
await MeshoptEncoder.ready;
const io = () => new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });
let dyed;
const browser = await chromium.launch({ channel: 'chrome', args: ['--enable-unsafe-swiftshader'] });
try {
  const page = await browser.newPage();
  await page.route('**/*', route => {
    const { origin, pathname } = new URL(route.request().url());
    const path = maker + '/web' + pathname;
    if (origin !== 'http://localhost' || !existsSync(path)) return route.abort();
    return route.fulfill({ path });
  });
  await page.goto('http://localhost/editor/index.html');
  await page.waitForFunction(() => window.avatarEditor);
  await page.exposeFunction('saveModel', data => writeFileSync('.model/person.glb', Buffer.from(data, 'base64')));
  await page.evaluate(async look => {
    const editor = window.avatarEditor;
    await editor.applyRecipe({ ...structuredClone(editor.recipe), ...look });
    const reader = new FileReader();
    reader.readAsDataURL(new Blob([await editor.exportVRM()]));
    await new Promise(done => reader.onload = done);
    await window.saveModel(reader.result.split(',')[1]);
  }, look);
  const recolor = (image, color) => page.evaluate(async ([data, color]) => {
    const bitmap = await createImageBitmap(await (await fetch('data:image/jpeg;base64,' + data)).blob());
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = canvas.getContext('2d');
    ctx.drawImage(bitmap, 0, 0);
    const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const px = pixels.data, tint = [1, 3, 5].map(i => parseInt(color.slice(i, i + 2), 16));
    let mean = 0;
    for (let i = 0; i < px.length; i += 4) mean += .2126*px[i] + .7152*px[i+1] + .0722*px[i+2];
    mean /= px.length / 4;
    for (let i = 0; i < px.length; i += 4) {
      const shade = (.2126*px[i] + .7152*px[i+1] + .0722*px[i+2]) / mean;
      for (let c = 0; c < 3; c++) px[i+c] = Math.min(255, tint[c] * shade);
    }
    ctx.putImageData(pixels, 0, 0);
    const blob = await canvas.convertToBlob({ type: 'image/png' });
    return btoa(Array.from(new Uint8Array(await blob.arrayBuffer()), b => String.fromCharCode(b)).join(''));
  }, [Buffer.from(image).toString('base64'), color]).then(b64 => Buffer.from(b64, 'base64'));
  const doc = await io().read('.model/person.glb');
  for (const material of doc.getRoot().listMaterials()) {
    const texture = material.getBaseColorTexture();
    if (dye[material.getName()] && texture)
      texture.setImage(await recolor(texture.getImage(), dye[material.getName()])).setMimeType('image/png');
  }
  dyed = doc;
} finally {
  await browser.close();
}
const doc = dyed;
const root = doc.getRoot();
root.listScenes()[0].setExtras({ motion: await motion(), clips: await clips(doc), topBase });
// The exporter masks body triangles under clothing. Drop unused expressions
// too, including the copies attached to accessories in the full avatar.
for (const mesh of root.listMeshes()) {
  const names = mesh.getExtras().targetNames ?? [];
  const keep = name => /^(eyeBlink|jawOpen|mouthSmile)/.test(name) && mesh.getName() !== 'short02';
  for (const prim of mesh.listPrimitives()) {
    prim.listTargets().forEach((target, i) => { if (!keep(names[i])) prim.removeTarget(target); });
  }
  mesh.setExtras({ targetNames: names.filter(keep) });
  mesh.setWeights(mesh.getWeights().filter((_, i) => keep(names[i])));
}
// The trousers' waistband rises above the sweater's hem and pokes through the knit when the body bends.
// The sweater always covers it, so drop the trouser triangles a few centimetres above the hem.
{
  const meshOf = name => root.listMeshes().find(m => m.getName() === name)?.listPrimitives()[0];
  const top = meshOf(look.top), bottom = meshOf(look.bottom);
  if (top && bottom) {
    const ys = top.getAttribute('POSITION').getArray().filter((_, i) => i % 3 === 1);
    let hem = Infinity;
    for (const y of ys) hem = Math.min(hem, y);
    const position = bottom.getAttribute('POSITION'), index = bottom.getIndices();
    const keep = [];
    const at = [0, 0, 0];
    const high = v => position.getElement(v, at)[1] > hem + .04;
    for (let i = 0; i < index.getCount(); i += 3) {
      const tri = [index.getScalar(i), index.getScalar(i + 1), index.getScalar(i + 2)];
      if (!tri.every(high)) keep.push(...tri);
    }
    index.setArray(new Uint32Array(keep));
  }
}
doc.createExtension(KHRTextureBasisu).setRequired(true);
for (const texture of root.listTextures()) {
  const path = '.model/map.' + (texture.getMimeType() === 'image/png' ? 'png' : 'jpg');
  writeFileSync(path, texture.getImage());
  const material = root.listMaterials().find(m => m.getBaseColorTexture() === texture);
  const name = material.getName();
  const size = String(name === 'body' || name === look.top || name === look.bottom ? 1024
    : name === look.hair.style ? 768 : name === look.shoes ? 512 : /^(tongue|teeth)/.test(name) ? 128 : 256);
  execFileSync('.model/node_modules/.bin/basisu-' + process.platform + '-' + process.arch,
    ['-ktx2', '-mipmap', '-q', '200', '-resample', size, size, '-file', path, '-output_file', '.model/map.ktx2']);
  texture.setImage(readFileSync('.model/map.ktx2')).setMimeType('image/ktx2');
}
await doc.transform(resample({ tolerance: 2e-3 }), prune(), meshopt({ encoder: MeshoptEncoder, level: 'medium' }));
await io().write(process.env.PERSON_OUT || 'public/person.glb', doc);

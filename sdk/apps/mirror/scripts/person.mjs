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
// The people, all CC0 pieces listed in the maker's ASSETS.md. The owner (the art direction's person at the desk)
// ships as person.glb; the others as people/<id>.glb, each loaded only when a scene asks for that look. Every top is
// dyed a light neutral so Mirror can tint it per person (`topColor` by default, a scene's colour otherwise).
const topBase = '#d6d0c4';
export const LOOKS = {
  owner: { out: 'public/person.glb', topColor: '#46503f', bottomColor: '#3b3a38', recipe: {
    skin: { tone: .26, color: null }, hair: { style: 'short04', color: '#2f211b' },
    outfit: null, top: 'toigo_fisherman_sweater', bottom: 'toigo_wool_pants', shoes: 'shoes02' } },
  ana: { topColor: '#b5653f', bottomColor: '#2e2c2a', recipe: {
    body: { gender: 0, age: .58, muscle: .5, weight: .5, race: { african: .8, asian: 0, caucasian: .2 } },
    skin: { tone: .72, color: null }, eyes: 'brown', hair: { style: 'toigo_curled_under_bob', color: '#1d1a18' },
    eyebrows: 'eyebrow006', outfit: null, top: 'toigo_basic_tucked_t-shirt', bottom: 'toigo_wool_pants', shoes: 'toigo_ankle_boots_female' } },
  ben: { topColor: '#46607a', bottomColor: '#5b5447', recipe: {
    body: { gender: 1, age: .62, muscle: .55, weight: .6, race: { african: .25, asian: .1, caucasian: .65 } },
    skin: { tone: .38, color: null }, eyes: 'brownlight', hair: { style: 'short03', color: '#3a281d' }, beard: 'beard_short',
    outfit: null, top: 'namuhekam_male_polo_shirt', bottom: 'cortu_cargo_pants', shoes: 'shoes01' } },
  kim: { topColor: '#c9b48a', bottomColor: '#2b2d33', recipe: {
    body: { gender: 0, age: .45, muscle: .45, weight: .42, race: { african: 0, asian: .9, caucasian: .1 } },
    skin: { tone: .14, color: null }, eyes: 'brown', hair: { style: 'ponytail01', color: '#1d1a18' }, eyebrows: 'eyebrow003',
    outfit: null, top: 'toigo_fisherman_sweater', bottom: 'toigo_wool_pants', shoes: 'toigo_mj_cloth_shoes' } },
  elder: { topColor: '#7b6a58', bottomColor: '#4a4a4c', recipe: {
    body: { gender: 1, age: .86, muscle: .4, weight: .58, race: { african: 0, asian: .05, caucasian: .95 } },
    skin: { tone: .08, color: null }, eyes: 'blue', hair: { style: 'short01', color: '#8e8a86' }, eyebrowHeight: .7,
    glasses: 'spamrakuen_tbm_glasses_frames_01', outfit: null, top: 'toigo_fisherman_sweater', bottom: 'toigo_wool_pants', shoes: 'shoes01' } },
  ren: { topColor: '#2f3f56', bottomColor: '#5a5650', recipe: {
    body: { gender: 1, age: .5, muscle: .5, weight: .45, race: { african: 0, asian: .9, caucasian: .1 } },
    skin: { tone: .2, color: null }, eyes: 'brown', hair: { style: 'short03', color: '#1d1a18' }, eyebrows: 'eyebrow004',
    outfit: null, top: 'elvs_crude_t-shirt_male', bottom: 'toigo_wool_pants', shoes: 'shoes03' } },
  teen: { topColor: '#e0a33a', bottomColor: '#3a4a6a', recipe: {
    body: { gender: .45, age: .1875, muscle: .35, weight: .3, race: { african: .15, asian: .25, caucasian: .6 } },
    skin: { tone: .25, color: null }, eyes: 'brown', hair: { style: 'ponytail01', color: '#3a281d' }, eyebrows: 'eyebrow002',
    // A straight-cut T-shirt: the women's one is shaped for an adult.
    outfit: null, top: 'elvs_crude_t-shirt_male', bottom: 'cortu_cargo_pants', shoes: 'shoes06' } },
  young: { topColor: '#d9d4ca', bottomColor: '#3c4a3a', recipe: {
    body: { gender: 0, age: .38, muscle: .45, weight: .4, race: { african: .1, asian: .2, caucasian: .7 } },
    skin: { tone: .22, color: null }, eyes: 'green', hair: { style: 'toigo_inverted_bob', color: '#6f3420' },
    outfit: null, top: 'joepal_crude_t-shirt_female', bottom: 'cortu_cargo_pants', shoes: 'shoes06' } },
};
await MeshoptEncoder.ready;
const io = () => new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });
const only = process.env.PERSON_ONLY?.split(',');
const sampled = await motion();
mkdirSync('public/people', { recursive: true });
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
  // Every look starts from the maker's defaults, never from the look before it.
  await page.evaluate(() => { window.defaultRecipe = structuredClone(window.avatarEditor.recipe); });
  await page.exposeFunction('saveModel', data => writeFileSync('.model/person.glb', Buffer.from(data, 'base64')));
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
  for (const [id, { out, topColor, bottomColor, recipe: look }] of Object.entries(LOOKS)) {
    if (only && !only.includes(id)) continue;
    await page.evaluate(async look => {
      const editor = window.avatarEditor;
      const base = structuredClone(window.defaultRecipe);
      await editor.applyRecipe({ ...base, ...look, body: { ...base.body, ...look.body } });
      const reader = new FileReader();
      reader.readAsDataURL(new Blob([await editor.exportVRM()]));
      await new Promise(done => reader.onload = done);
      await window.saveModel(reader.result.split(',')[1]);
    }, look);
    const doc = await io().read('.model/person.glb');
    const dye = { [look.top]: topBase, [look.bottom]: bottomColor };
    for (const material of doc.getRoot().listMaterials()) {
      const texture = material.getBaseColorTexture();
      if (dye[material.getName()] && texture)
        texture.setImage(await recolor(texture.getImage(), dye[material.getName()])).setMimeType('image/png');
    }
    await finish(doc, look, id === 'owner' ? 1024 : 512);
    doc.getRoot().listScenes()[0].setExtras({ motion: sampled, clips: await clips(doc), topBase, topColor, look: id });
    await doc.transform(resample({ tolerance: 2e-3 }), prune(), meshopt({ encoder: MeshoptEncoder, level: 'medium' }));
    await io().write(out ?? `public/people/${id}.glb`, doc);
    console.log(id, out ?? `public/people/${id}.glb`);
  }
} finally {
  await browser.close();
}

async function finish(doc, look, large) {
  const root = doc.getRoot();
  // The exporter masks body triangles under clothing. Keep the blinks, smile, brows and the visemes speech.ts uses;
  // drop the other expressions
  // too, including the copies attached to hair and glasses in the full avatar.
  for (const mesh of root.listMeshes()) {
    const names = mesh.getExtras().targetNames ?? [];
    const keep = name => /^(eyeBlink|jawOpen|mouthSmile|mouthPress|browInnerUp|browOuterUp|aa_02|ey_eh_uh_04|y_iy_ih_ix_06|ow_08|w_uw_07)/.test(name) && mesh.getName() !== look.hair.style && mesh.getName() !== look.glasses;
    for (const prim of mesh.listPrimitives()) {
      prim.listTargets().forEach((target, i) => { if (!keep(names[i])) prim.removeTarget(target); });
    }
    mesh.setExtras({ targetNames: names.filter(keep) });
    mesh.setWeights(mesh.getWeights().filter((_, i) => keep(names[i])));
  }
  // The trousers' waistband rises above the top's hem and pokes through it when the body bends.
  // The top always covers it, so drop the trouser triangles a few centimetres above the hem.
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
  doc.createExtension(KHRTextureBasisu).setRequired(true);
  for (const texture of root.listTextures()) {
    const path = '.model/map.' + (texture.getMimeType() === 'image/png' ? 'png' : 'jpg');
    writeFileSync(path, texture.getImage());
    const material = root.listMaterials().find(m => m.getBaseColorTexture() === texture);
    const name = material.getName();
    const size = String(name === 'body' || name === look.top || name === look.bottom ? large
      : name === look.hair.style ? large * 3 / 4 : name === look.shoes || /^eyebrow/.test(name) ? large / 2 : /^(tongue|teeth)/.test(name) ? 128 : 256);
    execFileSync('.model/node_modules/.bin/basisu-' + process.platform + '-' + process.arch,
      ['-ktx2', '-mipmap', '-q', '200', '-resample', size, size, '-file', path, '-output_file', '.model/map.ktx2']);
    texture.setImage(readFileSync('.model/map.ktx2')).setMimeType('image/ktx2');
  }
}

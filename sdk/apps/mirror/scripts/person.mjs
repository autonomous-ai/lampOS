// Offline runtime. Only the artist's build needs Chrome, the asset checkout and Basis Universal.
import { motion } from './person-motion.mjs';
import { chromium } from '@playwright/test';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS, KHRTextureBasisu } from '@gltf-transform/extensions';
import { meshopt, prune } from '@gltf-transform/functions';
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
  await page.evaluate(async () => {
    const editor = window.avatarEditor;
    const recipe = structuredClone(editor.recipe);
    recipe.skin.tone = .26;
    recipe.hair.color = '#38241e';
    await editor.applyRecipe(recipe);
    const reader = new FileReader();
    reader.readAsDataURL(new Blob([await editor.exportVRM()]));
    await new Promise(done => reader.onload = done);
    await window.saveModel(reader.result.split(',')[1]);
  });
} finally {
  await browser.close();
}
await MeshoptEncoder.ready;
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });
const doc = await io.read('.model/person.glb');
const root = doc.getRoot();
root.listScenes()[0].setExtras({ motion: await motion() });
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
doc.createExtension(KHRTextureBasisu).setRequired(true);
for (const texture of root.listTextures()) {
  const path = '.model/map.' + (texture.getMimeType() === 'image/png' ? 'png' : 'jpg');
  writeFileSync(path, texture.getImage());
  const material = root.listMaterials().find(m => m.getBaseColorTexture() === texture);
  const size = String(({ body: 1024, male_casualsuit04: 1024, short02: 768,
    shoes02: 512, tongue01: 128, teeth_front: 128 })[material.getName()] ?? 256);
  execFileSync('.model/node_modules/.bin/basisu-' + process.platform + '-' + process.arch,
    ['-ktx2', '-mipmap', '-q', '200', '-resample', size, size, '-file', path, '-output_file', '.model/map.ktx2']);
  texture.setImage(readFileSync('.model/map.ktx2')).setMimeType('image/ktx2');
}
await doc.transform(prune(), meshopt({ encoder: MeshoptEncoder, level: 'medium' }));
await io.write('public/person.glb', doc);

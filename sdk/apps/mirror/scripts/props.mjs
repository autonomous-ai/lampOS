// Prepare a single offline room from the 1K glTF originals listed in README.
// Usage: node scripts/props.mjs <source directory>
import { NodeIO, Document, getBounds } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';
import { dedup, mergeDocuments, meshopt, prune, simplify, unpartition, weld } from '@gltf-transform/functions';
import { MeshoptEncoder, MeshoptSimplifier } from 'meshoptimizer';
import sharp from 'sharp';
import { join } from 'node:path';

await Promise.all([MeshoptEncoder.ready, MeshoptSimplifier.ready]);
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({'meshopt.encoder': MeshoptEncoder});
const room = new Document();
const scene = room.createScene('Morning');
const sizes = {
  wooden_table_02: 512, classic_laptop: 384, mug: 128, potted_plant_04: 256,
  dining_chair_02: 128, hanging_picture_frame_02: 256, binder_notebook: 192, book_encyclopedia_set_01: 192,
};
for (const [name, size] of Object.entries(sizes)) {
  const path = name === 'mug' ? 'mug.glb' : join(name, name+'.gltf');
  const doc = await io.read(join(process.argv[2], path));
  const root = doc.getRoot();
  for (const node of root.listNodes()) {
    if (name === 'binder_notebook' && !node.getName().endsWith('closed')) node.dispose();
    if (name === 'book_encyclopedia_set_01' && !/book0[12]$/.test(node.getName())) node.dispose();
  }
  for (const mesh of root.listMeshes()) for (const prim of mesh.listPrimitives()) {
    if (prim.getMaterial()?.getName().endsWith('_glass')) prim.dispose();
    else prim.setAttribute('TANGENT', null);
  }
  for (const mat of root.listMaterials()) {
    mat.setOcclusionTexture(null).setMetallicRoughnessTexture(null).setNormalTexture(null)
      .setMetallicFactor(0).setRoughnessFactor(name === 'mug' ? 0.24 : 0.65);
  }
  await doc.transform(prune(), weld(), simplify({ simplifier: MeshoptSimplifier, ratio: 0.18, error: 0.008 }));
  for (const texture of root.listTextures()) {
    const bytes = await sharp(texture.getImage()).resize({width:size, height:size,fit:'inside'}).webp({quality:72}).toBuffer();
    texture.setImage(bytes).setMimeType('image/webp').setURI('');
  }
  const {min,max} = getBounds(root.listScenes()[0]);
  const map = mergeDocuments(room,doc);
  const old = map.get(root.listScenes()[0]);
  const parent = room.createNode(name + '_origin');
  for (const child of old.listChildren()) parent.addChild(child);
  old.dispose();
  parent.setTranslation([-(min[0]+max[0])/2,-min[1],-(min[2]+max[2])/2]);
  scene.addChild(room.createNode(name+'_prop').addChild(parent));
}
room.createExtension(ALL_EXTENSIONS.find(ext=>ext.EXTENSION_NAME==='EXT_texture_webp')).setRequired(true);
await room.transform(unpartition(), dedup(), prune(), meshopt({encoder:MeshoptEncoder,level:'high'}));
await io.write('public/room.glb',room);

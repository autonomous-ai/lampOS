// Prepare the open office (team desk), meeting room, kitchen counter, bedside table and living room packs from Poly Haven's CC0 1K originals.
// Usage: node scripts/rooms-office.mjs <source directory>
// The source directory holds one folder per model (<id>/<id>.gltf with its buffer and
// textures), one folder per texture (<id>/Diffuse.jpg, nor_gl.jpg, Rough.jpg) and the
// HDRIs as <id>_1k.hdr. README lists every asset. The outputs in public/rooms are committed.
import { NodeIO, Document, getBounds } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';
import { dedup, mergeDocuments, meshopt, prune, simplify, unpartition, weld } from '@gltf-transform/functions';
import { MeshoptEncoder, MeshoptSimplifier } from 'meshoptimizer';
import { HDRLoader } from 'three/examples/jsm/loaders/HDRLoader.js';
import { FloatType } from 'three';
import sharp from 'sharp';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const source = process.argv[2];
if (!source) throw Error('Usage: node scripts/rooms-office.mjs <source directory>');
const out = 'public/rooms';
mkdirSync(out, { recursive: true });
await Promise.all([MeshoptEncoder.ready, MeshoptSimplifier.ready]);
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });

// Normals for a welded, simplified mesh that keep its sharp edges: each corner averages the
// faces round its vertex that turn less than CREASE from its own face, and a vertex splits
// wherever its corners disagree (a box keeps flat sides, a round seat stays smooth).
const CREASE = Math.cos((40 * Math.PI) / 180);
function creasedNormals(doc) {
  for (const mesh of doc.getRoot().listMeshes()) for (const prim of mesh.listPrimitives()) {
    const pos = prim.getAttribute('POSITION').getArray();
    const idx = prim.getIndices().getArray();
    const faces = idx.length / 3;
    const fn = new Float32Array(faces * 3);
    const round = Array.from({ length: pos.length / 3 }, () => []);
    for (let f = 0; f < faces; f++) {
      const [a, b, c] = [idx[f * 3] * 3, idx[f * 3 + 1] * 3, idx[f * 3 + 2] * 3];
      const ux = pos[b] - pos[a], uy = pos[b + 1] - pos[a + 1], uz = pos[b + 2] - pos[a + 2];
      const vx = pos[c] - pos[a], vy = pos[c + 1] - pos[a + 1], vz = pos[c + 2] - pos[a + 2];
      fn.set([uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx], f * 3);
      for (let k = 0; k < 3; k++) round[idx[f * 3 + k]].push(f);
    }
    const unit = f => { const l = Math.hypot(fn[f * 3], fn[f * 3 + 1], fn[f * 3 + 2]) || 1; return [fn[f * 3] / l, fn[f * 3 + 1] / l, fn[f * 3 + 2] / l]; };
    // One output vertex per (vertex, corner normal), rounded so equal normals share it.
    const keys = new Map(), from = [], normal = [];
    const out = new Uint32Array(idx.length);
    for (let f = 0; f < faces; f++) {
      const nf = unit(f);
      for (let k = 0; k < 3; k++) {
        const v = idx[f * 3 + k];
        let x = 0, y = 0, z = 0;
        for (const g of round[v]) {
          const ng = unit(g);
          if (nf[0] * ng[0] + nf[1] * ng[1] + nf[2] * ng[2] < CREASE) continue;
          x += fn[g * 3]; y += fn[g * 3 + 1]; z += fn[g * 3 + 2];
        }
        const l = Math.hypot(x, y, z) || 1;
        const n = [x / l, y / l, z / l];
        const key = `${v}:${n.map(c => Math.round(c * 50)).join(',')}`;
        let at = keys.get(key);
        if (at === undefined) { at = from.length; keys.set(key, at); from.push(v); normal.push(...n); }
        out[f * 3 + k] = at;
      }
    }
    for (const semantic of prim.listSemantics()) {
      const accessor = prim.getAttribute(semantic);
      const size = accessor.getElementSize(), old = accessor.getArray();
      const next = new old.constructor(from.length * size);
      from.forEach((v, i) => next.set(old.subarray(v * size, v * size + size), i * size));
      prim.setAttribute(semantic, doc.createAccessor().setType(accessor.getType()).setArray(next).setNormalized(accessor.getNormalized()).setBuffer(accessor.getBuffer()));
    }
    prim.setIndices(doc.createAccessor().setType('SCALAR').setArray(out).setBuffer(prim.getIndices().getBuffer()));
    prim.setAttribute('NORMAL', doc.createAccessor().setType('VEC3').setArray(new Float32Array(normal)).setBuffer(prim.getAttribute('POSITION').getBuffer()));
  }
}

// Each prop: texture size, how much geometry to keep (and how far it may move: background props more),
// and which parts of a set to keep. reshade: rebuild the normals (sharp edges kept) so a hard-edged mesh can simplify.
const PROPS = {
  modern_arm_chair_01: { size: 256, ratio: 0.5 },
  potted_plant_02: { size: 256, ratio: 0.15, error: 0.02 },
  potted_plant_04: { size: 192, ratio: 0.5 },
  potted_plant_01: { size: 256, ratio: 0.08, error: 0.02 },
  pachira_aquatica_01: { size: 256, ratio: 0.35, keep: /_a$/ },
  office_notepads: { size: 192, ratio: 1, keep: /(yellow_pad|sticky_stack|a4_stack)$/ },
  binder_notebook: { size: 192, ratio: 0.3, keep: /closed$/ },
  steel_frame_shelves_03: { size: 256, ratio: 0.6 },
  wall_clock: { size: 192, ratio: 0.6, drop: /_glass$/ },
  CoffeeCart_01: { size: 256, ratio: 0.2, error: 0.02 },
  book_encyclopedia_set_01: { size: 192, ratio: 0.12, error: 0.01, keep: /book0[1-4]$/ },
  modern_wooden_cabinet: { size: 256, ratio: 0.2, error: 0.01, reshade: true },
  wooden_cutting_board: { size: 256, ratio: 0.6 },
  yellow_onion: { size: 128, ratio: 0.3 },
  vintage_electric_kettle: { size: 256, ratio: 0.4, drop: /_glass$/ },
  wooden_spoon: { size: 128, ratio: 0.3 },
  strawberry_chocolate_cake: { size: 256, ratio: 0.18, error: 0.01 },
  wine_bottles_01: { size: 192, ratio: 0.4, keep: /(bordeaux|burgundy)$/ },
  wicker_basket_02: { size: 192, ratio: 0.3 },
  bar_chair_round_01: { size: 256, ratio: 0.3, error: 0.01, reshade: true },
  planter_pot_clay: { size: 128, ratio: 0.6 },
  ClassicNightstand_01: { size: 512, ratio: 1 },
  alarm_clock_01: { size: 192, ratio: 0.4, drop: /_Glass$/ },
  throw_pillows_01: { size: 256, ratio: 0.6 },
  standing_picture_frame_01: { size: 256, ratio: 1, drop: /_glass$/ },
  side_table_01: { size: 512, ratio: 1 },
  sofa_02: { size: 512, ratio: 1 },
  modern_coffee_table_02: { size: 384, ratio: 0.25, error: 0.01, reshade: true },
  standing_picture_frame_02: { size: 192, ratio: 1, drop: /_glass$/ },
  wooden_bowl_02: { size: 128, ratio: 0.6 },
  mid_century_lounge_chair: { size: 384, ratio: 1 },
};
const ROOMS = {
  'open-office': ['modern_arm_chair_01', 'potted_plant_02', 'potted_plant_04', 'pachira_aquatica_01', 'office_notepads',
    'binder_notebook', 'steel_frame_shelves_03', 'wall_clock', 'CoffeeCart_01', 'book_encyclopedia_set_01'],
  'meeting-room': ['modern_arm_chair_01', 'potted_plant_01', 'modern_wooden_cabinet', 'wall_clock', 'office_notepads',
    'binder_notebook'],
  'kitchen-counter': ['wooden_cutting_board', 'yellow_onion', 'vintage_electric_kettle', 'wooden_spoon',
    'strawberry_chocolate_cake', 'wine_bottles_01', 'wicker_basket_02', 'bar_chair_round_01', 'planter_pot_clay', 'potted_plant_04'],
  'bedside-table': ['ClassicNightstand_01', 'alarm_clock_01', 'throw_pillows_01', 'standing_picture_frame_01',
    'potted_plant_04'],
  'living-room': ['side_table_01', 'sofa_02', 'modern_coffee_table_02', 'standing_picture_frame_02', 'wooden_bowl_02',
    'mid_century_lounge_chair', 'potted_plant_02', 'throw_pillows_01'],
};

for (const [room, names] of Object.entries(ROOMS)) {
  const pack = new Document();
  const scene = pack.createScene(room);
  for (const name of names) {
    const spec = PROPS[name];
    const doc = await io.read(join(source, name, name + '.gltf'));
    const root = doc.getRoot();
    for (const node of root.listNodes()) {
      if (spec.keep && !node.listChildren().length && node.getMesh() && !spec.keep.test(node.getName())) node.dispose();
    }
    for (const mesh of root.listMeshes()) for (const prim of mesh.listPrimitives()) {
      if (spec.drop && spec.drop.test(prim.getMaterial()?.getName() ?? '')) prim.dispose();
      else {
        prim.setAttribute('TANGENT', null);
        // Hard-edged normals split nearly every vertex, so the simplifier cannot collapse anything:
        // drop them, simplify the welded shape, and rebuild them with the sharp edges kept.
        if (spec.reshade) prim.setAttribute('NORMAL', null);
      }
    }
    // Keep the colour and normal maps. Roughness comes from one factor to keep the pack small.
    for (const mat of root.listMaterials()) {
      mat.setOcclusionTexture(null).setMetallicRoughnessTexture(null).setMetallicFactor(0).setRoughnessFactor(0.7);
    }
    await doc.transform(prune(), weld(), ...(spec.ratio < 1 ? [simplify({ simplifier: MeshoptSimplifier, ratio: spec.ratio, error: spec.error ?? 0.004 })] : []));
    if (spec.reshade) creasedNormals(doc);
    for (const texture of root.listTextures()) {
      const normal = root.listMaterials().some(m => m.getNormalTexture() === texture);
      const px = normal ? Math.min(spec.size, 128) : spec.size;
      const bytes = await sharp(texture.getImage()).resize({ width: px, height: px, fit: 'inside' })
        .webp({ quality: normal ? 86 : 74 }).toBuffer();
      texture.setImage(bytes).setMimeType('image/webp').setURI('');
    }
    const { min, max } = getBounds(root.listScenes()[0]);
    const map = mergeDocuments(pack, doc);
    const old = map.get(root.listScenes()[0]);
    const parent = pack.createNode(name + '_origin');
    for (const child of old.listChildren()) parent.addChild(child);
    old.dispose();
    // A centred origin at the bottom of each prop, whatever the artist's export transform.
    parent.setTranslation([-(min[0] + max[0]) / 2, -min[1], -(min[2] + max[2]) / 2]);
    scene.addChild(pack.createNode(name + '_prop').addChild(parent));
  }
  pack.createExtension(ALL_EXTENSIONS.find(ext => ext.EXTENSION_NAME === 'EXT_texture_webp')).setRequired(true);
  await pack.transform(unpartition(), dedup(), prune(), meshopt({ encoder: MeshoptEncoder, level: 'high' }));
  await io.write(join(out, room + '.glb'), pack);
}

// Surfaces built in code take these tiling maps: colour at 1024, normal and roughness at 512.
const SURFACES = [['oak', 'white_oak_veneer'], ['carpet', 'poly_wool_herringbone'], ['plaster', 'white_plaster_02'],
  ['tiles', 'long_white_tiles'], ['planks', 'oak_wood_planks'], ['fabric', 'fabric_pattern_07']];
for (const [name, file] of SURFACES) {
  await sharp(join(source, file, 'Diffuse.jpg')).resize(name === 'oak' ? 1024 : 512).webp({ quality: 78 }).toFile(join(out, `surface-${name}.webp`));
  await sharp(join(source, file, 'nor_gl.jpg')).resize(512).webp({ quality: 86 }).toFile(join(out, `surface-${name}-normal.webp`));
}

// Small RGBE panoramas for reflections and soft ambient light, downsampled in linear light.
for (const [name, file] of [['open-office', 'unfinished_office'], ['meeting-room', 'small_empty_room_3'], ['kitchen-counter', 'lythwood_room'], ['bedside-table', 'hotel_room'], ['living-room', 'lythwood_lounge']]) {
  const { width, height, data } = new HDRLoader().setDataType(FloatType)
    .parse(Uint8Array.from(readFileSync(join(source, file + '_1k.hdr'))).buffer);
  if (width !== 1024 || height !== 512) throw Error('Expected a 1K equirectangular panorama');
  const parts = [Buffer.from('#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 64 +X 128\n')];
  for (let y = 0; y < 64; y++) {
    const row = Buffer.alloc(512);
    for (let x = 0; x < 128; x++) {
      const rgb = [0, 0, 0];
      for (let dy = 0; dy < 8; dy++) for (let dx = 0; dx < 8; dx++) {
        const i = ((8 * y + dy) * width + 8 * x + dx) * 4;
        for (let c = 0; c < 3; c++) rgb[c] += data[i + c] / 64;
      }
      const exponent = Math.ceil(Math.log2(Math.max(...rgb)));
      if (!Number.isFinite(exponent)) continue;
      for (let c = 0; c < 3; c++) row[128 * c + x] = Math.round(255 * rgb[c] / 2 ** exponent);
      row[384 + x] = exponent + 128;
    }
    parts.push(Buffer.from([2, 2, 0, 128]));
    for (let i = 0; i < row.length; i += 128) parts.push(Buffer.from([128]), row.subarray(i, i + 128));
  }
  writeFileSync(join(out, `${name}.hdr`), Buffer.concat(parts));
}

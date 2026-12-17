// Prepare the lazy room packs in public/rooms/ from CC0 originals (README, "More rooms").
// Usage: node scripts/rooms.mjs <models directory> <textures directory> [room id ...]
// The models directory holds each Poly Haven 1K glTF in a folder named after its asset ID. The textures directory
// holds the 1K diffuse JPEGs and 1K HDR panoramas named as below.
import { NodeIO, Document, getBounds } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';
import { dedup, mergeDocuments, meshopt, prune, simplify, simplifyPrimitive, unpartition, weld } from '@gltf-transform/functions';
import { MeshoptEncoder, MeshoptSimplifier } from 'meshoptimizer';
import { HDRLoader } from 'three/examples/jsm/loaders/HDRLoader.js';
import { FloatType } from 'three';
import sharp from 'sharp';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

// Each prop's longest texture side. Keep packs small: the robot serves them over a venue's Wi-Fi.
const ROOMS = {
  'hotel-front-desk': {
    props: {
      alarm_clock_01: 128, ceramic_vase_03: 128, potted_plant_02: 192, vintage_stapler: 128, standing_picture_frame_02: 128,
    },
    surfaces: { floor: ['floor_tiles_06.jpg', 512], top: ['dark_wooden_planks.jpg', 512] },
    environment: 'hotel_room_1k.hdr',
  },
  'office-reception': {
    props: {
      modern_ceiling_lamp_01: 128, pachira_aquatica_01: 256, ceramic_vase_01: 128, ceramic_vase_03: 128,
      standing_picture_frame_02: 192, vintage_stapler: 128, cardboard_box_01: 192,
    },
    // One of the four trees laid out side by side in the original.
    keep: { pachira_aquatica_01: /_b$/ },
    surfaces: { floor: ['herringbone_parquet.jpg', 512], top: ['grey_oak_veneer_01.jpg', 512] },
    environment: 'photo_studio_loft_hall_1k.hdr',
  },
  'music-corner': {
    props: { potted_plant_02: 192, book_encyclopedia_set_01: 192, portable_cassette_player: 192 },
    // Three of the twenty books.
    keep: { book_encyclopedia_set_01: /book0[1-3]$/ },
    surfaces: { floor: ['herringbone_parquet.jpg', 512], top: ['dark_wooden_planks.jpg', 512] },
    environment: 'lebombo_1k.hdr',
  },
  'photo-booth': {
    props: { Camera_01: 192, standing_picture_frame_02: 128 },
    surfaces: { floor: ['floor_tiles_06.jpg', 512], top: ['grey_oak_veneer_01.jpg', 512] },
    environment: 'photo_studio_loft_hall_1k.hdr',
  },
  'cat-desk': {
    props: { classic_laptop: 256, potted_plant_04: 192, wicker_basket_01: 192, book_encyclopedia_set_01: 192 },
    keep: { book_encyclopedia_set_01: /book0[1-3]$/ },
    surfaces: { floor: ['herringbone_parquet.jpg', 512], top: ['grey_oak_veneer_01.jpg', 512] },
    environment: 'lebombo_1k.hdr',
  },
  'shop-counter': {
    props: {
      CashRegister_01: 192, boombox: 128, portable_cassette_player: 128, Camera_01: 128,
      alarm_clock_01: 128, retro_multimeter: 128, screwdrivers_02: 128, magnifying_glass_01: 128,
    },
    surfaces: { floor: ['checkered_pavement_tiles.jpg', 512], top: ['dark_wooden_planks.jpg', 512] },
    environment: 'lebombo_1k.hdr',
  },
  'museum-exhibit': {
    // Everything here is built in code: only the floor and the panorama come from files.
    props: {},
    surfaces: { floor: ['herringbone_parquet.jpg', 512] },
    environment: 'brown_photostudio_02_1k.hdr',
  },
  'poker-night': {
    props: {
      dining_chair_02: 256, hanging_industrial_lamp: 192, wine_bottles_01: 256, wooden_bowl_01: 192,
      vintage_lighter: 128, modern_wooden_cabinet: 256, wooden_bookshelf_worn: 256, fancy_picture_frame_01: 192,
      potted_plant_04: 192,
    },
    surfaces: {
      floor: ['old_wood_floor.jpg', 512], top: ['velour_velvet.jpg', 512], rail: ['brown_leather.jpg', 512],
      wall: ['dark_paneled_wood.jpg', 512],
    },
    environment: 'billiard_hall_1k.hdr',
  },
  'house-party': {
    props: {
      sofa_03: 256, modern_coffee_table_02: 256, side_table_01: 192, boombox: 256, mid_century_lounge_chair: 256,
      potted_plant_02: 256, standing_picture_frame_02: 192, steel_frame_shelves_01: 192, brass_candleholders: 128,
      wine_bottles_01: 256, wall_clock: 128,
    },
    surfaces: {
      floor: ['rectangular_parquet.jpg', 512], top: ['black_walnut_veneer_01.jpg', 512], wall: ['painted_plaster_wall.jpg', 512],
    },
    environment: 'lythwood_lounge_1k.hdr',
    // Meshes far finer than the room shows: the coffee table's frame, the pot's soil, a candleholder (30k of 51k triangles).
    coarse: { 'BezierCircle.002': 0.02, 'low.008': 0.02, 'Circle.022': 0.02 },
  },
};

await Promise.all([MeshoptEncoder.ready, MeshoptSimplifier.ready]);
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });
const [models, textures, ...only] = process.argv.slice(2);
mkdirSync('public/rooms', { recursive: true });

for (const [id, spec] of Object.entries(ROOMS)) {
  if (only.length && !only.includes(id)) continue;
  const room = new Document();
  const scene = room.createScene(id);
  for (const [name, size] of Object.entries(spec.props)) {
    const doc = await io.read(join(models, name, name + '.gltf'));
    const root = doc.getRoot();
    const keep = spec.keep?.[name];
    if (keep) for (const node of root.listNodes()) if (node.getMesh() && !keep.test(node.getName())) node.dispose();
    for (const mesh of root.listMeshes()) for (const prim of mesh.listPrimitives()) prim.setAttribute('TANGENT', null);
    for (const mat of root.listMaterials()) {
      // Keep a metal's look without its maps: the base colour carries the detail at this size.
      const metal = mat.getMetallicFactor() > 0.5 && mat.getMetallicRoughnessTexture() !== null;
      mat.setOcclusionTexture(null).setMetallicRoughnessTexture(null).setNormalTexture(null)
        .setMetallicFactor(metal ? 0.8 : 0).setRoughnessFactor(metal ? 0.35 : 0.62);
    }
    await doc.transform(prune(), weld(), simplify({ simplifier: MeshoptSimplifier, ratio: 0.2, error: 0.006 }));
    for (const mesh of root.listMeshes()) {
      const error = spec.coarse?.[mesh.getName()];
      if (error) for (const prim of mesh.listPrimitives()) simplifyPrimitive(prim, { simplifier: MeshoptSimplifier, ratio: 0.2, error });
    }
    for (const texture of root.listTextures()) {
      const bytes = await sharp(texture.getImage()).resize({ width: size, height: size, fit: 'inside' }).webp({ quality: 72 }).toBuffer();
      texture.setImage(bytes).setMimeType('image/webp').setURI('');
    }
    const { min, max } = getBounds(root.listScenes()[0]);
    const map = mergeDocuments(room, doc);
    const old = map.get(root.listScenes()[0]);
    const parent = room.createNode(name + '_origin');
    for (const child of old.listChildren()) parent.addChild(child);
    old.dispose();
    // A centred origin at the prop's bottom, whatever the artist's export did.
    parent.setTranslation([-(min[0] + max[0]) / 2, -min[1], -(min[2] + max[2]) / 2]);
    scene.addChild(room.createNode(name + '_prop').addChild(parent));
  }
  if (Object.keys(spec.props).length) {
    room.createExtension(ALL_EXTENSIONS.find(ext => ext.EXTENSION_NAME === 'EXT_texture_webp')).setRequired(true);
    await room.transform(unpartition(), dedup(), prune(), meshopt({ encoder: MeshoptEncoder, level: 'high' }));
    await io.write(`public/rooms/${id}.glb`, room);
  }
  for (const [surface, [file, size]] of Object.entries(spec.surfaces)) {
    await sharp(join(textures, file)).resize({ width: size, height: size, fit: 'inside' }).webp({ quality: 74 })
      .toFile(`public/rooms/${id}-${surface}.webp`);
  }
  writeFileSync(`public/rooms/${id}.hdr`, panorama(join(textures, spec.environment)));
  console.log('made', id);
}

// Downsample a 1K panorama to 128 x 64 in linear light, then write it as run-length RGBE (as scripts/daylight.mjs).
function panorama(path) {
  const { width, height, data } = new HDRLoader().setDataType(FloatType).parse(Uint8Array.from(readFileSync(path)).buffer);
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
  return Buffer.concat(parts);
}

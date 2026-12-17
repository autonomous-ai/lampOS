// Mirror's lamp: the lamp's own model, made small enough to be built into pai-bridge.
//
// The 3D lamp on the page is lamp-school's (sdk/apps/lamp-school/src/lamp/stage.ts), and it draws the lamp's own CAD
// export: 22 MB and 459,000 triangles, pinned by its SHA-256 in sdk/apps/lamp-school/scripts/model.mjs and fetched from there
// (this computer's cache, the repository's large-file store, or GitHub). The bridge carries Mirror inside its binary
// and serves it from the lamp, with nothing fetched from the internet, so this writes a reduced copy of that same model:
//   kept     every node, bone, skin and material, by the names the stage looks up (0_base, 5_wrist_pitch, base_yaw,
//            base_pitch, elbow_pitch, wrist_pitch, wrist_roll, Level 1, Level 6), and the bones' rest poses
//   dropped  texture coordinates (no material has a texture) and the armature's one animation (the stage turns the
//            bones itself)
//   reduced  each part simplified to within ERROR_M of its own shape, its shading kept, and parts smaller than that
//            left out (meshoptimizer, an absolute error in metres); normals and weights quantized. Mirror uses its own loader for lossless
//            meshopt packing, keeping the skinned positions at full precision.
// It writes public/lamp.glb, which is committed (Vite copies it into dist/). `npm run model` remakes it; the page's
// build only reads it.

import { mkdirSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS, EXTMeshoptCompression } from '@gltf-transform/extensions';
import { compactPrimitive, dedup, prune, quantize, weld } from '@gltf-transform/functions';
import { MeshoptEncoder, MeshoptSimplifier } from 'meshoptimizer';
import { MODEL, place } from '../../lamp-school/scripts/model.mjs';

const here = resolve(dirname(fileURLToPath(import.meta.url)), '..');
/** How far a simplified part may stray from its own shape, in metres, collapses running across normal seams
    ('Permissive') with a turned normal counted against them (NORMAL_WEIGHT). Measured on 2 Dec, from 459,168
    triangles: 1.5 mm and 0.1 gave 22,256 triangles and 612 KB, and drawn by the stage it is hard to tell from the full
    model (the arm, the base's grille, the shade's face and ring); with no weight, 17,581 and 496 KB, but dark smudges on
    the arm and a torn base top; 0.5 mm with no Permissive, 96,390 and 3.2 MB. MIRROR_MODEL_ERROR_M and
    MIRROR_MODEL_NORMAL_WEIGHT try others. */
const ERROR_M = Number(process.env.MIRROR_MODEL_ERROR_M) || 0.0015;
/** How much a turned normal counts against a collapse: what keeps a hard edge's shading. */
const NORMAL_WEIGHT = Number(process.env.MIRROR_MODEL_NORMAL_WEIGHT ?? 0.1);
/** Where the full model is put while this runs (not committed: see .gitignore). */
const FULL = join(here, '.model', `lamp-${MODEL.sha256.slice(0, 16)}.glb`);
const OUT = join(here, 'public', 'lamp.glb');

mkdirSync(dirname(FULL), { recursive: true });
await place({ target: FULL });
await Promise.all([MeshoptEncoder.ready, MeshoptSimplifier.ready]);

const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.encoder': MeshoptEncoder });
const doc = await io.read(FULL);
const root = doc.getRoot();

for (const animation of root.listAnimations()) animation.dispose();

let before = 0, after = 0, dropped = 0;
for (const mesh of root.listMeshes()) {
  for (const prim of mesh.listPrimitives()) {
    for (const semantic of prim.listSemantics()) if (semantic.startsWith('TEXCOORD_')) prim.setAttribute(semantic, null);
  }
}
await doc.transform(weld());

for (const mesh of root.listMeshes()) {
  for (const prim of mesh.listPrimitives()) {
    const indices = prim.getIndices();
    const position = prim.getAttribute('POSITION');
    if (!indices || !position) continue;
    const source = Uint32Array.from(indices.getArray());
    before += source.length / 3;
    const positions = Float32Array.from(position.getArray()), normal = prim.getAttribute('NORMAL');
    const flags = ['ErrorAbsolute', 'Prune', 'Permissive'];
    const [kept] = normal && NORMAL_WEIGHT > 0
      ? MeshoptSimplifier.simplifyWithAttributes(source, positions, 3, Float32Array.from(normal.getArray()), 3, [NORMAL_WEIGHT, NORMAL_WEIGHT, NORMAL_WEIGHT], null, 0, ERROR_M, flags)
      : MeshoptSimplifier.simplify(source, positions, 3, 0, ERROR_M, flags);
    if (kept.length === 0) {
      // (a part smaller than the error: a screw, a pin, a component on a board inside the base)
      mesh.removePrimitive(prim);
      prim.dispose();
      dropped += 1;
      continue;
    }
    indices.setArray(position.getCount() < 65536 ? Uint16Array.from(kept) : kept);
    compactPrimitive(prim);
    after += kept.length / 3;
  }
}

await doc.transform(
  prune(),
  dedup({ keepUniqueNames: true }),            // (never merge two materials: the stage finds Level 1 and Level 6 by name)
  // (positions stay 32-bit floats: quantizing them moves the skinned parts' frames, which the stage measures the
  // shade's face in; normals and weights at 8 bits)
  quantize({ pattern: /^(NORMAL|WEIGHTS_0)$/, quantizeNormal: 8, quantizeWeight: 8 }),
);

mkdirSync(dirname(OUT), { recursive: true });
doc.createExtension(EXTMeshoptCompression).setRequired(true);
await io.write(OUT, doc);
const triangles = (n) => Math.round(n).toLocaleString('en');
console.log(`The lamp's model for Mirror: ${triangles(before)} triangles to ${triangles(after)}, ${dropped} small parts left out, ` +
  `${(statSync(OUT).size / 1024).toFixed(0)} KB in ${OUT}`);

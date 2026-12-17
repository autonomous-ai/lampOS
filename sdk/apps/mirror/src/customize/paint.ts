import { CanvasTexture, Mesh, MeshPhysicalMaterial, MeshStandardMaterial, RepeatWrapping, SRGBColorSpace, type Group, type Material } from 'three';
import { lighter, type Finish } from './finishes.ts';

/** What to paint the shell: a pattern tile or a plain colour (or neither: the shell's own colour), in a finish. */
export type Look = { canvas?: HTMLCanvasElement; color?: string; finish: Omit<Finish, 'id' | 'name'> };

const varyings = `
varying vec3 shellPosition;
varying vec3 shellNormal;
uniform float shellFlakes;
`;
// The CAD export has no UVs. Project the tile from all three axes in the original (metre) coordinates so the
// finish moves with the bones. Flakes tilt the base layer's normal in 1.1 mm cells; a clear coat stays smooth on top.
function shellShader(tiled: boolean, flakes: number, uniform: { value: number }): MeshStandardMaterial['onBeforeCompile'] {
  return shader => {
    shader.uniforms.shellFlakes = uniform;
    shader.vertexShader = varyings + shader.vertexShader.replace('#include <begin_vertex>', `
      #include <begin_vertex>
      shellPosition = position;
      shellNormal = normal;
    `);
    let fragment = varyings + shader.fragmentShader;
    if (tiled) fragment = fragment.replace('#include <map_fragment>', `
      vec3 weights = pow(abs(normalize(shellNormal)), vec3(6.0));
      weights /= dot(weights, vec3(1.0));
      vec3 p = shellPosition * 8.0;
      diffuseColor.rgb *= weights.x * texture2D(map, p.zy).rgb
                        + weights.y * texture2D(map, p.xz).rgb
                        + weights.z * texture2D(map, p.xy).rgb;
    `);
    if (flakes > 0) fragment = fragment.replace('#include <normal_fragment_maps>', `
      #include <normal_fragment_maps>
      vec3 flakeCell = floor(shellPosition * 900.0);
      vec3 flake = fract(sin(vec3(dot(flakeCell, vec3(127.1, 311.7, 74.7)), dot(flakeCell, vec3(269.5, 183.3, 246.1)),
        dot(flakeCell, vec3(113.5, 271.9, 124.6)))) * 43758.5453) - 0.5;
      normal = normalize(normal + shellFlakes * flake);
    `);
    shader.fragmentShader = fragment;
  };
}

/** A physical copy of one shell material. It shares the original's live glow (the ring lights the shell from
    within, and the stage animates the original's emissive values), so the original is never changed. */
function twinOf(original: MeshStandardMaterial, glow: { value: number }) {
  const twin = new MeshPhysicalMaterial();
  MeshStandardMaterial.prototype.copy.call(twin, original);
  twin.defines = { STANDARD: '', PHYSICAL: '' };
  twin.emissive = original.emissive;
  Object.defineProperty(twin, 'emissiveIntensity', {
    get: () => original.emissiveIntensity * glow.value, set: () => {}, configurable: true,
  });
  return twin;
}

/** Swap the shell's materials for painted twins, and back. */
export function painter(model: Group, materials: readonly string[]) {
  const slots: { mesh: Mesh; index: number; original: MeshStandardMaterial }[] = [];
  model.traverse(part => {
    if (!(part instanceof Mesh)) return;
    const list: Material[] = Array.isArray(part.material) ? part.material : [part.material];
    list.forEach((mat, i) => {
      if (mat instanceof MeshStandardMaterial && materials.includes(mat.name)) {
        slots.push({ mesh: part, index: Array.isArray(part.material) ? i : -1, original: mat });
      }
    });
  });
  const glow = { value: 1 };
  const flakes = { value: 0 };
  const twins = new Map<MeshStandardMaterial, MeshPhysicalMaterial>();
  let tile: CanvasTexture | undefined;
  const put = (slot: typeof slots[number], mat: Material) => {
    if (slot.index < 0) slot.mesh.material = mat;
    else (slot.mesh.material as Material[])[slot.index] = mat;
  };
  // At low quality (Mirror's frame budget, as on a busy Intel GPU) the shell drops its costliest layers:
  // clear coat, sheen, iridescence and flakes. Colour, roughness and metal stay, so the finish still reads.
  let lite = false;
  let last: Look | undefined;
  const paint = (look?: Look) => {
    last = look;
    tile?.dispose();
    tile = undefined;
    if (!look) {
      for (const slot of slots) put(slot, slot.original);
      return;
    }
    if (look.canvas) {
      tile = new CanvasTexture(look.canvas);
      tile.colorSpace = SRGBColorSpace;
      tile.wrapS = tile.wrapT = RepeatWrapping;
    }
    const f = look.finish;
    glow.value = f.glow ?? 1;
    flakes.value = lite ? 0 : f.flakes ?? 0;
    for (const slot of slots) {
      let twin = twins.get(slot.original);
      if (!twin) twins.set(slot.original, twin = twinOf(slot.original, glow));
      const hex = tile ? '#ffffff' : look.color ?? '#' + slot.original.color.getHexString();
      twin.color.set(lighter(hex, f.lighten ?? 0));
      twin.map = tile ?? null;
      twin.roughness = f.roughness;
      twin.metalness = f.metalness;
      twin.clearcoat = lite ? 0 : f.clearcoat ?? 0;
      twin.clearcoatRoughness = f.clearcoatRoughness ?? 0;
      twin.sheen = lite ? 0 : f.sheen ?? 0;
      twin.sheenRoughness = f.sheenRoughness ?? 1;
      twin.sheenColor.set(lighter(hex, 0.6));
      twin.iridescence = lite ? 0 : f.iridescence ?? 0;
      twin.iridescenceIOR = 1.32;
      twin.iridescenceThicknessRange = [220, 520];
      twin.specularIntensity = f.specularIntensity ?? 1;
      const tiled = !!tile;
      const flaked = flakes.value > 0;
      twin.onBeforeCompile = shellShader(tiled, flakes.value, flakes);
      twin.customProgramCacheKey = () => `shell:${tiled}:${flaked}`;
      twin.needsUpdate = true;
      put(slot, twin);
    }
  };
  return Object.assign(paint, {
    /** Drop (true) or restore (false) the costly layers, and repaint the current look. */
    lite(on: boolean) {
      if (on === lite) return;
      lite = on;
      if (last) paint(last);
    },
  });
}

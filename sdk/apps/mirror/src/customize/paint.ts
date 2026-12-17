import { CanvasTexture, Mesh, MeshStandardMaterial, RepeatWrapping, SRGBColorSpace, type Group } from 'three';

// The CAD export has no UVs. Project the tile from all three axes in the
// original (metre) coordinates so the finish moves with the bones.
const varyings = `
varying vec3 shellPosition;
varying vec3 shellNormal;
`;
const project: MeshStandardMaterial['onBeforeCompile'] = shader => {
  shader.vertexShader = varyings + shader.vertexShader.replace('#include <begin_vertex>', `
    #include <begin_vertex>
    shellPosition = position;
    shellNormal = normal;
  `);
  shader.fragmentShader = varyings + shader.fragmentShader.replace('#include <map_fragment>', `
    vec3 weights = pow(abs(normalize(shellNormal)), vec3(6.0));
    weights /= dot(weights, vec3(1.0));
    vec3 p = shellPosition * 8.0;
    diffuseColor.rgb *= weights.x * texture2D(map, p.zy).rgb
                      + weights.y * texture2D(map, p.xz).rgb
                      + weights.z * texture2D(map, p.xy).rgb;
  `);
};

/** Keep the material instances. The stage animates the shade's emissive field. */
export function painter(model: Group, materials: readonly string[]) {
  const shells = new Set<MeshStandardMaterial>();
  model.traverse(part => {
    if (!(part instanceof Mesh)) return;
    for (const mat of Array.isArray(part.material) ? part.material : [part.material]) {
      if (mat instanceof MeshStandardMaterial && materials.includes(mat.name)) shells.add(mat);
    }
  });
  const originals = [...shells].map(mat => ({
    mat, color: mat.color.clone(), map: mat.map, roughness: mat.roughness, metalness: mat.metalness,
    onBeforeCompile: mat.onBeforeCompile,
  }));
  let tile: CanvasTexture | undefined;
  return (finish?: { canvas: HTMLCanvasElement; roughness: number; metalness: number }) => {
    tile?.dispose();
    tile = undefined;
    if (finish) {
      tile = new CanvasTexture(finish.canvas);
      tile.colorSpace = SRGBColorSpace;
      tile.wrapS = tile.wrapT = RepeatWrapping;
    }
    for (const { mat, color, ...original } of originals) {
      if (finish && tile) {
        mat.color.set(0xffffff);
        mat.map = tile;
        mat.metalness = finish.metalness;
        mat.roughness = finish.roughness;
        mat.onBeforeCompile = project;
      } else {
        Object.assign(mat, original);
        mat.color.copy(color);
      }
      mat.needsUpdate = true;
    }
  };
}

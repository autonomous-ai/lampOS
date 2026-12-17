import { Box3, Camera, Mesh, MeshStandardMaterial, Object3D, Raycaster, SkinnedMesh, Vector2, Vector3 } from 'three';
import type { Part } from './catalog.ts';

type View = { model: Object3D; camera: Camera };

export function picking(canvas: HTMLCanvasElement, choose: (part: Part) => void) {
  let view: View | undefined;
  let parts: Part[] = [];
  let selected: Part | undefined;
  let frame = 0;
  const pins = document.createElement('div');
  canvas.after(pins);
  const restore: (() => void)[] = [];
  const meshes = new Map<Mesh, Part>();

  function paint(mesh: Mesh) {
    const original = mesh.material;
    if (!(original instanceof MeshStandardMaterial)) return;
    const tint = original.clone();
    tint.emissive.setHex(0xff9944);
    tint.emissiveIntensity = .65;
    mesh.material = tint;
    restore.push(() => {
      if (mesh.material === tint) mesh.material = original;
      tint.dispose();
    });
  }

  function update(next: Part[], active?: Part) {
    parts = next;
    selected = active;
    for (const undo of restore.splice(0)) undo();
    meshes.clear();
    pins.replaceChildren();
    cancelAnimationFrame(frame);
    if (!view || !parts.length) return;
    const { model, camera } = view;
    const place: (() => void)[] = [];
    for (const part of parts) {
      const root = model.getObjectByName(part.node);
      if (!root) continue;
      if (part.offset) {
        const [dx, dy] = part.offset;
        const pin = document.createElement('button');
        pin.className = 'learn-pin';
        pin.title = part.title;
        pin.setAttribute('aria-label', part.title);
        pin.setAttribute('aria-pressed', String(active === part));
        pin.onclick = () => choose(part);
        pins.append(pin);
        const center = root.children.length && !('isBone' in root)
          ? root.worldToLocal(new Box3().setFromObject(root).getCenter(new Vector3())) : new Vector3();
        const point = new Vector3();
        place.push(() => {
          point.copy(center).applyMatrix4(root.matrixWorld).project(camera);
          pin.hidden = Math.abs(point.z) > 1;
          pin.style.transform = `translate(${(point.x + 1) * innerWidth / 2 + dx}px,${(1 - point.y) * innerHeight / 2 + dy}px)`;
        });
      } else root.traverse(mesh => {
        if (!(mesh instanceof Mesh) || meshes.has(mesh)) return;
        if (part.materials && !part.materials.includes(mesh.material.name)) return;
        meshes.set(mesh, part);
        if (active === part) paint(mesh);
      });
    }
    function project() {
      for (const move of place) move();
      frame = requestAnimationFrame(project);
    }
    if (place.length) project();
  }

  canvas.addEventListener('mirror:model', event => {
    view = (event as CustomEvent<View>).detail;
    update(parts, selected);
  });
  let down: PointerEvent | undefined;
  canvas.addEventListener('mirror:lamp-pick', event => {
    down = undefined; // Customize has already cast the ray.
    const part = meshes.get((event as CustomEvent).detail.hit.object);
    if (part) {
      choose(part); // The robot click also opens Customize.
    }
  });
  canvas.addEventListener('pointerdown', event => {
    down = event.isPrimary && event.button === 0 ? event : undefined;
  });
  canvas.addEventListener('pointercancel', () => { down = undefined; });
  canvas.addEventListener('click', event => {
    if (!view || !down || !meshes.size || Math.hypot(event.clientX-down.clientX, event.clientY-down.clientY) > 5) return;
    const rect = canvas.getBoundingClientRect();
    const ray = new Raycaster();
    ray.setFromCamera(new Vector2(2*(event.clientX-rect.left)/rect.width-1, 1-2*(event.clientY-rect.top)/rect.height), view.camera);
    // Bounds cached from an earlier pose can miss the moving head.
    for (const mesh of meshes.keys()) if (mesh instanceof SkinnedMesh) mesh.computeBoundingSphere();
    const hit = ray.intersectObjects([...meshes.keys()], false)[0];
    if (hit) choose(meshes.get(hit.object as Mesh)!);
  });
  return update;
}

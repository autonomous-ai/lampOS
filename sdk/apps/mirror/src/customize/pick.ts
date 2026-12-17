import { Mesh, Raycaster, SkinnedMesh, Vector2, type Camera, type Group } from 'three';

/** A tap on the moving model, ignoring the light halo, room and OrbitControls drags. */
export function pickRobot(canvas: HTMLCanvasElement, model: Group, camera: Camera, open: (pointer: PointerEvent) => void) {
  const parts: Mesh[] = [];
  model.traverse(part => { if (part instanceof Mesh) parts.push(part); });
  let down: PointerEvent | undefined;
  canvas.addEventListener('pointerdown', e => {
    down = e.isPrimary && e.button === 0 ? e : undefined;
  });
  const moved = (e: PointerEvent) => !down || down.pointerId !== e.pointerId ||
    Math.hypot(down.clientX - e.clientX, down.clientY - e.clientY) > 5;
  canvas.addEventListener('pointermove', e => { if (moved(e)) down = undefined; });
  canvas.addEventListener('pointercancel', () => { down = undefined; });
  canvas.addEventListener('pointerup', e => {
    if (moved(e)) return;
    down = undefined;
    const rect = canvas.getBoundingClientRect();
    const point = new Vector2(2 * (e.clientX - rect.left) / rect.width - 1, 1 - 2 * (e.clientY - rect.top) / rect.height);
    const ray = new Raycaster();
    ray.setFromCamera(point, camera);
    // Three caches these bounds even after a bone moves. Only pay for the update on a tap.
    for (const part of parts) if (part instanceof SkinnedMesh) part.computeBoundingSphere();
    const [hit] = ray.intersectObjects(parts, false);
    // Learn can claim a part in its own mode. A normal tap opens Customize.
    if (hit && canvas.dispatchEvent(new CustomEvent('mirror:lamp-pick', {
      cancelable: true, detail: { hit, pointer: e },
    }))) open(e);
  });
}

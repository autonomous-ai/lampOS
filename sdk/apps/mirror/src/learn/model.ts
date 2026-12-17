import { BackSide, Box3, Camera, Mesh, MeshBasicMaterial, MeshStandardMaterial, Object3D, Raycaster, SkinnedMesh, Vector2, Vector3 } from 'three';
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
  let hovered: Part | undefined;
  // One shared shell material: back faces pushed out along the normal draw an outline.
  const outline = new MeshBasicMaterial({ color: 0xffbd65, side: BackSide });
  outline.onBeforeCompile = shader => {
    shader.vertexShader = shader.vertexShader.replace('#include <begin_vertex>',
      '#include <begin_vertex>\n  transformed += normalize(normal) * 0.004;');
  };
  outline.customProgramCacheKey = () => 'learn-outline';

  function paint(mesh: Mesh, strength: number) {
    const original = mesh.material;
    if (!(original instanceof MeshStandardMaterial)) return;
    const tint = original.clone();
    tint.emissive.setHex(0xff9944);
    tint.emissiveIntensity = strength;
    mesh.material = tint;
    restore.push(() => {
      if (mesh.material === tint) mesh.material = original;
      tint.dispose();
    });
  }

  function outlined(mesh: Mesh) {
    const shell = mesh instanceof SkinnedMesh ? new SkinnedMesh(mesh.geometry, outline) : new Mesh(mesh.geometry, outline);
    if (shell instanceof SkinnedMesh && mesh instanceof SkinnedMesh) shell.bind(mesh.skeleton, mesh.bindMatrix);
    shell.raycast = () => {};
    shell.castShadow = shell.receiveShadow = false;
    mesh.add(shell);
    restore.push(() => shell.removeFromParent());
  }

  // Selected parts glow and carry an outline; a hovered part gets a softer tint.
  function shade() {
    for (const undo of restore.splice(0)) undo();
    for (const [mesh, part] of meshes) {
      if (part === selected) { paint(mesh, .65); outlined(mesh); }
      else if (part === hovered) paint(mesh, .3);
    }
  }

  function update(next: Part[], active?: Part) {
    parts = next;
    selected = active;
    for (const undo of restore.splice(0)) undo();
    meshes.clear();
    if (hovered && !next.includes(hovered)) hovered = undefined;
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
      });
    }
    shade();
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
  const ray = new Raycaster();
  function under(x: number, y: number) {
    if (!view || !meshes.size) return undefined;
    const rect = canvas.getBoundingClientRect();
    ray.setFromCamera(new Vector2(2*(x-rect.left)/rect.width-1, 1-2*(y-rect.top)/rect.height), view.camera);
    // Bounds cached from an earlier pose can miss the moving head.
    for (const mesh of meshes.keys()) if (mesh instanceof SkinnedMesh) mesh.computeBoundingSphere();
    const hit = ray.intersectObjects([...meshes.keys()], false)[0];
    return hit && meshes.get(hit.object as Mesh);
  }
  function hover(part: Part | undefined) {
    canvas.style.cursor = part ? 'pointer' : '';
    if (part === hovered) return;
    hovered = part;
    shade();
  }
  let pending: PointerEvent | undefined;
  canvas.addEventListener('pointermove', event => {
    // No hover on touch, and none while the room is being dragged.
    if (event.pointerType === 'touch' || event.buttons) return hover(undefined);
    if (!pending) requestAnimationFrame(() => { const at = pending!; pending = undefined; hover(under(at.clientX, at.clientY)); });
    pending = event;
  });
  canvas.addEventListener('pointerleave', () => hover(undefined));
  canvas.addEventListener('click', event => {
    if (!down || Math.hypot(event.clientX-down.clientX, event.clientY-down.clientY) > 5) return;
    const part = under(event.clientX, event.clientY);
    if (part) choose(part);
  });
  return update;
}

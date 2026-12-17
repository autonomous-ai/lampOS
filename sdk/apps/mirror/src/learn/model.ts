import { Mesh, MeshBasicMaterial, Vector3, type Camera, type Object3D } from 'three';
import type { Card } from './catalog.ts';

type Model = { model: Object3D; camera: Camera };

function surfaces(object: Object3D) {
  const names: string[] = [];
  for (let node: Object3D | null = object; node; node = node.parent) {
    if (node.name) names.push(node.name);
  }
  if (object instanceof Mesh) {
    const material = object.material.name;
    if (material) names.unshift(...names.map(name => name + ':' + material));
  }
  return names;
}

export function modelGuide(canvas: HTMLCanvasElement, choose: (card: Card) => void) {
  let scene: Model | undefined;
  let parts: Card[] = [];
  let selection: Card | undefined;
  const markers = document.createElement('div');
  markers.className = 'learn-markers';
  document.body.append(markers);
  const glow = new MeshBasicMaterial({
    color: 0xffc467, transparent: true, opacity: .42, depthWrite: false, polygonOffset: true,
    polygonOffsetFactor: -1, polygonOffsetUnits: -1,
  });
  let overlays: Mesh[] = [];
  let frame = 0;

  function paint() {
    cancelAnimationFrame(frame);
    for (const mesh of overlays) mesh.removeFromParent();
    overlays = [];
    markers.replaceChildren();
    if (!scene || !parts.length) return;
    const { model, camera } = scene;
    const part = selection?.part;
    if (part && !part.marker) {
      const matches: Mesh[] = [];
      model.traverse(node => {
        if (node instanceof Mesh && surfaces(node).some(s => part.surfaces.includes(s))) matches.push(node);
      });
      // A clone shares geometry and the animated skeleton, leaving the skin and ring materials intact.
      const preferred = matches.filter(mesh => surfaces(mesh).includes(part.surfaces[0]));
      for (const mesh of preferred.length ? preferred : matches) {
        const overlay = mesh.clone(false);
        overlay.material = glow;
        overlay.castShadow = overlay.receiveShadow = false;
        overlay.raycast = () => {};
        mesh.parent?.add(overlay);
        overlays.push(overlay);
      }
    }
    const pins = parts.flatMap(card => {
      if (!card.part?.marker) return [];
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = card.title;
      button.setAttribute('aria-pressed', String(selection === card));
      button.onclick = () => choose(card);
      markers.append(button);
      return [{ button, point: new Vector3(...card.part.marker) }];
    });
    if (!pins.length) return;
    const projected = new Vector3();
    function position() {
      const rect = canvas.getBoundingClientRect();
      const sorted = pins.map(pin => {
        projected.copy(pin.point).applyMatrix4(model.matrixWorld).project(camera);
        pin.button.hidden = Math.abs(projected.z) > 1 || Math.abs(projected.x) > 1 || Math.abs(projected.y) > 1;
        return { button: pin.button, x: rect.left + (1 + projected.x) * rect.width / 2,
          y: rect.top + (1 - projected.y) * rect.height / 2 };
      }).sort((a,b) => a.y - b.y);
      let bottom = 0;
      for (const {button, x, y} of sorted) {
        const top = Math.max(y, bottom);
        button.style.transform = 'translate(' + Math.round(x) + 'px,' + Math.round(top) + 'px)';
        button.style.setProperty('--pin-shift', (y-top) + 'px');
        bottom = top + 26;
      }
      frame = requestAnimationFrame(position);
    }
    position();
  }

  canvas.addEventListener('mirror:model', event => {
    scene = (event as CustomEvent<Model>).detail;
    paint();
  });
  canvas.addEventListener('mirror:lamp-pick', event => {
    if (!parts.length) return;
    const hit = (event as CustomEvent).detail.hit;
    for (const surface of surfaces(hit.object)) {
      const match = parts.find(c => !c.part?.marker && c.part?.surfaces.includes(surface))
        ?? parts.find(c => c.part?.surfaces.includes(surface));
      if (match) {
        event.preventDefault();
        choose(match);
        return;
      }
    }
  });
  return (cards: Card[], current?: Card) => {
    parts = cards;
    selection = current;
    paint();
  };
}

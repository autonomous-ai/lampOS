// Where a ball is on the screen, for the scene's touch spots (the head, the base's button). Its own file, with the three.js module passed in, so the
// tests run it in Node with the vendored three.js and no page.
//
// The ball's circle is its middle projected, and its radius is the screen distance to a point one world radius off to the camera's own right: the
// distance of a point along ANY fixed axis of the lamp shrinks to nothing when that axis points at the camera (a rotated head did exactly that: the
// shade was in view and its circle had no size).
export function screenCircle({ THREE, camera, middle, radius, width, height }) {
  camera.updateMatrixWorld();
  const onScreen = (point) => {
    const q = point.clone().project(camera);
    return [((q.x + 1) / 2) * width, ((1 - q.y) / 2) * height];
  };
  const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0).normalize();
  const [x, y] = onScreen(middle);
  const [ex, ey] = onScreen(middle.clone().addScaledVector(right, radius));
  return { x, y, r: Math.hypot(ex - x, ey - y) };
}

// The head: a ball of `radius` in the head bone's own units (the bone may be scaled) round `centre` in its frame.
export function headCircle({ THREE, camera, head, centre, radius, width, height }) {
  head.updateWorldMatrix(true, false);
  const middle = head.localToWorld(new THREE.Vector3(...centre));
  return { ...screenCircle({ THREE, camera, middle, radius: radius * head.matrixWorld.getMaxScaleOnAxis(), width, height }), middle };
}

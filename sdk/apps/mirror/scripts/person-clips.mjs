// Full-body clips for the person, retargeted at build time from the Quaternius Universal Animation Library 1 and 2
// (CC0, hash-pinned copies that carry the original licence file) onto the MakeHuman game rig. Both rigs use the same
// mannequin bone names. The target rig is first turned into the source's T-pose by aligning each bone's direction to
// its child, then every frame copies each bone's world rotation change from that pose, so differing bind axes cancel.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { AnimationMixer, LoopOnce, Matrix4, Object3D, Quaternion, Vector3 } from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';

const RELEASE = 'https://raw.githubusercontent.com/NafisRayan/Animate-Rigged-Humanoid-No-Blender/5821923af517ac5fdc82505faa92a0d575fc1b1a/'
  + 'Universal%20Animation%20Library%5BStandard%5D/Universal%20Animation%20Library%5BStandard%5D/Unreal-Godot/';
const PACKS = {
  UAL1: 'be684571ed655a1b892c2c07e6e2aeca053b606c442d34004adaf1d944090d01',
  UAL2: '814eee878f82934992d3ea746c539df25e981487109c591f5efbb8dd03286f99',
};
// name in the person's GLB: [pack, source clip]
export const CLIPS = {
  dance: ['UAL1', 'Dance_Loop'],
  gesture: ['UAL1', 'Idle_Talking_Loop'],
  walk: ['UAL1', 'Walk_Loop'],
  drink: ['UAL2', 'Consume'],
};
const FPS = 20;

// Each aligned bone points at this child; hands and feet also align their side axis.
const CHAIN = {
  pelvis: 'spine_01', spine_01: 'spine_02', spine_02: 'spine_03', spine_03: 'neck_01', neck_01: 'head',
  thigh_l: 'calf_l', calf_l: 'foot_l', thigh_r: 'calf_r', calf_r: 'foot_r', foot_l: 'ball_l', foot_r: 'ball_r',
};
for (const s of ['l', 'r']) {
  Object.assign(CHAIN, { ['clavicle_' + s]: 'upperarm_' + s, ['upperarm_' + s]: 'lowerarm_' + s, ['lowerarm_' + s]: 'hand_' + s,
    ['hand_' + s]: 'middle_01_' + s });
  for (const f of ['index', 'middle', 'ring', 'pinky', 'thumb'])
    Object.assign(CHAIN, { [`${f}_01_${s}`]: `${f}_02_${s}`, [`${f}_02_${s}`]: `${f}_03_${s}` });
}
const SIDE = { hand_l: ['index_01_l', 'pinky_01_l'], hand_r: ['index_01_r', 'pinky_01_r'] };

async function pack(name) {
  const path = `.model/${name}_Standard_RM.glb`;
  if (!existsSync(path)) execFileSync('curl', ['-fsSL', RELEASE + name + '_Standard_RM.glb', '-o', path]);
  const bytes = readFileSync(path);
  const digest = createHash('sha256').update(bytes).digest('hex');
  if (PACKS[name] && digest !== PACKS[name]) throw Error(`Unexpected ${name} source file`);
  return new GLTFLoader().parseAsync(new Uint8Array(bytes).buffer, '');
}

const canon = name => name === 'Head' ? 'head' : name;
const world = node => node.getWorldPosition(new Vector3());
const turn = node => node.getWorldQuaternion(new Quaternion());

// Rotate `node` in world space by `q`, keeping its children's world placement following it.
function rotateWorld(node, q) {
  const parent = node.parent.getWorldQuaternion(new Quaternion());
  const next = q.clone().multiply(turn(node));
  node.quaternion.copy(parent.invert().multiply(next));
  node.updateMatrixWorld(true);
}

/** Adds the clips to a glTF-Transform document whose skin is the MakeHuman game rig. */
export async function clips(doc) {
  const root = doc.getRoot();
  const skin = root.listSkins()[0];
  // The target rig as three.js objects, from the document's own rest transforms.
  const made = new Map();
  const build = node => {
    if (made.has(node)) return made.get(node);
    const object = new Object3D();
    object.name = node.getName();
    object.position.fromArray(node.getTranslation());
    object.quaternion.fromArray(node.getRotation());
    object.scale.fromArray(node.getScale());
    made.set(node, object);
    for (const child of node.listChildren()) object.add(build(child));
    return object;
  };
  const top = skin.listJoints()[0];
  let ancestor = top;
  while (ancestor.getParentNode?.()) ancestor = ancestor.getParentNode();
  const target = new Object3D().add(build(ancestor));
  target.updateMatrixWorld(true);
  const tBone = new Map([...made.values()].map(o => [o.name, o]));

  const sources = {};
  for (const name of new Set(Object.values(CLIPS).map(([p]) => p))) sources[name] = await pack(name);

  // The source's T-pose from its own A_TPose clip, and the target turned into it.
  const ual = sources.UAL1;
  const sBone = new Map();
  ual.scene.traverse(o => { if (o.isBone || o.type === 'Bone' || o.name) sBone.set(canon(o.name), o); });
  const mixer = new AnimationMixer(ual.scene);
  const pose = clip => {
    mixer.stopAllAction();
    const action = mixer.clipAction(clip).setLoop(LoopOnce, 1);
    action.clampWhenFinished = true;
    action.play();
    return action;
  };
  pose(ual.animations.find(c => c.name === 'A_TPose'));
  mixer.setTime(0);
  ual.scene.updateMatrixWorld(true);
  const sRest = new Map(), tRest = new Map();
  const order = [];
  target.traverse(o => { if (sBone.has(o.name) && o.name !== 'root') order.push(o.name); });
  for (const name of order) {
    const child = CHAIN[name];
    if (child && tBone.has(child) && sBone.has(child)) {
      const from = world(tBone.get(child)).sub(world(tBone.get(name))).normalize();
      const to = world(sBone.get(child)).sub(world(sBone.get(name))).normalize();
      rotateWorld(tBone.get(name), new Quaternion().setFromUnitVectors(from, to));
      if (SIDE[name]) {
        const [a, b] = SIDE[name];
        const axis = to;
        const flat = v => v.sub(axis.clone().multiplyScalar(v.dot(axis))).normalize();
        const tSide = flat(world(tBone.get(a)).sub(world(tBone.get(b))));
        const sSide = flat(world(sBone.get(a)).sub(world(sBone.get(b))));
        rotateWorld(tBone.get(name), new Quaternion().setFromUnitVectors(tSide, sSide));
      }
    }
  }
  for (const name of order) { sRest.set(name, turn(sBone.get(name))); tRest.set(name, turn(tBone.get(name))); }
  const tHip = world(tBone.get('pelvis')).y, sHip = world(sBone.get('pelvis')).y;
  const ratio = tHip / sHip;
  const pelvisParent = tBone.get('pelvis').parent;
  const toParent = new Matrix4().copy(pelvisParent.matrixWorld).invert();

  const nodeOf = new Map(skin.listJoints().map(j => [j.getName(), j]));
  const meta = {};
  for (const [name, [packName, source]] of Object.entries(CLIPS)) {
    const from = sources[packName];
    const bones = new Map();
    from.scene.traverse(o => bones.set(canon(o.name), o));
    const clipMixer = new AnimationMixer(from.scene);
    const clip = from.animations.find(c => c.name === source);
    if (!clip) throw Error('Missing source clip ' + source);
    const action = clipMixer.clipAction(clip).setLoop(LoopOnce, 1);
    action.clampWhenFinished = true;
    action.play();
    const frames = Math.max(2, Math.round(FPS * clip.duration) + 1);
    const times = [], rotations = new Map(order.map(n => [n, []])), hips = [];
    let start = null, end = null;
    const parentQ = new Map();
    for (let i = 0; i < frames; i++) {
      const t = clip.duration * i / (frames - 1);
      clipMixer.setTime(t);
      from.scene.updateMatrixWorld(true);
      times.push(t);
      parentQ.clear();
      const rootAt = world(bones.get('root'));
      start ??= rootAt.clone();
      end = rootAt.clone();
      for (const bone of order) {
        const src = bones.get(bone);
        if (!src) continue;
        const q = turn(src).multiply(sRest.get(bone).clone().invert()).multiply(tRest.get(bone));
        parentQ.set(bone, q);
        const t3 = tBone.get(bone);
        const parent = parentQ.get(t3.parent.name) ?? turn(t3.parent);
        const local = parent.clone().invert().multiply(q);
        const list = rotations.get(bone);
        const prev = list.length ? list.slice(-4) : null;
        if (prev && prev[0] * local.x + prev[1] * local.y + prev[2] * local.z + prev[3] * local.w < 0)
          local.set(-local.x, -local.y, -local.z, -local.w);
        list.push(local.x, local.y, local.z, local.w);
      }
      // Hips in place: the clip's own travel goes into its speed, not into the pelvis.
      const hip = world(bones.get('pelvis')).sub(rootAt).multiplyScalar(ratio);
      hip.y = world(bones.get('pelvis')).y * ratio;
      hip.applyMatrix4(toParent);
      hips.push(hip.x, hip.y, hip.z);
    }
    const travel = end.sub(start).multiplyScalar(ratio);
    meta[name] = { duration: clip.duration, speed: Math.hypot(travel.x, travel.z) / clip.duration };
    const animation = doc.createAnimation(name);
    const input = doc.createAccessor().setType('SCALAR').setArray(new Float32Array(times));
    const channel = (node, path, values, type) => {
      const sampler = doc.createAnimationSampler().setInput(input).setInterpolation('LINEAR')
        .setOutput(doc.createAccessor().setType(type).setArray(new Float32Array(values)));
      animation.addSampler(sampler).addChannel(doc.createAnimationChannel().setTargetNode(node).setTargetPath(path).setSampler(sampler));
    };
    for (const [bone, values] of rotations) if (values.length && nodeOf.has(bone)) channel(nodeOf.get(bone), 'rotation', values, 'VEC4');
    channel(nodeOf.get('pelvis'), 'translation', hips, 'VEC3');
  }
  return meta;
}

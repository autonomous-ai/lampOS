// Quaternius UAL 1 Standard (CC0), root-motion edition. The MakeHuman bind
// axes differ, so keep body-space landmarks instead of copying local rotations.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { AnimationMixer, LoopOnce, Vector3 } from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';

export async function motion() {
  const path = '.model/UAL1_Standard_RM.glb';
  const pack = 'Universal%20Animation%20Library%5BStandard%5D/';
  const release = '5821923af517ac5fdc82505faa92a0d575fc1b1a';
  if (!existsSync(path)) {
    execFileSync('curl', ['-fsSL', 'https://raw.githubusercontent.com/NafisRayan/Animate-Rigged-Humanoid-No-Blender/'
      + release + '/' + pack + pack + 'Unreal-Godot/UAL1_Standard_RM.glb', '-o', path]);
  }
  const bytes = readFileSync(path);
  if (createHash('sha256').update(bytes).digest('hex') !== 'be684571ed655a1b892c2c07e6e2aeca053b606c442d34004adaf1d944090d01')
    throw Error('Unexpected UAL 1 source file');
  const {scene, animations} = await new GLTFLoader().parseAsync(new Uint8Array(bytes).buffer, '');
  const mixer = new AnimationMixer(scene);
  const pos = name => scene.getObjectByName(name).getWorldPosition(new Vector3());

  function sample(name, measure) {
    mixer.stopAllAction();
    const clip = animations.find(c => c.name === name);
    const action = mixer.clipAction(clip).setLoop(LoopOnce, 1);
    action.clampWhenFinished = true;
    action.play();
    const frames = Math.round(20 * clip.duration);
    const tracks = {};
    for (let i=0; i<=frames; i++) {
      mixer.setTime(clip.duration * i / frames);
      for (const [key,value] of Object.entries(measure(pos('pelvis'))))
        (tracks[key] ??= []).push(Math.round(value * 1000));
    }
    return { duration: clip.duration, tracks };
  }
  const posture = hip => ({
    height: hip.y, sway: hip.x, forward: hip.z,
    pitch: Math.atan2(pos('Head').z - hip.z, pos('Head').y - hip.y),
  });
  const gesture = hip => ({
    left: pos('hand_l').y - hip.y, right: pos('hand_r').y - hip.y,
    nod: pos('Head').z - hip.z, twist: pos('upperarm_r').z - pos('upperarm_l').z,
  });
  return {
    sit: sample('Sitting_Enter', posture), stand: sample('Sitting_Exit', posture),
    seated: sample('Sitting_Idle_Loop', posture), idle: sample('Idle_Loop', posture),
    talk: sample('Sitting_Talking_Loop', gesture), speak: sample('Idle_Talking_Loop', gesture),
    walk: sample('Walk_Loop', hip => {
      const tracks = { distance: pos('root').z, sway: hip.x };
      for (const side of ['l','r']) {
        const foot = pos('foot_'+side);
        tracks['reach_'+side] = foot.z-hip.z;
        tracks['lift_'+side] = foot.y;
        tracks['roll_'+side] = pos('ball_'+side).y-foot.y;
        tracks['arm_'+side] = pos('hand_'+side).z-hip.z;
      }
      return tracks;
    }),
  };
}

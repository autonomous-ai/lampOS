import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Bone, Group, Vector3 } from 'three';
import { place, type Action } from '../../src/person.ts';

// Test the actual exported skeleton without a graphics context or texture decoder.
test('morning person reaches the keyboard, sits, stands and gestures', () => {
  const glb = readFileSync('public/person.glb');
  assert.ok(glb.length < 1_200_000);
  const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
  assert.ok(json.extensionsRequired.includes('KHR_texture_basisu'));
  assert.ok(json.extensionsRequired.includes('EXT_meshopt_compression'));
  const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
  const bones = nodes.map(n => {
    const bone = new Bone();
    bone.name = n.name;
    if (n.translation) bone.position.fromArray(n.translation);
    return bone;
  });
  nodes.forEach((n,i) => n.children?.forEach(c => bones[i].add(bones[c])));
  const model = new Group().add(bones[0]);
  model.userData.motion = json.scenes[0].extras.motion;
  const triangles = json.meshes.flatMap((m: { primitives: { indices:number }[] }) => m.primitives)
    .reduce((sum:number, p:{indices:number}) => sum + json.accessors[p.indices].count/3, 0);
  assert.ok(triangles <= 30000);
  const chair = new Group();
  chair.position.set(.19,-.73,.69);
  chair.rotation.y = Math.PI+.41;
  const person = place(model,chair,new Vector3(-.42,.24,-.1));
  const at = (name:string) => model.getObjectByName(name)!.getWorldPosition(new Vector3());
  function play(action:Action, frames = 100) {
    person.play(action);
    for (let i=0; i<frames; i++) person.update(1/60);
    assert.ok(bones.every(b => b.quaternion.toArray().every(Number.isFinite)));
  }
  play('type');
  for (const side of ['l','r']) {
    const tip = at('index_03_'+side);
    assert.ok(tip.y > .03 && tip.y < .08 && Math.abs(tip.z-.116) < .08);
  }
  const typing = at('head');
  play('lean');
  assert.ok(at('head').z > typing.z+.1);
  assert.ok(at('index_03_r').y > 0);
  play('look');
  person.lookAt(new Vector3(1,.2,0));
  const before = at('eye_l');
  for (let i=0; i<60; i++) person.update(1/60);
  assert.ok(before.distanceTo(at('eye_l')) > .04);
  play('stand');
  assert.ok(at('head').y > typing.y+.35);
  play('wave');
  assert.ok(at('index_03_r').y > at('head').y);
  play('talk');
  assert.ok(at('hand_l').y > .18);
  play('walk',1);
  assert.ok(at('pelvis').x > 1.5);
  for (let i=0; i<150; i++) person.update(1/60);
  assert.ok(at('pelvis').x < .25);
  play('sit');
  assert.ok(at('head').y < .55);
});

test('the offline decoder ships with its license', () => {
  const license = readFileSync('public/assets/basis_transcoder.LICENSE.txt', 'utf8');
  assert.match(license, /Apache License\s+Version 2\.0/);
  assert.match(license, /END OF TERMS AND CONDITIONS/);
  assert.match(license, /Binomial LLC/);
});

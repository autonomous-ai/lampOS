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

  // The scenario moves. Clip-driven ones need the clips (checked in the GLB below); the aimed ones run here.
  play('squat', 72); // the bottom of the first squat, 1.2 s in
  const floor = chair.position.y;
  assert.ok(at('pelvis').y - floor < .62, 'hips go low in a squat');
  for (const side of ['l','r']) assert.ok(Math.abs(at('foot_'+side).y - floor - .085) < .06, 'feet stay on the floor');
  assert.ok(at('hand_l').y - floor > .7, 'arms come forward');
  play('plank', 60);
  assert.ok(Math.abs(at('head').y - at('pelvis').y) < .35, 'a plank is straight and low');
  assert.ok(at('head').y - floor < .6);
  play('cards', 60);
  assert.ok(at('hand_l').y > -.05 && at('hand_l').y < .35, 'cards are held over the table');
  play('write', 60);
  assert.ok(at('hand_r').y > -.05 && at('hand_r').y < .2, 'the writing hand is at the desk');
  play('read', 60);
  assert.ok(at('hand_r').y > -.05 && at('hand_r').y < .2, 'the reading finger is on the page');
  assert.ok(at('head').y < .5, 'the head is down over the book');
  for (const move of ['toast','dance','luggage','cook','gesture','stroll'] as const) play(move, 30);
  const names = json.animations.map((a: { name: string }) => a.name);
  for (const clip of ['dance','gesture','drink','walk']) assert.ok(names.includes(clip), clip);
  assert.ok(json.scenes[0].extras.clips.walk.speed > .5);
});

test('the offline decoder ships with its license', () => {
  const license = readFileSync('public/assets/basis_transcoder.LICENSE.txt', 'utf8');
  assert.match(license, /Apache License\s+Version 2\.0/);
  assert.match(license, /END OF TERMS AND CONDITIONS/);
  assert.match(license, /Binomial LLC/);
});

test('every look types, stands, squats and sits on its own legs', () => {
  for (const look of ['ana', 'ben', 'kim', 'elder', 'young', 'ren', 'teen']) {
    const glb = readFileSync(`public/people/${look}.glb`);
    assert.ok(glb.length < 1_100_000, look + ' is small');
    const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
    const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
    const bones = nodes.map(n => {
      const bone = new Bone();
      bone.name = n.name;
      if (n.translation) bone.position.fromArray(n.translation);
      return bone;
    });
    nodes.forEach((n, i) => n.children?.forEach(c => bones[i].add(bones[c])));
    const model = new Group().add(bones[0]);
    model.userData = json.scenes[0].extras;
    assert.equal(model.userData.look, look);
    const chair = new Group();
    chair.position.set(.19, -.73, .69);
    chair.rotation.y = Math.PI + .41;
    const person = place(model, chair, new Vector3(-.42, .24, -.1));
    const at = (name: string) => model.getObjectByName(name)!.getWorldPosition(new Vector3());
    for (const [action, frames] of [['type', 100], ['stand', 100], ['squat', 72], ['sit', 100]] as const) {
      person.play(action);
      for (let i = 0; i < frames; i++) person.update(1 / 60);
      assert.ok(bones.every(b => b.quaternion.toArray().every(Number.isFinite)), `${look} ${action} is finite`);
      for (const side of ['l', 'r']) assert.ok(at('foot_' + side).y - chair.position.y < .2, `${look} ${action}: feet down`);
      if (action === 'type') assert.ok(Math.abs(at('index_03_r').y) < .12, `${look} reaches the keys`);
      if (action === 'stand') assert.ok(at('head').y - chair.position.y > (look === 'teen' ? 1.05 : 1.3), `${look} stands up`);
    }
  }
});

test('people who leave are gone for good: registry back to baseline, their own materials disposed', async () => {
  const { leave, peopleRegistered } = await import('../../src/person.ts');
  const { Mesh, BoxGeometry, MeshPhysicalMaterial } = await import('three');
  const glb = readFileSync('public/person.glb');
  const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
  const build = () => {
    const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
    const bones = nodes.map(n => { const b = new Bone(); b.name = n.name; if (n.translation) b.position.fromArray(n.translation); return b; });
    nodes.forEach((n, i) => n.children?.forEach(c => bones[i].add(bones[c])));
    const model = new Group().add(bones[0]);
    model.userData = json.scenes[0].extras;
    return model;
  };
  const baseline = peopleRegistered();
  const shared = new BoxGeometry();   // a look's geometry, shared by everyone wearing it
  let disposed = 0;
  for (let i = 0; i < 10; i++) {
    const model = build();
    const material = new MeshPhysicalMaterial();
    material.addEventListener('dispose', () => disposed++);
    model.add(new Mesh(shared, material));
    const room = new Group().add(model);
    const chair = new Group();
    const person = place(model, chair, new Vector3());
    person.play('cards');                // props in hand too
    person.update(1 / 60);
    assert.equal(peopleRegistered(), baseline + 1);
    leave(person, model);
    assert.equal(room.children.length, 0);
  }
  assert.equal(peopleRegistered(), baseline, 'the registry is back where it started');
  assert.equal(disposed, 10, 'each person\'s own material was disposed');
  assert.ok(shared.attributes.position.array.length > 0, 'shared geometry stays');
});

test('someone still arriving when their room closes leaves at once instead of joining it', async () => {
  const { unlessClosed } = await import('../../src/person.ts');
  let closed = false, disposed = 0, finish: (p: { dispose(): void }) => void = () => {};
  const arriving = new Promise<{ dispose(): void }>(done => { finish = done; });
  const joined = unlessClosed(() => closed, arriving);
  closed = true;                                    // the office closes while the person compiles
  finish({ dispose: () => { disposed++; } });
  await assert.rejects(joined, /Room closed/);
  assert.equal(disposed, 1);
  // Still open: the person joins and nothing is disposed.
  const open = await unlessClosed(() => false, Promise.resolve({ dispose: () => { disposed++; } }));
  assert.equal(typeof open.dispose, 'function');
  assert.equal(disposed, 1);
  // And the office uses it for both arrivals, after the await and before anyone is kept.
  const office = readFileSync('src/office.ts', 'utf8');
  assert.match(office, /await unlessClosed\(\(\) => this\.disposed, addPerson\(/);
  assert.match(office, /await unlessClosed\(\(\) => this\.disposed, this\.loadingPerson\)/);
  assert.ok(office.indexOf('await unlessClosed(() => this.disposed, addPerson(') < office.indexOf('this.people.push(person);'));
});

test('only the parts whose shadow can show cast one', async () => {
  const { shadowless } = await import('../../src/person.ts');
  for (const name of ['eyes', 'eyelashes01', 'eyebrow006', 'teeth_front', 'tongue01']) assert.ok(shadowless(name), name);
  for (const name of ['body', 'short04', 'ponytail01', 'toigo_fisherman_sweater', 'shoes02', 'beard_short', 'spamrakuen_tbm_glasses_frames_01'])
    assert.ok(!shadowless(name), name);
});

test('the culling sphere around the pelvis holds every pose of every look', async () => {
  const { BODY_RADIUS } = await import('../../src/person.ts');
  for (const file of ['public/person.glb', ...['ana', 'ben', 'kim', 'elder', 'young', 'ren', 'teen'].map(look => `public/people/${look}.glb`)]) {
    const glb = readFileSync(file);
    const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
    const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
    // Bones keep their lengths in any pose, so no joint gets farther from the pelvis than the bone lengths along its
    // chain; 0.3 m more covers the skull above the head joint, hair, fingertips, toes and clothes.
    let reach = 0;
    const walk = (index: number, along: number) => {
      reach = Math.max(reach, along);
      for (const child of nodes[index].children ?? []) walk(child, along + new Vector3().fromArray(nodes[child].translation ?? [0, 0, 0]).length());
    };
    walk(nodes.findIndex(n => n.name === 'pelvis'), 0);
    assert.ok(reach > .8, `${file} has a skeleton`);
    assert.ok(reach + .3 <= BODY_RADIUS, `${file} reaches ${reach.toFixed(2)} m from its pelvis`);
  }
});

test('a clap, a laugh, a yawn and a stretch keep a seated person seated, and the face takes part', async () => {
  const { postureMoves } = await import('../../src/moves.ts');
  const glb = readFileSync('public/people/kim.glb');
  const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
  const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
  const bones = nodes.map(n => { const bone = new Bone(); bone.name = n.name; if (n.translation) bone.position.fromArray(n.translation); return bone; });
  nodes.forEach((n, i) => n.children?.forEach(c => bones[i].add(bones[c])));
  const model = new Group().add(bones[0]);
  model.userData = json.scenes[0].extras;
  const chair = new Group();
  chair.position.set(.19, -.73, .69);
  const person = place(model, chair, new Vector3(-.42, .24, -.1));
  const at = (name: string) => model.getObjectByName(name)!.getWorldPosition(new Vector3());
  person.play('sit');
  for (let i = 0; i < 120; i++) person.update(1 / 60);
  const seat = at('pelvis').y;
  for (const move of postureMoves) {
    person.play(move);
    let lowest = Infinity, highest = -Infinity, wrist = -Infinity;
    for (let i = 0; i < 60 * 4; i++) {
      person.update(1 / 60);
      lowest = Math.min(lowest, at('pelvis').y); highest = Math.max(highest, at('pelvis').y);
      wrist = Math.max(wrist, at('hand_r').y - at('head').y);
    }
    assert.ok(Math.abs(lowest - seat) < .03 && Math.abs(highest - seat) < .03, `${move}: stays seated`);
    assert.ok(bones.every(b => b.quaternion.toArray().every(Number.isFinite)), `${move} is finite`);
    if (move === 'stretch') assert.ok(wrist > .1, 'the stretch lifts the hands above the head');
    if (move === 'yawn') assert.ok(wrist > -.2, 'a hand comes up to the mouth');
  }
  person.play('sit');
  for (let i = 0; i < 120; i++) person.update(1 / 60);
  assert.ok(Math.abs(at('pelvis').y - seat) < .03, 'and back to sitting');
});

test('someone whose first action is a yawn is standing, not sitting on nothing', () => {
  const glb = readFileSync('public/people/ben.glb');
  const json = JSON.parse(glb.toString('utf8', 20, 20 + glb.readUInt32LE(12)));
  const nodes: { name: string; translation?: number[]; children?: number[] }[] = json.nodes;
  const bones = nodes.map(n => { const bone = new Bone(); bone.name = n.name; if (n.translation) bone.position.fromArray(n.translation); return bone; });
  nodes.forEach((n, i) => n.children?.forEach(c => bones[i].add(bones[c])));
  const model = new Group().add(bones[0]);
  model.userData = json.scenes[0].extras;
  const spot = new Group();
  spot.position.set(1, -.73, .3);
  const person = place(model, spot, new Vector3(-.42, .24, -.1));
  person.play('yawn');
  for (let i = 0; i < 60; i++) person.update(1 / 60);
  assert.ok(model.getObjectByName('head')!.getWorldPosition(new Vector3()).y - spot.position.y > 1.3, 'stands');
});

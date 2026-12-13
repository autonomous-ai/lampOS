import assert from 'node:assert/strict';
import test from 'node:test';
import { sha } from './clips.mjs';
import { tables } from './night-tables.mjs';

function sample() {
  const map = [];
  const root = {complete:true, code:0, segments:2, closed_blocks:4, plays:[], blocks:[],
    events:[6,20,60].map((m) => ({kind:'silence', ms:m*60000, quiet:m !== 20})).concat({kind:'restart'})};
  const parts = [1,2].map((segment) => {
    const blocks = [], plays = [];
    for (const [id,leg,block,completed,sound_ms] of segment === 1
      ? [['tell0','teach',1,true,900], ['repeat','loop',2,false,1000]]
      : [['repeat','loop',3,true,3000], ['story5','interrupt',4,false,null],
         ['cut5','interrupt',4,true,600]]) {
      const cut = id === 'cut5';
      const position = map.length+1;
      const target_request = block === 2 ? null : position;
      map.push({position,block,wake_position:position - Number(cut),
        wake_id:cut ? null : id === 'repeat' ? '50c0ed22' : 'ce5bd67a',skipped:false});
      if (!cut) blocks.push({block,start_ms:block*100,end_ms:block*100+10});
      plays.push({id,leg,position,epoch:segment,block,completed,sound_ms,target_request,
        waits:{wake:'silent'},cut_attempt:id === 'story5'});
    }
    root.plays.push(...plays);
    root.blocks.push(...blocks);
    const raw = JSON.stringify({segment,phase:'long',list:'long',arm:'claude',complete:true,blocks,plays});
    return {raw,report:{segment,collection_sha256:sha(raw),rows:plays,block_interruptions:1,
      timing_only:false,snapshot_session_lost_ms:[1800000000000]}};
  });
  return {parts,map,root};
}
test('position join, repeated clips, independent sound, cut-ins and overlapping loss snapshots', () => {
  const {parts,map,root} = sample();
  const text = tables(parts,map,root);
  assert.match(text,/final 5\/4\/3\/0\/4\/950\/3000\/0\/1/);
  assert.match(text,/50c0ed22 sealed 2\/1\/1\/0\/2\/2000\/3000/);
  assert.match(text,/ce5bd67a extras 2\/2\/1/);
  assert.match(text,/E2 cut 1\/1\/1/);
  assert.match(text,/E1 tell C---------/);
  assert.match(text,/quiet6\/20\/60 1\/0\/1/);
  assert.match(text,/snapshotLosses 0\/2\/1/);
  assert(!text.includes('repeat'));
});
test('prefix permits later mapping rows, timing-only is explicit and skips stay separate', () => {
  const {parts,map} = sample();
  const p = parts[0];
  const c = JSON.parse(p.raw);
  c.plays[1].skip = 'target_busy';
  map[1].skipped = true;
  p.raw = JSON.stringify(c);
  Object.assign(p.report, {collection_sha256:sha(p.raw),timing_only:true});
  const text = tables([p],map);
  assert.match(text,/prefix 1\/1\/1\/1\/1\/900/);
  assert.match(text,/snapshotLosses 1\/0\/0/);
});
test('refuse mismatched, incomplete or out of order receipts', () => {
  for (const change of [
    ({parts}) => parts.reverse(),
    ({parts}) => parts[0].raw += ' ',
    ({map}) => map[0].wake_id = 'unknown',
    ({map}) => map[4].wake_position = 2,
    ({map}) => map[1].position = 1,
    ({root}) => root.complete = false,
    ({root}) => root.segments = 1,
    ({parts}) => parts[1].report.rows[0].id = 'other',
    ({parts}) => parts[1].report.rows[0].leg = 'private',
  ]) {
    const data = sample();
    change(data);
    assert.throws(() => tables(data.parts,data.map,data.root));
  }
});

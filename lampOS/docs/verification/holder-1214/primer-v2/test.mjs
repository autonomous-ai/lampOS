import {mayRetry} from './primer.mjs';
import {fixed} from './eight.mjs';
import assert from 'node:assert/strict';
const a={waits:{wake:'silent',target:'silent'}};
assert(mayRetry(a,[],[]));
for(const r of [{kind:'chat'},{kind:'marker'},{call:true},{code:'call_sure'}])assert(!mayRetry(a,[r],[]));
for(const r of [{gap:true},{positive:true},{verdict:'answered'}])assert(!mayRetry(a,[],[r]));
assert(!mayRetry({waits:{wake:'rested',target:'silent'}},[],[]));
console.log(fixed(process.env)[0].clip.target.digest);

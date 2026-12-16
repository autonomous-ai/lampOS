// Derive the explicitly approved physical-build freeze; never edit a previous freeze.
import {readFileSync,writeFileSync,mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {freezeRequests,bindComparator,hash} from './eval.mjs';
const read=name=>JSON.parse(readFileSync(new URL('data/'+name,import.meta.url),'utf8'));
const directory=process.argv[2];if(!directory)throw Error('usage: node prepare-physical.mjs NEW_OUTPUT_DIRECTORY');
const amendment=read('physical/build-18263.json'),parent=read('requests-v1.json');
if(parent.sha256!==amendment.parent_request_freeze_sha256)throw Error('Wrong parent freeze');
const {request_freeze_sha256,bound_freeze_sha256,...change}=amendment;
const corpus={...parent.data.corpus,lamp_baseline_build:amendment.build,baseline_change:change};
// Only the collection build in the rubric changes; scoring criteria stay byte-for-byte identical.
const oldLine='The holder verifies build 18217 and records route';
if(parent.data.rubric.split(oldLine).length!==2)throw Error('Unexpected parent rubric');
const rubric=parent.data.rubric.replace(oldLine,`The holder verifies build ${amendment.build} and records route`);
const requests=freezeRequests(corpus,rubric),bound=bindComparator(requests,read('comparator-v1.json'));
if(hash(corpus.requests)!==amendment.unchanged_requests_sha256)throw Error('Questions changed');
if(requests.sha256!==amendment.request_freeze_sha256||bound.sha256!==amendment.bound_freeze_sha256)throw Error('Derived freeze differs from pinned digests');
mkdirSync(directory,{mode:0o700});
for(const[name,value]of [['requests.json',requests],['frozen.json',bound]])writeFileSync(join(directory,name),JSON.stringify(value,null,2)+'\n',{mode:0o600,flag:'wx'});
console.log(JSON.stringify({build:amendment.build,request_freeze_sha256:requests.sha256,bound_freeze_sha256:bound.sha256}));

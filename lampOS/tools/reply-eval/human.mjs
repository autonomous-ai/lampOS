// Office-network rating form. Only anonymous packets are served; the identity key stays local.
import { createServer } from 'node:http';
import { createHmac } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from 'node:fs';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { score } from './eval.mjs';
import { validatePrivacy } from './privacy.mjs';
const here = dirname(fileURLToPath(import.meta.url));
const need = (condition, message) => { if (!condition) throw new Error(message); };
function swapSides(bundle,rater,id){
  return (createHmac('sha256',bundle.sha256).update(`human-side-v1:${rater}:${id}`).digest()[0]&1)===1;
}
function canonicalChoice(bundle,vote){
  return swapSides(bundle,vote.rater,vote.pair_id)&&['left','right'].includes(vote.choice)?(vote.choice==='left'?'right':'left'):vote.choice;
}
export function session(bundle, rater, receipt) {
  return sessionWithPrivacy(bundle, rater, receipt ? validatePrivacy(bundle, receipt) : null);
}
function sessionWithPrivacy(bundle, rater, privacy) {
  need(Number.isInteger(rater) && rater >= 1 && rater <= 7, 'rater must be 1..7');
  const { packet } = bundle.data;
  const answers = new Map(packet.data.answers.map(a => [a.id, a]));
  const items = Array.from({ length: 30 }, (_, index) => {
    const position = (rater - 1) * 30 + index;
    const pair = packet.data.pairs[position % 200];
    if (privacy?.withheld.has(pair.id)) return null;
    // A pair with an unrun attempt is never served: it can't earn a win, and it
    // stays in the 200 as missing (#9695, 9 Dec: the PM's measurement-only panel).
    if ([pair.left, pair.right].some(id => answers.get(id).status === 'not_run')) return null;
    const swap=swapSides(bundle,rater,pair.id);
    const left = answers.get(swap?pair.right:pair.left), right = answers.get(swap?pair.left:pair.right);
    // No expected answer or character rubric: this is a preference decision.
    return { id: pair.id, primary: position < 200, prompt: left.prompt, context: left.context,
      left: { reply: left.reply, status: left.status }, right: { reply: right.reply, status: right.status } };
  }).filter(Boolean);
  const unrun = Array.from({ length: 30 }, (_, index) => packet.data.pairs[((rater - 1) * 30 + index) % 200])
    .filter(pair => [pair.left, pair.right].some(id => answers.get(id).status === 'not_run')).length;
  return { packet_sha256: packet.sha256, ...(privacy ? { export_sha256: privacy.sha256, withheld_assigned: 30 - unrun - items.length } : {}), unrun_assigned: unrun, rater, items };
}
function validateVote(bundle, vote, privacy) {
  const s = sessionWithPrivacy(bundle, vote.rater, privacy);
  need(vote.export_sha256 === s.export_sha256, 'wrong privacy export');
  need(vote.packet_sha256 === s.packet_sha256, 'wrong packet');
  const item = s.items.find(p => p.id === vote.pair_id);
  need(item, 'pair is not assigned to this rater');
  need(['left', 'right', 'tie', 'neither'].includes(vote.choice), 'choose left, right, tie or neither');
  need(typeof vote.identity_known === 'boolean', 'identity disclosure answer required');
  need(vote.human === true, 'human rater confirmation required');
  need(Number.isFinite(vote.elapsed_ms) && vote.elapsed_ms >= 0, 'elapsed time required');
  return { packet_sha256: vote.packet_sha256, ...(s.export_sha256 ? { export_sha256: s.export_sha256 } : {}), rater: vote.rater, pair_id: vote.pair_id, choice: vote.choice,
    identity_known: vote.identity_known, human: true, elapsed_ms: vote.elapsed_ms, primary: item.primary };
}
export function summarizeHuman(bundle, votes, receipt) {
  const privacy = receipt ? validatePrivacy(bundle, receipt) : null;
  const hostTyped=bundle.data.collection.scope==='host_typed';
  score(bundle, []); // Validate the frozen identities, packet and corpus before interpreting votes.
  const accepted = new Map();
  for (const raw of votes) {
    const vote = validateVote(bundle, raw, privacy), key = `${vote.rater}:${vote.pair_id}`;
    need(!accepted.has(key), 'duplicate vote');
    accepted.set(key, vote);
  }
  const unrunPairs=Object.values(bundle.data.pairMap).filter(p=>[p.lamp_answer,p.comparator_answer].some(id=>bundle.data.answerMap[id].status==='not_run')).length;
  let wins = 0, reviewed = 0, ties = 0, losses = 0, neither = 0, known = 0, failed = 0;
  const byLamp = {1:{wins:0,reviewed:0,denominator:100},2:{wins:0,reviewed:0,denominator:100}};
  // The corpus's own kinds (v1's five, or v2's), in the order its answers carry them.
  const byCategory=Object.fromEntries([...new Set(Object.values(bundle.data.answerMap).map(a=>a.category))].map(c=>[c,{wins:0,reviewed:0,denominator:40}]));
  const secondary = [];
  for (const vote of accepted.values()) {
    const pair = bundle.data.pairMap[vote.pair_id];
    if (!vote.primary) { secondary.push(vote); continue; }
    const category=bundle.data.answerMap[pair.lamp_answer].category;
    reviewed++; byLamp[pair.slot].reviewed++; byCategory[category].reviewed++;
    if (vote.identity_known) known++;
    const statuses = [bundle.data.answerMap[pair.lamp_answer].status,bundle.data.answerMap[pair.comparator_answer].status];
    const valid = statuses.every(s => s === 'complete');
    if (!valid) failed++;
    const choice=canonicalChoice(bundle,vote);
    if (choice === 'tie') ties++;
    else if (choice === 'neither') neither++;
    else if (choice === pair.lamp_side && valid) { wins++; byLamp[pair.slot].wins++; byCategory[category].wins++; }
    else if (choice !== pair.lamp_side) losses++;
  }
  return {schema:'reply-eval-human-score/1',packet_sha256:bundle.data.packet.sha256,
    privacy_export_sha256:privacy?.sha256??null,withheld_pairs:privacy?.withheld.size??0,
    scope:bundle.data.collection.scope??'physical_spoken',scope_note:bundle.data.collection.scope_note??null,
    measurement:'human transcript preference; panel attendance is holder-attested, not authenticated by this form',
    wins,denominator:200,rate:wins/200,reviewed,missing:200-reviewed,ties,neither,losses,
    identity_known:known,failed_pairs:failed,not_run_pairs:unrunPairs,collection_complete:unrunPairs===0,by_lamp:hostTyped?null:byLamp,by_slot:byLamp,by_category:byCategory,
    actual_rater_numbers:[...new Set([...accepted.values()].map(v=>v.rater))].sort(),
    elapsed_ms_by_rater:Object.fromEntries([1,2,3,4,5,6,7].map(r=>[r,Math.max(0,...[...accepted.values()].filter(v=>v.rater===r).map(v=>v.elapsed_ms))])),
    secondary_votes:secondary.length,
    secondary_agreement:secondary.reduce((a,v)=>{const primary=[...accepted.values()].find(p=>p.primary&&p.pair_id===v.pair_id);if(primary){a.compared++;if(canonicalChoice(bundle,primary)===canonicalChoice(bundle,v))a.agreed++;}return a;},{agreed:0,compared:0}),
    // Fixed primary assignments prevent extra votes from changing which pairs count more.
    target_met:!hostTyped&&unrunPairs===0&&reviewed===200&&known===0&&wins>=100,
    note:'One preassigned primary vote per pair. The ten extra votes measure agreement only; they never replace a missing primary vote. No population-level inference from this small convenience panel.'};
}
export function ratingServer(bundle, directory, receipt) {
  bundle = structuredClone(bundle);
  receipt = structuredClone(receipt);
  const privacy = validatePrivacy(bundle, receipt);
  // Unrun and withheld pairs are left out of every session (see sessionWithPrivacy): at least one pair must be
  // collected and not withheld, so a fully withheld or unrun packet never opens.
  need(Object.entries(bundle.data.pairMap).some(([id, p]) => !privacy?.withheld.has(id)
    && [p.lamp_answer, p.comparator_answer].every(answer => bundle.data.answerMap[answer].status !== 'not_run')), 'no collected, unwithheld pair to rate');
  mkdirSync(directory,{recursive:true,mode:0o700});
  const binding = join(directory,'packet.json');
  if (existsSync(binding)) need(JSON.parse(readFileSync(binding,'utf8')).sha256 === bundle.data.packet.sha256 && JSON.parse(readFileSync(binding,'utf8')).export_sha256 === privacy.sha256,'ratings directory belongs to another packet or privacy export');
  else writeFileSync(binding,JSON.stringify({sha256:bundle.data.packet.sha256,export_sha256:privacy.sha256}),{flag:'wx',mode:0o600});
  const votes=()=>readdirSync(directory).filter(n=>/^vote-[1-7]-[a-f0-9]{32}\.json$/.test(n)).map(n=>JSON.parse(readFileSync(join(directory,n),'utf8')));
  return createServer(async (req,res)=>{
    const send=(status,value,type='application/json')=>{
      res.writeHead(status,{'Content-Type':type,'Cache-Control':'no-store','X-Content-Type-Options':'nosniff','Referrer-Policy':'no-referrer',
        'Content-Security-Policy':"default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"});
      res.end(type==='application/json'?JSON.stringify(value):value);
    };
    try {
      const url=new URL(req.url,'http://localhost');
      if(req.method==='GET'&&['/','/form.js','/style.css'].includes(url.pathname)){
        const name={'/':'index.html','/form.js':'form.js','/style.css':'style.css'}[url.pathname];
        return send(200,readFileSync(join(here,name)),{'index.html':'text/html; charset=utf-8','form.js':'text/javascript; charset=utf-8','style.css':'text/css; charset=utf-8'}[name]);
      }
      if(req.method==='GET'&&url.pathname==='/api/session'){
        const result=sessionWithPrivacy(bundle,Number(url.searchParams.get('rater')),privacy);
        result.saved=votes().filter(v=>v.rater===result.rater);
        return send(200,result);
      }
      if(req.method==='POST'&&url.pathname==='/api/rating'){
        // A phone page on another origin must not submit ratings to this local service.
        need(req.headers.origin&&new URL(req.headers.origin).host===req.headers.host,'same-origin page required');
        need((req.headers['content-type']??'').startsWith('application/json'),'JSON required');
        let body='';for await(const chunk of req){body+=chunk;need(Buffer.byteLength(body)<=8192,'body too large');}
        const vote=validateVote(bundle,JSON.parse(body),privacy);
        const file=join(directory,`vote-${vote.rater}-${vote.pair_id}.json`);
        if(existsSync(file)) return send(409,{error:'This pair is already saved for this rater.'});
        writeFileSync(file,JSON.stringify({...vote,received_at:new Date().toISOString()})+'\n',{flag:'wx',mode:0o600});
        return send(201,{saved:true});
      }
      return send(404,{error:'Not found'});
    }catch(error){return send(400,{error:error.message});}
  });
}
if(process.argv[1]&&import.meta.url===pathToFileURL(resolve(process.argv[1])).href){
  const [command,privatePath,ratingsDir,privacyPath,host='127.0.0.1',port='8895']=process.argv.slice(2);
  try{
    need((command==='serve'||command==='report')&&privacyPath,'usage: node human.mjs serve PRIVATE RATINGS_DIR PRIVACY [HOST] [PORT] | report PRIVATE RATINGS_DIR PRIVACY');
    const bundle=JSON.parse(readFileSync(privatePath,'utf8'));
    const receipt=JSON.parse(readFileSync(privacyPath,'utf8'));validatePrivacy(bundle,receipt);
    if(command==='report'){
      const votes=readdirSync(ratingsDir).filter(n=>/^vote-[1-7]-[a-f0-9]{32}\.json$/.test(n)).map(n=>JSON.parse(readFileSync(join(ratingsDir,n),'utf8')));
      process.stdout.write(JSON.stringify(summarizeHuman(bundle,votes,receipt),null,2)+'\n');
    }else{
      need(Number.isInteger(Number(port))&&Number(port)>=0&&Number(port)<65536,'invalid port');
      const server=ratingServer(bundle,ratingsDir,receipt);
      server.on('error',error=>{process.stderr.write(`${error.message}\n`);process.exitCode=1;});
      server.listen(Number(port),host,()=>process.stdout.write(`Rating form: http://${host}:${server.address().port}/\n`));
      for(const signal of ['SIGINT','SIGTERM'])process.on(signal,()=>server.close());
    }
  }catch(error){process.stderr.write(`${error.message}\n`);process.exitCode=1;}
}

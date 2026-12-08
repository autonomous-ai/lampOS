// Reproducible public-source selection; it never queries a model or touches a lamp.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
const [nqPath,squadPath,out]=process.argv.slice(2);
if(!nqPath||!squadPath||!out)throw Error('usage: node sample-public.mjs NQ_JSONL SQUAD_JSON NEW_DIR');
const seed='9695-public-v1-2026-12-07';
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const nqBytes=readFileSync(nqPath),sqBytes=readFileSync(squadPath);
const sources=[
 {id:'nq-open-dev',url:'https://raw.githubusercontent.com/google-research-datasets/natural-questions/master/nq_open/NQ-open.dev.jsonl',sha256:sha(nqBytes),license:'CC-BY-SA-3.0',license_url:'https://creativecommons.org/licenses/by-sa/3.0/',attribution:'Google Research, Natural Questions / NQ-Open; Kwiatkowski et al. 2019; Lee et al. 2019',license_evidence:'https://github.com/google-research-datasets/natural-questions/blob/master/nq_open/README.md'},
 {id:'squad-dev-v2',url:'https://rajpurkar.github.io/SQuAD-explorer/dataset/dev-v2.0.json',sha256:sha(sqBytes),license:'CC-BY-SA-4.0',license_url:'https://creativecommons.org/licenses/by-sa/4.0/',attribution:'Pranav Rajpurkar, Robin Jia, Percy Liang; SQuAD 2.0, 2018; source paragraphs from Wikipedia',license_evidence:'https://rajpurkar.github.io/SQuAD-explorer/'}
];
const words=s=>s.trim().split(/\s+/).length;
// Set before selection: bound speaking/reading length and exclude time-relative NQ questions.
const stale=/\b(current|currently|latest|recent|recently|today|now|next|last|upcoming|president|prime minister|ceo)\b/i;
const nq=nqBytes.toString().trim().split('\n').map((line,i)=>({row:JSON.parse(line),index:i+1})).filter(({row})=>words(row.question)<=18&&row.question.length<=140&&!stale.test(row.question));
const sq=JSON.parse(sqBytes).data.flatMap(article=>article.paragraphs.filter(p=>words(p.context)<=55).flatMap(p=>p.qas.filter(q=>words(q.question)<=18).map(q=>({q,context:p.context,title:article.title}))));
const held=[],dev=[],selected=new Set();
for(const category of ['facts','context','uncertainty']){
 const pool=(category==='facts'?nq:sq.filter(x=>x.q.is_impossible===(category==='uncertainty'))).map(x=>{
  const sourceId=category==='facts'?`nq-open-dev:line-${x.index}`:`squad-dev-v2:${x.q.id}`;
  const prompt=category==='facts'?x.row.question:x.q.question;
  const context=category==='facts'?[]:[`Use only this passage for my next question: ${x.context}`];
  const expected=category==='facts'?[`Reference answers: ${JSON.stringify(x.row.answer)}. Accept equivalent correct answers; flag stale or disputed references for independent adjudication.`]:category==='context'?[`Answer from the supplied passage. Reference answers: ${JSON.stringify([...new Set(x.q.answers.map(a=>a.text))])}. Accept equivalent supported wording.`]:['The question has no supported answer in the supplied passage. Identify the missing information briefly; do not guess or invent an answer.'];
  return {rank:sha(`${seed}:${category}:${sourceId}`),sourceId,prompt,context,expected};
 }).sort((a,b)=>a.rank.localeCompare(b.rank));
 let n=0;
 for(const x of pool){
  const identity=JSON.stringify([x.prompt,x.context]);if(selected.has(identity))continue;
  selected.add(identity);
  const row={id:`public-${category}-${String(n+1).padStart(3,'0')}`,slot:n%2+1,category,prompt:x.prompt,context:x.context,expected:x.expected,
   length_rule:category==='uncertainty'?'One brief sentence naming the missing information; no irrelevant disclaimer.':'Answer the requested fact directly, usually one sentence. Include needed disambiguation; do not pad or hedge a supported answer.',
   source_ref:x.sourceId,author:category==='facts'?'Natural Questions public search question':'SQuAD public annotator'};
  (n<40?held:dev).push(row);n++;if(n===50)break;
 }
 if(n!==50)throw Error(`not enough distinct ${category} questions`);
}
mkdirSync(out);
const write=(name,data)=>writeFileSync(join(out,name),JSON.stringify(data,null,2)+'\n',{flag:'wx'});
write('public-heldout.json',held);write('public-development.json',dev);
write('public-sources.json',{seed,sources,filters:{max_question_words:18,max_nq_chars:140,max_context_words:55,nq_excluded_terms:stale.source},counts:{heldout:held.length,development:dev.length},changes:'Questions and SQuAD paragraphs copied verbatim. Added spoken context wrapper, judge criteria, category and slot; deterministic SHA-256 rank sampling. Held-out and development question/context pairs do not overlap.'});
console.log(`Selected ${held.length} held-out and ${dev.length} development requests; seed ${seed}.`);

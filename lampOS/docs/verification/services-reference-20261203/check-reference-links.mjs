import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
const root = process.cwd();
const {parseDocument} = await import(path.join(root,'.github/scripts/docs-links/check.mjs'));
let count = 0;
for (const name of ['README.md', 'services.md']) {
 const file = path.resolve('lampOS/dev/reference', name);
 for (const {url,line} of parseDocument(fs.readFileSync(file,'utf8')).links) {
  if (/^[a-z][a-z\d+.-]*:/i.test(url)) continue;
  const [relative,fragment] = url.split('#');
  const target = relative ? path.resolve(path.dirname(file), relative) : file;
  assert(fs.existsSync(target), `${name}:${line} missing ${url}`);
  if (fragment) assert(parseDocument(fs.readFileSync(target,'utf8')).anchors.has(fragment), `${name}:${line} missing anchor ${url}`);
  count++;
 }
}
console.log(`Reference README and services: ${count} local links and anchors checked`);

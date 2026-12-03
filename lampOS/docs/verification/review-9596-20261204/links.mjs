import fs from 'node:fs';
import path from 'node:path';
import {parseDocument} from '/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kit-services-reference/.github/scripts/docs-links/check.mjs';
const root = '/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/review-9596/lampOS/dev';
let checked = 0;
for (const name of ["AGENTS.md", "concepts.md", "examples/README.md", "showcase/clap-light/README.md", "showcase/focus-buddy/README.md", "showcase/hello-nod/README.md", "showcase/little-dance/README.md", "showcase/plan-evening/README.md", "showcase/see-you/README.md"]) {
  const file = path.join(root, name);
  for (const {url, line} of parseDocument(fs.readFileSync(file, 'utf8')).links) {
    if (/^[a-z][a-z\d+.-]*:/i.test(url)) continue;
    const [target, fragment] = url.split('#');
    const dest = target ? path.resolve(path.dirname(file), decodeURIComponent(target)) : file;
    if (!fs.existsSync(dest)) throw Error(`${name}:${line} missing ${url}`);
    if (fragment && !parseDocument(fs.readFileSync(dest, 'utf8')).anchors.has(decodeURIComponent(fragment))) throw Error(`${name}:${line} missing anchor ${url}`);
    checked++;
  }
}
console.log(`${checked} local links and anchors passed`);

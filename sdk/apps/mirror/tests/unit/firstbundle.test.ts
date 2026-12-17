import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import test from 'node:test';

// Every module main.ts reaches through static, value imports: what the first picture's bundle carries.
function reached(entry: string) {
  const seen = new Set<string>();
  const visit = (file: string) => {
    if (seen.has(file)) return;
    seen.add(file);
    const source = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '');
    for (const [, clause, spec] of source.matchAll(/^\s*(?:import|export)\s+([^'";]*?)\s*from\s*['"](\.[^'"]+)['"]/gm)) {
      if (/^type\b/.test(clause)) continue;
      // `import { type A, type B }` only names types, and is erased too.
      const names = clause.match(/\{([^}]*)\}/)?.[1];
      if (names !== undefined && !clause.replace(/\{[^}]*\}/, '').replace(/[\s,]/g, '')
        && names.split(',').map(name => name.trim()).filter(Boolean).every(name => name.startsWith('type '))) continue;
      const target = resolve(dirname(file), spec);
      const found = [target, `${target}.ts`].find(path => existsSync(path) && path.endsWith('.ts'));
      if (found) visit(found);
    }
    for (const [, spec] of source.matchAll(/^\s*import\s*['"](\.[^'"]+\.ts)['"]/gm)) visit(resolve(dirname(file), spec));
  };
  visit(entry);
  return seen;
}

test('the people load only after the first picture: main.ts reaches them only through import()', () => {
  const src = join(import.meta.dirname, '../../src');
  const first = reached(join(src, 'main.ts'));
  assert.ok(first.has(join(src, 'preview.ts')) && first.has(join(src, 'looks.ts')), 'the walk follows main.ts\'s imports');
  for (const lazy of ['person.ts', 'moves.ts', 'speech.ts', 'headcam.ts', 'stagepeople.ts'])
    assert.ok(!first.has(join(src, lazy)), `${lazy} must stay out of the first bundle`);
});

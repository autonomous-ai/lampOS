from pathlib import Path
import tempfile
from inventory import inventory
from check import validate
with tempfile.TemporaryDirectory() as d:
 p=Path(d)
 def read():
  r=inventory(p)
  r['instance']='a'*64
  validate(r)
  return r
 assert read()['counts']['cards']==0
 a=p/'private';a.mkdir()
 (a/'SKILL.md').write_text('---\nmade: here\n---\n')
 (a/'.package.json').write_text('{}')
 (a/'skill.toml').write_text('enabled=true\n[[do]]\ntask="private"\n')
 before=read()
 assert before['counts']['either']==1 and 'private' not in str(before)
 a.rename(p/'second')
 after=read()
 assert before['counts']==after['counts'] and before['keys']!=after['keys']
print('PASS empty, synthetic task, same-count ID change, no names')

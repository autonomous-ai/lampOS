from pathlib import Path
import os, re, subprocess, sys, urllib.request, selectors

root = Path('/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kit-agents-audit')
out = Path('/private/tmp/fourth-kit-recovery/agents-audit')
agent = (root / 'lampOS/dev/AGENTS.md').read_text()
blocks = re.findall(r'```python\n(.*?)```', agent, re.S)
(out / 'greet.py').write_text(blocks[0])
(out / 'test_agent_example.py').write_text(blocks[-1])
cli = (root / 'lampOS/dev/cli.md').read_text()
heartbeat = re.search(r'Save this as `heartbeat.py`:.*?```python\n(.*?)```', cli, re.S).group(1)
(out / 'heartbeat.py').write_text(heartbeat)
for name in ('AGENTS.md', 'concepts.md'):
    text = (root / 'lampOS/dev' / name).read_text()
    assert 'hello.py' not in text and '0.1.46' not in text
    for i, code in enumerate(re.findall(r'```sh\n(.*?)```', text, re.S)):
        subprocess.run(['/bin/sh', '-n'], input=code, text=True, check=True)
print('Shell syntax and stale filename/version checks passed', flush=True)
err = (out / 'sim-stderr.txt').open('w')
sim = subprocess.Popen([sys.executable, '-m', 'lamp', 'sim'], stdout=subprocess.PIPE, stderr=err, text=True)
try:
    ready = selectors.DefaultSelector()
    ready.register(sim.stdout, selectors.EVENT_READ)
    assert ready.select(10), 'sim did not announce its address'
    first = sim.stdout.readline().strip()
    ready.close()
    assert first.startswith('export LAMP='), first
    at = first.split('=', 1)[1]
    env = {**os.environ, 'LAMP': at}
    def run(*args):
        result = subprocess.run([sys.executable, *args], cwd=out, env=env, text=True, capture_output=True, timeout=25)
        print('$ python', ' '.join(args), '\n' + result.stdout + result.stderr, flush=True)
        assert result.returncode == 0, result.returncode
        return result.stdout
    run('-m', 'lamp', 'doctor')
    run('greet.py')
    run('-m', 'lamp', 'deploy', 'heartbeat.py')
    run('-m', 'lamp', 'apps')
    logs = run('-m', 'lamp', 'logs', 'heartbeat')
    assert 'Heartbeat' in logs
    page = run('-m', 'lamp', 'mirror', '--no-open').strip()
    with urllib.request.urlopen(page, timeout=5) as response:
        assert b'<html' in response.read()
    with urllib.request.urlopen(page + 'lamp.glb', timeout=5) as response:
        assert response.read(4) == b'glTF'
    print('Mirror page and 3D model served from released wheel', flush=True)
    run('-m', 'lamp', 'stop', 'heartbeat')
    run('-m', 'lamp', 'rm', 'heartbeat')
finally:
    sim.terminate()
    print('Owned sim exit:', sim.wait(10), flush=True)
    err.close()

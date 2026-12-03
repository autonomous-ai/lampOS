"""Host-only checks for the row recorder; simulated speech is not a lamp row."""
import contextlib
import io
import threading
import time
from lamp.testing import FakeBridge, FakeAgent
from row_probe import probe

for mode, speech, expected in [('silent',False,0), ('say',True,0),
                               ('silent',True,2), ('say',False,2)]:
    bridge = FakeBridge(fast=True)
    bridge.add_topic('voice/said','json',kind='event')
    marker = 'amber lantern' if mode == 'silent' else 'teal lantern'
    slow = FakeAgent(bridge, answer=f'The {marker} is ready.', fast=True)
    def start(request):
        if request['task'] == '':
            raise RuntimeError('task must be nonblank text of at most 3000 UTF-8 bytes')
        answer = slow._start(request)
        if speech:
            def speak():
                time.sleep(.05)
                bridge.emit('voice/said', {'text':f'The {marker} is ready.', 'finished':True, 'request':1})
            threading.Thread(target=speak,daemon=True).start()
        return answer
    bridge.add_service('think/slow',start)
    try:
        out=io.StringIO()
        with contextlib.redirect_stdout(out):
            result=probe(f'127.0.0.1:{bridge.port}',mode,observe=.25)
        assert result==expected, out.getvalue()
        real=[req for service,req in bridge.calls if service=='think/slow' and req['task']]
        assert len(real)==1, real
        assert (real[0].get('say') is True) == (mode=='say'), real
        if mode=='silent': assert 'say' not in real[0]
        assert 'physical_row": "NOT ASSESSED"' in out.getvalue()
        print(f'{mode} simulated_speech={speech}: expected exit {expected}, got {result}')
    finally:
        bridge.close()

bridge=FakeBridge(fast=True)
bridge.add_topic('voice/said','json',kind='event')
def old(request):
    raise RuntimeError('expected {task: string}')
bridge.add_service('think/slow',old)
try:
    with contextlib.redirect_stdout(io.StringIO()):
        try: probe(f'127.0.0.1:{bridge.port}','silent',observe=.1)
        except RuntimeError as error: assert 'Wrong bridge' in str(error)
        else: raise AssertionError('old bridge accepted')
    assert len(bridge.calls)==1 and bridge.calls[0][1]['task']==''
    print('old bridge: refused before a real task')
finally:
    bridge.close()

bridge=FakeBridge(fast=True)
bridge.add_topic('voice/said','json',kind='event')
slow=FakeAgent(bridge,answer='The amber lantern is ready.',fast=True)
def disconnecting(request):
    if request['task']=='':
        raise RuntimeError('task must be nonblank text of at most 3000 UTF-8 bytes')
    reply=slow._start(request)
    threading.Timer(.05,bridge.close).start()
    return reply
bridge.add_service('think/slow',disconnecting)
try:
    with contextlib.redirect_stdout(io.StringIO()):
        try: probe(f'127.0.0.1:{bridge.port}','silent',observe=.25)
        except RuntimeError as error: assert 'Disconnected' in str(error), str(error)
        else: raise AssertionError('disconnect passed as silence')
    print('disconnect: not accepted as silence')
finally:
    bridge.close()

bridge=FakeBridge(fast=True)
try:
    with contextlib.redirect_stdout(io.StringIO()):
        try: probe(f'127.0.0.1:{bridge.port}','silent',observe=.1)
        except Exception as error:
            from lamp import UnknownTopic
            assert isinstance(error,UnknownTopic), repr(error)
        else: raise AssertionError('missing voice topic passed')
    assert not bridge.calls
    print('missing voice/said: refused before a task')
finally:
    bridge.close()

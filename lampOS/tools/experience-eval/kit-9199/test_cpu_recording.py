from contextlib import ExitStack
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import cpu_metrics
import run as runner
from test_cpu_metrics import probe


class CpuRecordingTests(unittest.TestCase):
    def test_two_probes_bracket_playback_and_are_saved_before_reporting(self):
        order=[]
        snapshots=[probe(),probe(uptime=200,user=130,idle=170)]
        def capture(ssh):
            order.append('probe');return snapshots.pop(0)
        def play(*args):order.append('play');return {}
        with tempfile.TemporaryDirectory() as directory,ExitStack() as stack:
            stack.enter_context(patch.object(runner,'HERE',directory))
            stack.enter_context(patch.object(runner,'lines',[]))
            stack.enter_context(patch.object(runner,'RECORDER',None))
            stack.enter_context(patch.object(runner,'DECODER',None))
            stack.enter_context(patch.object(runner.sys,'argv',['run.py','--scenes','A','--no-day-zone','--measure-cpu']))
            stack.enter_context(patch.object(runner.subprocess,'run',side_effect=AssertionError('unmocked I/O')))
            stack.enter_context(patch.object(runner,'lamp',side_effect=['17097','0']))
            stack.enter_context(patch.object(runner,'lamp_script',return_value='ok'))
            stack.enter_context(patch.object(runner,'clock_offset',return_value=.4))
            stack.enter_context(patch.object(runner.threading,'Thread'))
            stack.enter_context(patch.object(runner.time,'sleep'))
            stack.enter_context(patch.object(runner.time,'monotonic',side_effect=[10,110]))
            stack.enter_context(patch.object(runner,'say',return_value=(100,101)))
            stack.enter_context(patch.object(runner,'wait_for',return_value=(0,(102,'lamp-voice','count-only'))))
            stack.enter_context(patch.object(runner,'play',side_effect=play))
            stack.enter_context(patch.object(cpu_metrics,'capture',side_effect=capture))
            stack.enter_context(patch('builtins.print'))
            self.assertEqual(runner.main(),0)
            files=[p for p in (Path(directory)/'results').glob('*.json') if not p.name.endswith('.plays.json')]
            result=json.loads(files[0].read_text())
        self.assertEqual(order,['probe','play','probe'])
        self.assertEqual(result['lamp_cpu']['mean_busy_pct'],30)
        self.assertEqual(result['lamp_cpu']['phase_duration_s'],100)
        self.assertEqual(result['measurement']['duration_s'],100)


if __name__=='__main__':unittest.main()

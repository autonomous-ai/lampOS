import subprocess
import unittest
from unittest.mock import patch

import cpu_metrics as cpu

BOOT = '12345678-1234-1234-1234-123456789abc'


def raw(uptime=100, user=100, idle=100):
    return f'{BOOT}\n{uptime}.00 1.00\ncpu  {user} 0 0 {idle} 0 0 0 0 99 99\ncpu0 1 0 0 1\ncpu1 1 0 0 1\nintr 1\n'


def probe(**kw):
    return {**cpu.parse(raw(**kw)), 'status': 'ok', 'probe_s': .2}


class CpuTests(unittest.TestCase):
    def test_whole_machine_percent_excludes_guest_double_count(self):
        result=cpu.interval(probe(),probe(uptime=200,user=130,idle=170),100)
        self.assertEqual(result['mean_busy_pct'],30)
        self.assertEqual(result['cores'],2)
        self.assertEqual(result['n_intervals'],1)

    def test_restart_or_topology_change_is_unknown(self):
        for change in ({'boot':'other'},{'cores':['cpu0']}):
            after={**probe(uptime=200,user=130,idle=170),**change}
            self.assertEqual(cpu.interval(probe(),after,100)['status'],'unknown')

    def test_bad_counters_missing_probes_and_wrong_phase_are_unknown(self):
        for before,after,duration in [(None,None,100),
                (probe(),probe(uptime=200,user=90,idle=170),100),
                (probe(),probe(uptime=200,user=130,idle=170),50),
                (probe(),probe(),0)]:
            self.assertEqual(cpu.interval(before,after,duration)['status'],'unknown')

    def test_probe_failures_do_not_retain_raw_diagnostics(self):
        with patch.object(cpu.subprocess,'run',side_effect=subprocess.TimeoutExpired('sensitive',8)):
            self.assertEqual(cpu.capture(['fake']),{'status':'unknown','reason':'cpu_probe_failed'})

    def test_probe_command_is_read_only_and_bounded(self):
        with patch.object(cpu.subprocess,'run',return_value=subprocess.CompletedProcess([],0,raw(),'')) as run:
            self.assertEqual(cpu.capture(['fake'])['status'],'ok')
        self.assertEqual(run.call_args.kwargs['timeout'],8)
        self.assertIn('/proc/stat',run.call_args.args[0][-1])

    def test_invalid_parse(self):
        for value in ('',raw().replace(BOOT,'secret'),raw().replace('100.00','nan'),
                      raw().replace('cpu  100','cpu  -1'),raw().replace('cpu1','cpu0')):
            with self.assertRaises((ValueError,IndexError)):cpu.parse(value)


if __name__=='__main__':unittest.main()

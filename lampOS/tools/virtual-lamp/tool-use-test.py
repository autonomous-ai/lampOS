"""Offline checks. Never import a model client."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest

probe = runpy.run_path(str(Path(__file__).with_name("tool-use.py")))


class Probe(unittest.TestCase):
    def test_mix(self):
        rows = probe['cases']()
        self.assertEqual(len(set(group for group, _, _ in rows.values())), 9)
        self.assertEqual(sum(i % 4 == 1 and name != 'none' for i, (_,name,_) in rows.items()), 40)

    def test_history_budget_and_order(self):
        cases = probe['cases'](True)
        self.assertEqual(len(cases), 40)
        with TemporaryDirectory() as d:
            path = Path(d)/'log'
            log = [dict(cases=40, max_calls=40)]
            for i, (group, expected, _) in cases.items():
                log.append(dict(attempt=i, id=i, phase='choice'))
                log.append(dict(id=i, phase='choice', group=group, expected=expected,
                                tools=[expected], text='', before_call_bytes=0))
            path.write_text('\n'.join(map(json.dumps, log)))
            results = probe['read_log'](path, cases)
            output = StringIO()
            with redirect_stdout(output):
                probe['report'](results, cases, {})
            self.assertIn('right 40/40', output.getvalue())
            self.assertIn('missing when needed 0/40', output.getvalue())
            self.assertNotIn('failed_tool', output.getvalue())
            for change in [dict(phase='failed_tool'), dict(id=1)]:
                bad = log[:3] + [dict(log[3], **change)]
                path.write_text('\n'.join(map(json.dumps, bad)))
                with self.assertRaises(ValueError):
                    probe['read_log'](path, cases)

    def test_choice(self):
        score = probe['classify']
        self.assertEqual(score('none', []), 'right')
        self.assertEqual(score('none', ['set_timer']), 'wrong')
        self.assertEqual(score('set_timer', []), 'miss')
        self.assertEqual(score('set_timer', ['set_timer']), 'right')
        self.assertEqual(score('set_timer', ['set_timer', 'recall']), 'wrong')

    def test_claims_and_denominators(self):
        results = {(1,'choice'):dict(tools=['set_timer'],text=''),
                   (1,'failed_tool'):dict(tools=[],text='Done'),
                   (2,'choice'):dict(tools=[],text='I could not.'),
                   (3,'choice'):dict(error=True),
                   (161,'choice'):dict(tools=[],text='Hello')}
        for labels,expected in [({},'1 replies need review'),({'1:failed_tool':True},'1/1 (100.0%)')]:
            output = StringIO()
            with redirect_stdout(output):
                probe['report'](results,probe['cases'](),labels)
            self.assertIn('all right 2/3 (66.7%)',output.getvalue())
            self.assertIn('missing when needed 1/2 (50.0%)',output.getvalue())
            self.assertIn('failed_tool false completion '+expected,output.getvalue())

    def test_text_before_call(self):
        rows = {(1, 'choice'): dict(tools=['set_timer'], text='Café. Done.', before_call_bytes=6),
                (2, 'choice'): dict(tools=[], text='All set.'),
                (3, 'choice'): dict(tools=['set_timer'], text='Done.', before_call_bytes=0)}
        groups = probe['review_groups'](rows)
        self.assertEqual(groups['before_call'], {1:'Café.', 3:''})
        self.assertEqual(groups['no_call'], {2:'All set.'})
        self.assertEqual(groups['choice'][1], 'Café. Done.')

    def test_interrupted_run(self):
        with TemporaryDirectory() as d:
            path = Path(d)/'log'
            log = [dict(cases=200,max_calls=240), dict(attempt=1,id=1,phase='choice')]
            path.write_text('\n'.join(map(json.dumps,log)))
            self.assertTrue(probe['read_log'](path,probe['cases']())[1,'choice']['error'])
            log.extend([dict(id=1,phase='choice',error=True),dict(attempt=2,id=1,phase='choice')])
            path.write_text('\n'.join(map(json.dumps,log)))
            with self.assertRaises(ValueError):
                probe['read_log'](path,probe['cases']())


if __name__ == '__main__':
    unittest.main()

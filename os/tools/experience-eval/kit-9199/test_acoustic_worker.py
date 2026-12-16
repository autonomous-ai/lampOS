"""RAM protocol exercise: synthetic numeric signal, no say/mic/device calls."""
import contextlib
import io
import unittest
from unittest.mock import patch

import acoustic_capture
import acoustic_host as ah
import acoustic_report
from test_acoustic import fixture


class WorkerTests(unittest.TestCase):
    def test_real_detector_through_binary_worker_protocol(self):
        buffer, ask = fixture()
        play={'t0':1000.85,'t1':1002.15,'utterance_id':'u0','scored':True}
        line={'utterance_id':'u0','expect':'answer','outcome':'answered','direct':True,
              'request_count':1,'request_id':2,'scene':'A','i':0,'role':'line'}
        window=acoustic_capture.search_window(1001.89,.02)
        wire=ah.payload(buffer,play,line,('synthetic','voice'),window)
        with patch.object(ah.sys,'stdin',type('Input',(),{'buffer':io.BytesIO(wire)})()), \
             patch.object(acoustic_capture,'render_ask',return_value=ask), \
             contextlib.redirect_stdout(io.StringIO()) as out:
            ah.worker()
        import json
        record=json.loads(out.getvalue())
        seconds,reason=acoustic_report.latency(record)
        self.assertEqual(reason,'measured')
        self.assertAlmostEqual(seconds,-.1,delta=.025)
        self.assertNotIn('synthetic',out.getvalue())
        self.assertTrue(any(buffer.chunks[33][2]))


if __name__=='__main__':unittest.main()

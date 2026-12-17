"""Exercise the handover without a robot or access to the real daemon."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import threading
import unittest
from unittest.mock import patch

import media


@patch.object(media.time, "sleep")
@patch.object(media, "request")
class Handover(unittest.TestCase):
    ready = {"available": True, "released": False, "no_media": False}

    def test_existing_borrower_or_unknown_state_never_posts(self, request, sleep):
        for state in ({"released": True}, {}, None, [], {"released": 0},
                      dict(self.ready, available=False), dict(self.ready, no_media=True)):
            with self.subTest(state=state):
                request.reset_mock()
                request.return_value = state
                with self.assertRaises(RuntimeError):
                    media.main(["release"])
                self.assertEqual({c.args[0] for c in request.call_args_list}, {"status"})

    def test_daemon_offline_never_acquires(self, request, sleep):
        request.side_effect = TimeoutError()
        with self.assertRaises(TimeoutError):
            media.main(["release"])
        self.assertEqual([c.args[0] for c in request.call_args_list], ["status"] * 5)

    def test_starting_daemon(self, request, sleep):
        request.side_effect = [ConnectionRefusedError(), dict(self.ready, available=False),
                               self.ready, {}, {"released": True}]
        media.main(["release"])
        self.assertEqual([c.args[0] for c in request.call_args_list],
                         ["status", "status", "status", "release", "status"])

    def test_cold_boot_and_return(self, request, sleep):
        request.side_effect = [
            ConnectionRefusedError(), {}, {"released": True}, {}, {"released": False}
        ]
        media.handover("release")
        media.handover("acquire")
        self.assertEqual([c.args[0] for c in request.call_args_list],
                         ["release", "release", "status", "acquire", "status"])
        sleep.assert_called_once_with(2)

    def test_failed_confirmation(self, request, sleep):
        request.return_value = self.ready
        with self.assertRaises(RuntimeError):
            media.main(["release"])
        self.assertEqual(sleep.call_count, 4)
        self.assertEqual([c.args[0] for c in request.call_args_list[-2:]],
                         ["acquire", "status"])

    def test_failed_return(self, request, sleep):
        request.return_value = {"released": True}
        with self.assertRaises(RuntimeError):
            media.main(["acquire"])
        self.assertEqual(sleep.call_count, 4)


class Daemon(unittest.TestCase):
    def test_loopback_protocol(self):
        calls = []

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_POST(self):
                calls.append(self.path)
                self.send_response(200)
                self.end_headers()
                self.wfile.write(b'{"status":"ok"}')

            def do_GET(self):
                self.assert_status()
                self.send_response(200)
                self.end_headers()
                self.wfile.write(b'{"released":true}' if calls and calls[-1].endswith("release")
                                 else b'{"available":true,"released":false,"no_media":false}')

            def assert_status(self):
                if self.path != "/api/media/status":
                    raise AssertionError(self.path)

        with HTTPServer(("127.0.0.1", 0), Handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            connect = media.http.client.HTTPConnection
            try:
                with patch.object(media.http.client, "HTTPConnection",
                                  side_effect=lambda host, port, timeout:
                                  connect(host, server.server_port, timeout=timeout)):
                    media.main(["release"])
                    media.main(["acquire"])
            finally:
                server.shutdown()
                thread.join()
        self.assertEqual(calls, ["/api/media/release", "/api/media/acquire"])


if __name__ == "__main__":
    unittest.main()

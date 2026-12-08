import unittest
from output_phrase import extract


def row(**changes):
    return dict({"session": "0123456789abcdef", "boot": "b", "request": 2, "play": 1,
                 "verdict_seq": 1, "warnings": [], "marks_us": {"endpoint": 100, "answer_packet": 200}},
                **changes)


def event(at="150", fields="turn=2 finished=false", session="01234567"):
    return dict(kind="transcript", row="K", at_us=at, fields=fields, session=session)


def outcomes(events, *rows):
    report = {"segment": "s0", "room_export_present": True, "replies": rows}
    return extract(events, report)["rows"]


class OutputPhraseTests(unittest.TestCase):
    def test_first_keyed_unfinished_output(self):
        result, = outcomes([event("175"), event(), event("105","finished=false"),
                            event("110","turn=2 finished=true")], row())
        self.assertEqual((result["decision_to_phrase_us"], result["phrase_to_packet_us"]), (50, 50))

    def test_incompatible_rows(self):
        for fields in ("finished=false", "turn=2 finished=true", "turn=2 owner.turn=3 finished=false"):
            result, = outcomes([event(fields=fields)], row())
            self.assertEqual(result["reason"], "missing_keyed_output_phrase")
        for t in ("75", "205"):
            result, = outcomes([event(t)], row())
            self.assertEqual(result["reason"], "phrase_outside_interval")

    def test_reused_ownership(self):
        for extra in (row(play=2), row(boot="c"), row(session="01234567abcd0000", request=3)):
            result, _ = outcomes([event()], row(), extra)
            self.assertEqual(result["reason"], "ambiguous_identity")
        for extra in (row(session=None), row(warnings=["ambiguous_identity"])):
            result, = outcomes([event()], extra)
            self.assertNotEqual(result["reason"], "observed")


if __name__ == "__main__":
    unittest.main()

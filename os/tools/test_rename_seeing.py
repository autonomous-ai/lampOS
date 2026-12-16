"""Checks for the runtime identities coupled to seeing and motion."""
import json
from pathlib import Path
import runpy
import unittest

tool = runpy.run_path(str(Path(__file__).with_name("rename-installed.py")))
replay = tool["Replay"](json.loads(tool["MAP"].read_text()))


class SeeingAndMotion(unittest.TestCase):
    def renamed(self, path, text, expected):
        path = "os/crates/" + path
        result = replay.rewrite(path, text)
        self.assertEqual(result, expected)
        self.assertEqual(replay.rewrite(replay.destination(path), result), result)

    def test_synopsis_and_state_directory(self):
        self.renamed("body/src/bin/lamp-body.rs",
                     r"usage:\n\nlamp-body --device\nlamp-eyes.service nonlamp-body",
                     r"usage:\n\npai-body --device\npai-eyes.service nonlamp-body")
        self.renamed("body/src/bin/lamp-body-measure.rs",
                     '"lampos-body" "/var/lib/lampos-body/measured.env"',
                     '"pai-body" "/var/lib/pai-body/measured.env"')

    def test_caller_and_uid_change_together(self):
        for path, unit in [("body/src/targets.rs", "skills"),
                           ("body/src/targets.rs", "bridge"),
                           ("body/src/targets.rs", "eyes"),
                           ("npu/src/services.rs", "control")]:
            self.renamed(path, f'Writer::new("lamp-{unit}.service", "lampos")',
                         f'Writer::new("pai-{unit}.service", "pai")')
        self.renamed("body/src/bin/lamp-body.rs", 'uid_named("lampos")', 'uid_named("pai")')
        self.renamed("body/src/targets.rs", 'Writer::new("lamp-voice.service", "root")',
                     'Writer::new("pai-voice.service", "root")')

    def test_labels_and_claim_name_are_stable_after_replay(self):
        self.renamed("controls/src/strip_worker.rs",
                     "/run/lampos-controls/lamp-controls-mpr121-{}-{:02x}.lock",
                     "/run/pai-controls/pai-controls-mpr121-{}-{:02x}.lock")
        self.renamed("controls/src/pins.rs",
                     "lampOS-controls lampOS-controls-probe lampOS-controls-privacy",
                     "pai-controls pai-controls-probe pai-controls-privacy")
        self.renamed("body/src/first_stand.rs", "lamp-first-stand: {}", "pai-first-stand: {}")
        self.renamed("seen/src/lib.rs", '"lamp_seen" "seen"', '"pai_seen" "seen"')
        self.renamed("eyes/src/full_look.rs", "lamp_seen.7.1", "pai_seen.7.1")

    def test_visits_and_camera_paths_agree(self):
        self.renamed("seen/src/visits.rs", "LAMP_EYES_VISITS=--visits on",
                     "PAI_EYES_VISITS=--visits on")
        for path in ("eyes/src/camera_image.rs", "seen/src/image_topic.rs"):
            self.renamed(path, "/run/lampos-eyes-image/camera.jpg",
                         "/run/pai-eyes-image/camera.jpg")

    def test_preserve_face_domains_store_and_product_names(self):
        protected = ("lamp-required-face-anchors-v1 lamp-required-face-new-person-v1 "
                     "lamp-required-face-verification-bank-v1 lamp-model.json lamp-model.sig "
                     "lamp-skill.json lamp-skill.sig lamp-4ace lamp.health lamp-v2")
        for path in ("eyes/src/required_face.rs", "npu/src/model.rs", "body/src/poses.rs"):
            self.renamed(path, protected, protected)

"""Use an unconstrained recognizer and independent phonetic alignment on microphone PCM."""

from importlib.metadata import version
import hashlib
import json
from pathlib import Path
import re
from statistics import median
import tempfile
import vosk
from pocketsphinx import Decoder, get_model_path

RATE = 16_000
# Kaldi's default dither (1.0) adds pseudo-random noise to every frame, so the
# same samples could decode to marks one 30 ms frame apart (Reviewer 1's HOLD on
# #9658, 9 Dec). The pinned mfcc.conf is loaded with one line added,
# --dither=0, and the result is pinned too.
DITHER0_MFCC_SHA = "0fae68884a6bd62a86d0be65a7fd6e266de9262ea2ffb395e8a4561d8bf33ec0"
VOSK_ENTRIES = ("am", "graph", "ivector")


def words(text):
    tokens = text.casefold().replace("’", "'").split()[:2]
    prefix = [token.strip('.,!?:;"“”()') for token in tokens]
    return (
        prefix
        if all(re.fullmatch(r"[a-z]+(?:'[a-z]+)?", token) for token in prefix)
        else []
    )


class Reader:
    def __init__(self, model):
        if version("vosk") != "0.3.44" or version("pocketsphinx") != "5.0.4":
            raise ValueError("unexpected recognizer version")
        roots = {"vosk": Path(model), "sphinx": Path(get_model_path()) / "en-us"}
        pins = json.loads(
            Path(__file__).with_name("independent-word-models.json").read_text()
        )
        for name, files in pins.items():
            for relative, expected in files.items():
                with (roots[name] / relative).open("rb") as stream:
                    if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                        raise ValueError("unexpected acoustic model")
        vosk.SetLogLevel(-1)
        self.model = vosk.Model(str(self._without_dither(Path(model))))
        self.phone_dir = Path(get_model_path()) / "en-us"

    def _without_dither(self, model):
        """A private view of the verified model whose mfcc.conf turns dither off."""
        self._private = tempfile.TemporaryDirectory(prefix="vosk-dither0-")
        private = Path(self._private.name)
        for name in VOSK_ENTRIES:
            (private / name).symlink_to((model / name).resolve(), target_is_directory=True)
        (private / "conf").mkdir()
        (private / "conf/model.conf").symlink_to((model / "conf/model.conf").resolve())
        mfcc = (model / "conf/mfcc.conf").read_bytes().rstrip(b"\n") + b"\n--dither=0\n"
        if hashlib.sha256(mfcc).hexdigest() != DITHER0_MFCC_SHA:
            raise ValueError("unexpected acoustic model")
        (private / "conf/mfcc.conf").write_bytes(mfcc)
        return private

    def observations(self, pcm, expected):
        decoder = vosk.KaldiRecognizer(self.model, RATE)
        decoder.SetWords(True)
        data = pcm.astype("<i2", copy=False).tobytes()
        tokens = []
        if decoder.AcceptWaveform(data):
            tokens.extend(json.loads(decoder.Result()).get("result", []))
        tokens.extend(json.loads(decoder.FinalResult()).get("result", []))
        if not expected or not tokens:
            return None
        n = min(2, len(expected))
        if [x["word"] for x in tokens[:n]] != expected[:n] or min(
            x["conf"] for x in tokens[:n]
        ) < 0.85:
            return None
        if any(
            [x["word"] for x in tokens[i : i + n]] == expected[:n]
            for i in range(1, len(tokens) - n + 1)
        ):
            return None
        try:
            phone = Decoder(
                lm=None,
                loglevel="FATAL",
                samprate=RATE,
                hmm=str(self.phone_dir / "en-us"),
                dict=str(self.phone_dir / "cmudict-en-us.dict"),
            )
            phone.set_align_text(" ".join(w["word"] for w in tokens))
            phone.start_utt()
            phone.process_raw(data, False, True)
            phone.end_utt()
            first = next(
                (s for s in phone.seg() if not s.word.startswith(("<", "["))), None
            )
        except (TypeError, RuntimeError, ValueError):
            return None
        if first is None or first.word.split("(")[0] != expected[0]:
            return None
        return (round(tokens[0]["start"] * RATE), first.start_frame * 160)

    def locate(self, pcm, packet, expected):
        marks = []
        for lead in (250, 400):
            start = packet - 16 * lead
            end = packet + 24000
            if start < 0 or end > len(pcm):
                return "short_window", None
            pair = self.observations(pcm[start:end], expected)
            if pair is None:
                return "unconfirmed_words", None
            marks.extend(start + i for i in pair)
        if max(marks) - min(marks) > 480:
            return "phonetic_disagreement", None
        mark = round(median(marks))
        if not packet - 160 <= mark <= packet + 16000:
            return "outside_anchor", None
        return "aligned", mark

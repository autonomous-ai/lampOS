"""Optional empty-room capture: bounded RAM, offline decoding, fixed verdicts only."""
import argparse
import datetime
import json
import math
import os
from pathlib import Path
import select
import statistics
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))

RATE = 16000
CAPTURE_BLOCK_FRAMES = 320
CAPTURE_CLOCK_BUDGET_S = .02
MAX_CLIP_SECONDS = 60
GUARD_SECONDS = .25
MODEL = Path(__file__).resolve().parent / 'models/faster-whisper-base.en'


class CaptureError(RuntimeError):
    pass


class CaptureClock:
    """Bridge ADC -> monotonic -> wall time without timing callback delivery."""
    def __init__(self):
        self.anchor = None
        self.anchor_error = 0.0
        self.stream_error = 0.0
        self.last_wall = None
        self.first_wall = None
        self.last_wall_error = 0.0
        self.checks = self.callbacks = 0
        self.max_pair_error = self.max_wall_step = self.max_wall_drift = 0.0
        self.max_callback_delay = 0.0

    def verify(self, stream):
        # Pa_GetStreamTime is forbidden in the audio callback. This runs in
        # start(), check() after each utterance, and stop() before scoring.
        samples = []
        for _ in range(5):
            before = time.monotonic()
            try:
                current = stream.time
            except Exception:
                raise CaptureError('capture_clock_unverified') from None
            after = time.monotonic()
            if (all(math.isfinite(v) for v in (before, current, after)) and
                    0 <= after - before <= .01):
                samples.append(((before + after) / 2 - current, (after - before) / 2))
        if len(samples) < 3:
            raise CaptureError('capture_clock_unverified')
        center = statistics.median(offset for offset, _ in samples)
        error = max(abs(offset - center) + half_span for offset, half_span in samples)
        if error > .005:
            raise CaptureError('capture_clock_unverified')
        if self.anchor is None:
            self.anchor, self.anchor_error = center, error
            self.stream_error = error
        else:
            bound = abs(center - self.anchor) + self.anchor_error + error
            self.stream_error = max(self.stream_error, bound)
            if bound + self.max_pair_error > CAPTURE_CLOCK_BUDGET_S:
                raise CaptureError('capture_clock_changed')
        self.checks += 1

    def stamp(self, adc, current, wall, before, after):
        if (self.anchor is None or not all(math.isfinite(v) for v in (adc, current, wall, before, after))
                or after < before):
            raise CaptureError('capture_clock_unverified')
        middle = (before + after) / 2
        error = (after - before) / 2
        self.max_pair_error = max(self.max_pair_error, error)
        if error + self.stream_error > CAPTURE_CLOCK_BUDGET_S:
            raise CaptureError('capture_clock_unverified')
        offset = wall - middle
        if self.last_wall is not None:
            step = abs(offset - self.last_wall)
            self.max_wall_step = max(self.max_wall_step, step)
            if step + error + self.last_wall_error + self.stream_error > CAPTURE_CLOCK_BUDGET_S:
                raise CaptureError('capture_clock_changed')
        else:
            self.first_wall = offset
        # Slow wall-clock slewing is tracked by a fresh paired wall/monotonic
        # read, while the stream-to-monotonic anchor remains fixed and checked.
        self.last_wall, self.last_wall_error = offset, error
        self.max_wall_drift = max(self.max_wall_drift, abs(offset - self.first_wall))
        self.max_callback_delay = max(self.max_callback_delay, middle - (current + self.anchor))
        self.callbacks += 1
        return adc + self.anchor + offset

    def evidence(self, valid):
        return {'method': 'adc_monotonic_paired_wall', 'valid': valid,
                'budget_s': CAPTURE_CLOCK_BUDGET_S, 'block_frames': CAPTURE_BLOCK_FRAMES,
                'stream_checks': self.checks, 'callbacks': self.callbacks,
                'max_stream_mapping_error_s': self.stream_error,
                'max_wall_pair_error_s': self.max_pair_error,
                'max_wall_step_s': self.max_wall_step, 'max_wall_slew_s': self.max_wall_drift,
                'max_callback_delivery_delay_s': self.max_callback_delay}


class PCMBuffer:
    def __init__(self, seconds=5400):
        if not 1 <= seconds <= 7200:
            raise ValueError('capture duration outside bound')
        self.limit = int(seconds * RATE * 2)
        self.chunks, self.size, self.error = [], 0, None
        self.clock_evidence = None

    def append(self, pcm, start, status=False):
        if self.error:
            return
        if status or not math.isfinite(start) or len(pcm) % 2:
            self.error = 'capture_discontinuity'
            return
        if self.size + len(pcm) > self.limit:
            self.error = 'capture_limit'
            return
        end = start + len(pcm) / (RATE * 2)
        if self.chunks and abs(start - self.chunks[-1][1]) > .02:
            self.error = 'capture_discontinuity'
            return
        self.chunks.append((start, end, bytearray(pcm)))
        self.size += len(pcm)

    def extract(self, start, end):
        if self.error or not 0 < end - start <= MAX_CLIP_SECONDS:
            raise CaptureError(self.error or 'clip_duration')
        if not self.chunks or start < self.chunks[0][0] or end > self.chunks[-1][1]:
            raise CaptureError('capture_coverage')
        pieces = []
        for a, b, data in self.chunks:
            if a >= end:
                break
            if b <= start:
                continue
            lo = max(0, math.ceil((start - a) * RATE)) * 2
            hi = min(len(data), math.floor((end - a) * RATE) * 2)
            pieces.append(data[lo:hi])
        return b''.join(pieces)

    def clear(self):
        for _, _, pcm in self.chunks:
            pcm[:] = b'\0' * len(pcm)
        self.chunks.clear()
        self.size = 0


class Recorder:
    def __init__(self, device, seconds=5400):
        self.device, self.buffer = device, PCMBuffer(seconds)
        self.stream = None
        self.ready = threading.Event()
        self.clock = CaptureClock()

    def start(self):
        import sounddevice as sd
        def receive(data, frames, timing, status):
            before = time.monotonic()
            wall = time.time()
            after = time.monotonic()
            try:
                if 7 <= datetime.datetime.fromtimestamp(wall).hour < 22:
                    raise CaptureError('capture_night_ended')
                start = self.clock.stamp(timing.inputBufferAdcTime, timing.currentTime, wall, before, after)
                self.buffer.append(data, start, bool(status))
            except CaptureError as error:
                self.buffer.error = self.buffer.error or str(error)
            self.ready.set()
            if self.buffer.error:
                raise sd.CallbackAbort
        try:
            self.stream = sd.RawInputStream(samplerate=RATE, channels=1, dtype='int16',
                                           device=self.device, blocksize=CAPTURE_BLOCK_FRAMES, callback=receive)
            self.clock.verify(self.stream)
            self.stream.start()
            if not self.ready.wait(5) or self.buffer.error:
                raise CaptureError('capture_not_ready')
        except BaseException:
            self.stop()
            self.buffer.clear()
            raise CaptureError('capture_not_ready') from None

    def check(self):
        if not self.buffer.error and self.stream is not None:
            try:
                self.clock.verify(self.stream)
            except (CaptureError, OSError, RuntimeError):
                self.buffer.error = 'capture_clock_changed'
        if self.buffer.error:
            raise CaptureError(self.buffer.error)

    def stop(self):
        if self.stream is not None:
            try:
                # A final independent check invalidates the whole recording if
                # stream/monotonic mapping moved while callbacks were arriving.
                try:
                    if not self.buffer.error and self.clock.anchor is not None:
                        self.clock.verify(self.stream)
                except (CaptureError, OSError, RuntimeError):
                    self.buffer.error = 'capture_clock_changed'
                finally:
                    self.stream.abort()
            finally:
                try:
                    self.stream.close()
                finally:
                    self.stream = None
                    self.buffer.clock_evidence = self.clock.evidence(not self.buffer.error)


class Decoder:
    """One local CPU worker; audio enters stdin, only closed numeric results return."""
    def __init__(self, model=MODEL):
        model = Path(model).resolve()
        if not model.is_dir() or not (model / 'model.bin').is_file():
            raise CaptureError('local_model_missing')
        env = dict(os.environ, HF_HUB_OFFLINE='1', TRANSFORMERS_OFFLINE='1',
                   HF_HUB_DISABLE_TELEMETRY='1', OMP_NUM_THREADS='2')
        self.process = subprocess.Popen([sys.executable, '-I', str(Path(__file__).resolve()),
                                         '--worker', '--model', str(model)], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env)
        os.set_blocking(self.process.stdin.fileno(), False)
        os.set_blocking(self.process.stdout.fileno(), False)
        try:
            if self._read(120) != {'ready': True}:
                raise CaptureError('decoder_not_ready')
        except BaseException:
            self.close()
            raise

    def _read(self, timeout):
        deadline, raw = time.monotonic() + timeout, bytearray()
        while not raw.endswith(b'\n'):
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([self.process.stdout], [], [], remaining)[0]:
                raise CaptureError('decoder_timeout')
            chunk = os.read(self.process.stdout.fileno(), 4096 - len(raw))
            if not chunk or len(raw) + len(chunk) >= 4096:
                raise CaptureError('decoder_protocol')
            raw.extend(chunk)
        try:
            return json.loads(raw)
        except (ValueError, UnicodeDecodeError):
            raise CaptureError('decoder_protocol') from None

    def _write(self, payload, deadline):
        view = memoryview(payload)
        while view:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([], [self.process.stdin], [], remaining)[1]:
                raise CaptureError('decoder_timeout')
            try:
                n = os.write(self.process.stdin.fileno(), view[:4096])
            except BlockingIOError:
                continue
            if n <= 0:
                raise CaptureError('decoder_protocol')
            view = view[n:]

    def judge(self, scene, index, role, pcm):
        if self.process is None:
            raise CaptureError('decoder_failed')
        if not 0 < len(pcm) <= MAX_CLIP_SECONDS * RATE * 2 or len(pcm) % 2:
            raise CaptureError('clip_duration')
        header = json.dumps({'scene': scene, 'i': index, 'role': role, 'bytes': len(pcm)}).encode()
        try:
            deadline = time.monotonic() + 90
            self._write(struct.pack('!I', len(header)) + header + pcm, deadline)
            result = self._read(max(0, deadline - time.monotonic()))
            validate_result(result)
            return result
        except (BrokenPipeError, OSError, ValueError, CaptureError):
            self.close()
            raise CaptureError('decoder_failed') from None

    def close(self):
        if getattr(self, 'process', None) is not None:
            p, self.process = self.process, None
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    p.kill(); p.wait(timeout=3)
            p.stdin.close(); p.stdout.close()


def validate_result(result):
    if set(result) != {'verdict', 'reason', 'transcript_word_count', 'audio_seconds', 'decode_s'}:
        raise CaptureError('decoder_protocol')
    if result['verdict'] not in ('correct', 'wrong', 'unknown', 'not_applicable'):
        raise CaptureError('decoder_protocol')
    # Reasons from the judge are collapsed by the worker, never arbitrary text.
    if result['reason'] not in ('matched_truth', 'contradicted_truth', 'unresolved_truth',
                                'not_scored', 'low_confidence', 'no_audio', 'decoder_failed'):
        raise CaptureError('decoder_protocol')
    for key in ('transcript_word_count', 'audio_seconds', 'decode_s'):
        if not isinstance(result[key], (int, float)) or not math.isfinite(result[key]) or result[key] < 0:
            raise CaptureError('decoder_protocol')


def decode(model, header, pcm):
    import numpy as np
    import answer_judge
    t0 = time.monotonic()
    audio = np.frombuffer(pcm, dtype='<i2').astype(np.float32) / 32768
    result = {'verdict': 'unknown', 'reason': 'no_audio', 'transcript_word_count': 0,
              'audio_seconds': round(len(audio) / RATE, 4), 'decode_s': 0.0}
    if len(audio) and float(np.sqrt(np.mean(audio ** 2))) >= .001:
        segments, _ = model.transcribe(audio, language='en', beam_size=5, temperature=0,
                                      condition_on_previous_text=False, vad_filter=False)
        segments = list(segments)
        text = ' '.join(s.text for s in segments)
        result['transcript_word_count'] = len(text.split())
        if not segments or any(s.avg_logprob < -.7 or s.no_speech_prob > .5 for s in segments):
            result['reason'] = 'low_confidence'
        else:
            judged = answer_judge.judge(header['scene'], header['i'], text, role=header['role'])
            result['verdict'] = judged['verdict']
            result['reason'] = {'correct': 'matched_truth', 'wrong': 'contradicted_truth',
                                'unknown': 'unresolved_truth', 'not_applicable': 'not_scored'}[judged['verdict']]
        del text, segments
    audio.fill(0)
    result['decode_s'] = round(time.monotonic() - t0, 3)
    return result


def worker(model_path):
    # No audio files or network clients are used. Prevent process core dumps too.
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    from faster_whisper import WhisperModel
    model = WhisperModel(str(model_path), device='cpu', compute_type='int8', cpu_threads=2,
                         num_workers=1, local_files_only=True)
    print(json.dumps({'ready': True}), flush=True)
    source = sys.stdin.buffer
    while prefix := source.read(4):
        if len(prefix) != 4:
            return 2
        size, = struct.unpack('!I', prefix)
        if not 0 < size <= 1024:
            return 2
        header = json.loads(source.read(size))
        n = header['bytes']
        if not isinstance(n, int) or not 0 < n <= RATE * 2 * MAX_CLIP_SECONDS or n % 2:
            return 2
        pcm = source.read(n)
        if len(pcm) != n:
            return 2
        result = decode(model, header, pcm)
        del pcm
        print(json.dumps(result, allow_nan=False), flush=True)
    return 0


def score_answers(events, plays, offset, scored, buffer, decoder):
    import evaluation
    reqs = evaluation.requests(events)
    epochs = {pid: i for i, pid in enumerate(dict.fromkeys(k[0] for k in reqs))}
    by_request = {(epochs[k[0]], k[1]): q for k, q in reqs.items()}
    answers = []
    for row in scored['lines']:
        if row['scene'] not in ('A', 'B', 'C', 'E'):
            continue
        record = {'scene': row['scene'], 'i': row['i'], 'utterance_id': row['utterance_id'],
                  'verdict': 'unknown', 'reason': 'attribution_unknown'}
        q = by_request.get((row.get('request_epoch'), row['request_id']))
        if row['outcome'] in ('held', 'not heard'):
            record.update(verdict='not_answered', reason='no_direct_answer')
        elif row['direct'] and q and q['speech_start'] is not None:
            guard = GUARD_SECONDS + scored.get('timing_uncertainty_s', .001) + CAPTURE_CLOCK_BUDGET_S
            a, b = q['speech_start'] - offset - guard, q['speech_end'] - offset + guard
            # Do not mistake the Mac's synthetic prompt, another answer, or a timer for this answer.
            contaminated = any(p['t0'] < b and p['t1'] > a for p in plays)
            contaminated |= any(other is not q and any(t - offset < b and t - offset + d / 1000 > a
                                 for t, d in other['audio']) for other in reqs.values())
            if contaminated:
                record['reason'] = 'overlapping_audio'
            elif row['scene'] == 'E' and row['i'] in (0, 4):
                record['reason'] = 'reminder_context_unverified'
            elif row['scene'] == 'E' and row['i'] == 1 and not any(p['scene'] == 'D' for p in plays):
                record['reason'] = 'room_context_missing'
            else:
                try:
                    pcm = buffer.extract(a, b)
                    record.update(decoder.judge(row['scene'], row['i'], row['role'], pcm))
                    del pcm
                except CaptureError as exc:
                    record['reason'] = str(exc) if str(exc) in ('capture_discontinuity', 'capture_clock_changed', 'capture_clock_unverified',
                        'capture_limit', 'capture_coverage', 'clip_duration', 'decoder_failed', 'capture_night_ended') else 'capture_failed'
        answers.append(record)
    counts = {k: sum(r['verdict'] == k for r in answers)
              for k in ('correct', 'wrong', 'unknown', 'not_answered', 'not_applicable')}
    result = {'version': 'answer-correctness/1', 'method': 'offline_asr_conservative_rules',
              'qualification': 'first_night_required', 'lines': answers, 'counts': counts}
    if isinstance(buffer, PCMBuffer) and buffer.clock_evidence is not None:
        result['capture_clock'] = buffer.clock_evidence
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--worker', action='store_true', help=argparse.SUPPRESS)
    parser.add_argument('--check', action='store_true', help='load the local model; never opens microphone')
    parser.add_argument('--model', type=Path, default=MODEL)
    args = parser.parse_args()
    if args.worker:
        try:
            return worker(args.model)
        except Exception:
            return 2
    if args.check:
        decoder = Decoder(args.model)
        decoder.close()
        print('Local decoder ready; microphone not opened; acoustic check still required.')
        return 0
    parser.error('use --check; live capture is only available through run.py --judge-answers')


if __name__ == '__main__':
    raise SystemExit(main())

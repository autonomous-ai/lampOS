"""CoreAudio/CF test doubles only: never load a framework or query real audio."""
import ctypes as C
import hashlib
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import speaker_device as speaker


def put(pointer, value_type, value):
    C.cast(pointer, C.POINTER(value_type))[0] = value


class Libraries:
    """Write ABI-shaped out parameters without dereferencing any CF object."""

    def __init__(self):
        self.device_ids = [42, 42]
        self.uid = 0x123456789  # Catch accidental 32-bit pointer assumptions.
        self.raw = 'fixture:usb:é:🔊'.encode('utf-8')
        self.length = len(self.raw.decode().encode('utf-16-le')) // 2
        self.converted = None
        self.used = None
        self.type_id = 7
        self.status = {}
        self.sizes = {}
        self.calls = []
        self.audio = SimpleNamespace(
            AudioObjectGetPropertyDataSize=Mock(side_effect=self.size),
            AudioObjectGetPropertyData=Mock(side_effect=self.data))
        self.cf = SimpleNamespace(
            CFGetTypeID=Mock(side_effect=lambda uid: self.type_id),
            CFStringGetTypeID=Mock(return_value=7),
            CFStringGetLength=Mock(side_effect=lambda uid: self.length),
            CFStringGetBytes=Mock(side_effect=self.bytes),
            CFRelease=Mock(), CFRetain=Mock())

    def record(self, kind, device, address, qualifier_size, qualifier):
        address = C.cast(address, C.POINTER(speaker._Address)).contents
        assert (address.mScope, address.mElement) == (int.from_bytes(b'glob', 'big'), 0)
        assert qualifier_size == 0 and qualifier is None
        selector = address.mSelector
        assert selector in (speaker._DEFAULT_OUTPUT, speaker._DEVICE_UID)
        assert device == (1 if selector == speaker._DEFAULT_OUTPUT else 42)
        self.calls.append((kind, device, selector))
        return selector

    def size(self, device, address, qualifier_size, qualifier, output):
        selector = self.record('size', device, address, qualifier_size, qualifier)
        expected = C.sizeof(C.c_void_p) if selector == speaker._DEVICE_UID else 4
        put(output, C.c_uint32, self.sizes.get(('size', selector), expected))
        return self.status.get(('size', selector), 0)

    def data(self, device, address, qualifier_size, qualifier, size, output):
        selector = self.record('data', device, address, qualifier_size, qualifier)
        value_type = C.c_void_p if selector == speaker._DEVICE_UID else C.c_uint32
        assert C.cast(size, C.POINTER(C.c_uint32))[0] == C.sizeof(value_type)
        value = self.uid if selector == speaker._DEVICE_UID else self.device_ids.pop(0)
        put(output, value_type, value)
        put(size, C.c_uint32, self.sizes.get(('data', selector), C.sizeof(value_type)))
        return self.status.get(('data', selector), 0)

    def bytes(self, uid, span, encoding, loss, external, buffer, capacity, used):
        assert uid.value == self.uid
        assert (span.location, span.length) == (0, self.length)
        assert (encoding, loss, external) == (0x08000100, 0, 0)
        assert capacity == 4 * self.length
        for i, byte in enumerate(self.raw[:capacity]):
            buffer[i] = byte
        put(used, C.c_long, len(self.raw) if self.used is None else self.used)
        return self.length if self.converted is None else self.converted


class SpeakerDevice(unittest.TestCase):
    def setUp(self):
        platform = patch.object(speaker.sys, 'platform', 'darwin')
        platform.start()
        self.addCleanup(platform.stop)
        # This guard also applies to the non-Mac and binding-error tests.
        loader = patch.object(speaker.C, 'CDLL', side_effect=AssertionError('real load forbidden'))
        self.loader = loader.start()
        self.addCleanup(loader.stop)
        self.libs = Libraries()

    def identity(self):
        return speaker.identity(core_audio=self.libs.audio, core_foundation=self.libs.cf)

    def assert_released(self, count=1):
        self.assertEqual(self.libs.cf.CFRelease.call_count, count)
        for call in self.libs.cf.CFRelease.call_args_list:
            self.assertEqual(call.args[0].value, self.libs.uid)
        self.libs.cf.CFRetain.assert_not_called()

    def test_identity_hashes_exact_utf8_and_releases_once(self):
        result = self.identity()
        self.assertEqual(result, {'device_id': 42,
                                 'uid_sha256': hashlib.sha256(self.libs.raw).hexdigest()})
        self.assertIs(type(result['device_id']), int)
        self.assertRegex(result['uid_sha256'], r'\A[0-9a-f]{64}\Z')
        self.assert_released()
        self.loader.assert_not_called()
        self.assertEqual(self.libs.calls, [
            ('size', 1, speaker._DEFAULT_OUTPUT), ('data', 1, speaker._DEFAULT_OUTPUT),
            ('size', 42, speaker._DEVICE_UID), ('data', 42, speaker._DEVICE_UID),
            ('size', 1, speaker._DEFAULT_OUTPUT), ('data', 1, speaker._DEFAULT_OUTPUT)])

    def test_uid_is_not_normalized_or_trimmed(self):
        for uid in [' id ', 'é', 'e\u0301', 'x' * speaker._MAX_UID_UNITS]:
            with self.subTest(uid_length=len(uid)):
                self.libs = Libraries()
                self.libs.raw = uid.encode()
                self.libs.length = len(uid)
                self.assertEqual(self.identity()['uid_sha256'],
                                 hashlib.sha256(uid.encode()).hexdigest())
                self.assert_released()

    def test_non_mac_refuses_before_loading_or_binding(self):
        for platform in ['linux', 'win32', 'freebsd']:
            with self.subTest(platform=platform), patch.object(speaker.sys, 'platform', platform):
                with self.assertRaisesRegex(speaker.Incomplete, 'requires macOS'):
                    speaker.identity()
                with self.assertRaises(speaker.Incomplete):
                    self.identity()
        self.loader.assert_not_called()
        self.assertEqual(self.libs.calls, [])

    def test_partial_injection_refuses_without_native_load(self):
        for libraries in [{'core_audio': self.libs.audio}, {'core_foundation': self.libs.cf}]:
            with self.assertRaises(speaker.Incomplete):
                speaker.identity(**libraries)
        self.loader.assert_not_called()

    def test_framework_load_failures(self):
        for effects in [[OSError('unavailable')], [self.libs.audio, OSError('unavailable')]]:
            with self.subTest(effects=len(effects)):
                self.loader.side_effect = effects
                with self.assertRaisesRegex(speaker.Incomplete, 'frameworks or symbols'):
                    speaker.identity()
        self.assertEqual(self.libs.calls, [])

    def test_normal_loader_path_uses_only_mock_libraries(self):
        self.loader.side_effect = [self.libs.audio, self.libs.cf]
        self.assertEqual(speaker.identity()['device_id'], 42)
        self.assertEqual([call.args[0] for call in self.loader.call_args_list], [
            '/System/Library/Frameworks/CoreAudio.framework/CoreAudio',
            '/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation'])
        self.assert_released()

    def test_missing_symbol_refuses_before_any_property_read(self):
        del self.libs.cf.CFRelease
        with self.assertRaisesRegex(speaker.Incomplete, 'frameworks or symbols'):
            self.identity()
        self.assertEqual(self.libs.calls, [])

    def test_every_property_status_failure_is_incomplete(self):
        for selector in [speaker._DEFAULT_OUTPUT, speaker._DEVICE_UID]:
            for kind in ['size', 'data']:
                for status in [-50, 1]:
                    with self.subTest(selector=selector, kind=kind, status=status):
                        self.libs = Libraries()
                        self.libs.status[kind, selector] = status
                        with self.assertRaisesRegex(speaker.Incomplete, f'OSStatus {status}'):
                            self.identity()
                        # Even a nonzero output pointer on an error is undefined;
                        # do not inspect, retain or release it.
                        self.assert_released(0)
                        self.libs.cf.CFGetTypeID.assert_not_called()

    def test_malformed_property_sizes_never_dereference_pointer(self):
        for selector in [speaker._DEFAULT_OUTPUT, speaker._DEVICE_UID]:
            expected = C.sizeof(C.c_void_p) if selector == speaker._DEVICE_UID else 4
            for kind in ['size', 'data']:
                for size in [0, expected - 1, expected + 1, 0xffffffff]:
                    with self.subTest(selector=selector, kind=kind, size=size):
                        self.libs = Libraries()
                        self.libs.sizes[kind, selector] = size
                        with self.assertRaisesRegex(speaker.Incomplete, 'property size'):
                            self.identity()
                        self.assert_released(0)
                        self.libs.cf.CFGetTypeID.assert_not_called()
                        if kind == 'size':
                            self.assertNotIn(('data', 42 if selector == speaker._DEVICE_UID else 1,
                                              selector), self.libs.calls)

    def test_zero_default_device_refuses_before_uid_read(self):
        self.libs.device_ids = [0]
        with self.assertRaisesRegex(speaker.Incomplete, 'No default output'):
            self.identity()
        self.assert_released(0)
        self.assertEqual(len(self.libs.calls), 2)

    def test_null_uid_is_not_released(self):
        self.libs.uid = None
        with self.assertRaisesRegex(speaker.Incomplete, 'Null device UID'):
            self.identity()
        self.assert_released(0)
        self.libs.cf.CFGetTypeID.assert_not_called()

    def test_non_string_uid_is_released_without_string_access(self):
        self.libs.type_id = 99
        with self.assertRaisesRegex(speaker.Incomplete, 'not a CFString'):
            self.identity()
        self.assert_released()
        self.libs.cf.CFStringGetLength.assert_not_called()

    def test_invalid_uid_lengths_release_without_allocating_conversion_buffer(self):
        for length in [-1, 0, speaker._MAX_UID_UNITS + 1, 2**60]:
            with self.subTest(length=length):
                self.libs = Libraries()
                self.libs.length = length
                with self.assertRaisesRegex(speaker.Incomplete, 'UID length'):
                    self.identity()
                self.assert_released()
                self.libs.cf.CFStringGetBytes.assert_not_called()

    def test_incomplete_conversion_and_invalid_byte_counts_release(self):
        for attribute, values in [('converted', [-1, 0, self.libs.length - 1, self.libs.length + 1]),
                                  ('used', [-1, 0, 4 * self.libs.length + 1])]:
            for value in values:
                with self.subTest(attribute=attribute, value=value):
                    self.libs = Libraries()
                    setattr(self.libs, attribute, value)
                    with self.assertRaisesRegex(speaker.Incomplete, 'conversion'):
                        self.identity()
                    self.assert_released()

    def test_malformed_uid_content_releases(self):
        for raw, length in [(b'\xff', 1), (b'\xed\xa0\x80', 1), (b'a\x00b', 3), (b'a', 2)]:
            with self.subTest(raw=raw):
                self.libs = Libraries()
                self.libs.raw, self.libs.length = raw, length
                with self.assertRaises(speaker.Incomplete):
                    self.identity()
                self.assert_released()

    def test_unexpected_conversion_or_hash_exception_still_releases(self):
        self.libs.cf.CFStringGetBytes.side_effect = RuntimeError('fixture')
        with self.assertRaisesRegex(RuntimeError, 'fixture'):
            self.identity()
        self.assert_released()
        self.libs = Libraries()
        with patch.object(speaker.hashlib, 'sha256', side_effect=RuntimeError('fixture')):
            with self.assertRaisesRegex(RuntimeError, 'fixture'):
                self.identity()
        self.assert_released()

    def test_changed_or_missing_default_on_recheck_refuses_after_release(self):
        for device in [0, 43]:
            with self.subTest(device=device):
                self.libs = Libraries()
                self.libs.device_ids = [42, device]
                with self.assertRaises(speaker.Incomplete):
                    self.identity()
                self.assert_released()

    def test_final_read_error_occurs_after_release(self):
        def release(uid):
            self.libs.status['data', speaker._DEFAULT_OUTPUT] = -50
        self.libs.cf.CFRelease.side_effect = release
        with self.assertRaisesRegex(speaker.Incomplete, 'OSStatus -50'):
            self.identity()
        self.assert_released()

    def test_abi_binding_uses_pointer_width_and_signed_status(self):
        self.identity()
        self.assertEqual(C.sizeof(speaker._Address), 12)
        self.assertEqual(C.sizeof(speaker._Range), 2 * C.sizeof(C.c_long))
        self.assertIs(self.libs.audio.AudioObjectGetPropertyData.restype, C.c_int32)
        self.assertIs(self.libs.cf.CFGetTypeID.restype, C.c_ulong)
        self.assertIs(self.libs.cf.CFStringGetLength.restype, C.c_long)
        self.assertEqual(self.libs.cf.CFRelease.argtypes, [C.c_void_p])
        self.assertIsNone(self.libs.cf.CFRelease.restype)
        self.assertEqual(self.libs.cf.CFStringGetBytes.argtypes,
                         [C.c_void_p, speaker._Range, C.c_uint32, C.c_ubyte, C.c_ubyte,
                          C.POINTER(C.c_ubyte), C.c_long, C.POINTER(C.c_long)])


if __name__ == '__main__':
    unittest.main(verbosity=2)

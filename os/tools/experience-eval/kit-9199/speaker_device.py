"""Read-only macOS default-output identity; no volume, mute or playback API.

The supervisor must separately require volume 70/unmuted and compare identities
around its snapshots. These reads are not atomic and cannot detect a route that
changes away and back between reads. Native calls have no timeout: the supervisor
must bound the lifetime of its probe process if it needs a deadline.

ABI and ownership source: installed Apple SDK CoreAudio/AudioHardware.h,
AudioHardwareBase.h (device UID explicitly transfers a CFObject to the caller),
and CoreFoundation/CFBase.h and CFString.h. No framework is loaded on import.
"""
import ctypes as C
import hashlib
import sys


class Incomplete(RuntimeError):
    """A trustworthy default-output identity could not be obtained."""


class _Address(C.Structure):
    _fields_ = [('mSelector', C.c_uint32), ('mScope', C.c_uint32),
                ('mElement', C.c_uint32)]


class _Range(C.Structure):
    _fields_ = [('location', C.c_long), ('length', C.c_long)]


_SYSTEM = 1
_DEFAULT_OUTPUT = int.from_bytes(b'dOut', 'big')
_DEVICE_UID = int.from_bytes(b'uid ', 'big')
_GLOBAL = int.from_bytes(b'glob', 'big')
_UTF8 = 0x08000100
# Deliberate fail-closed resource limit, not an Apple UID length guarantee.
_MAX_UID_UNITS = 4096


def _bind(core_audio, core_foundation):
    u32p = C.POINTER(C.c_uint32)
    addressp = C.POINTER(_Address)
    signatures = [
        (core_audio, 'AudioObjectGetPropertyDataSize', C.c_int32,
         [C.c_uint32, addressp, C.c_uint32, C.c_void_p, u32p]),
        (core_audio, 'AudioObjectGetPropertyData', C.c_int32,
         [C.c_uint32, addressp, C.c_uint32, C.c_void_p, u32p, C.c_void_p]),
        (core_foundation, 'CFGetTypeID', C.c_ulong, [C.c_void_p]),
        (core_foundation, 'CFStringGetTypeID', C.c_ulong, []),
        (core_foundation, 'CFStringGetLength', C.c_long, [C.c_void_p]),
        (core_foundation, 'CFStringGetBytes', C.c_long,
         [C.c_void_p, _Range, C.c_uint32, C.c_ubyte, C.c_ubyte,
          C.POINTER(C.c_ubyte), C.c_long, C.POINTER(C.c_long)]),
        (core_foundation, 'CFRelease', None, [C.c_void_p]),
    ]
    for library, name, result, arguments in signatures:
        function = getattr(library, name)
        function.restype = result
        function.argtypes = arguments


def _property(core_audio, device, selector, value_type):
    address = _Address(selector, _GLOBAL, 0)
    size = C.c_uint32()
    status = core_audio.AudioObjectGetPropertyDataSize(
        device, C.byref(address), 0, None, C.byref(size))
    if status != 0:
        raise Incomplete(f'CoreAudio property size failed: OSStatus {status}')
    expected = C.sizeof(value_type)
    if size.value != expected:
        raise Incomplete('Unexpected CoreAudio property size')
    value = value_type()
    status = core_audio.AudioObjectGetPropertyData(
        device, C.byref(address), 0, None, C.byref(size), C.byref(value))
    if status != 0:
        raise Incomplete(f'CoreAudio property read failed: OSStatus {status}')
    if size.value != expected:
        # A partial/invalid pointer is not safe to pass even to CFRelease.
        # Only a successful, exactly sized CFStringRef establishes ownership.
        raise Incomplete('Unexpected CoreAudio returned property size')
    return value


def _default_output(core_audio):
    device = _property(core_audio, _SYSTEM, _DEFAULT_OUTPUT, C.c_uint32).value
    if device == 0:
        raise Incomplete('No default output device')
    return device


def _uid_hash(core_foundation, uid):
    if core_foundation.CFGetTypeID(uid) != core_foundation.CFStringGetTypeID():
        raise Incomplete('Device UID is not a CFString')
    length = core_foundation.CFStringGetLength(uid)
    if not 0 < length <= _MAX_UID_UNITS:
        raise Incomplete('Invalid device UID length')
    capacity = 4 * length
    buffer = (C.c_ubyte * capacity)()
    used = C.c_long()
    # GetBytes uses explicit lengths, forbids lossy conversion with lossByte=0,
    # and adds neither a terminator nor an external-representation BOM.
    converted = core_foundation.CFStringGetBytes(
        uid, _Range(0, length), _UTF8, 0, 0, buffer, capacity, C.byref(used))
    if converted != length or not 0 < used.value <= capacity:
        raise Incomplete('Incomplete device UID conversion')
    raw = bytes(buffer[:used.value])
    try:
        text = raw.decode('utf-8', errors='strict')
    except UnicodeDecodeError:
        raise Incomplete('Invalid device UID encoding') from None
    if '\x00' in text or len(text.encode('utf-16-le')) // 2 != length:
        raise Incomplete('Malformed device UID')
    # UID is opaque: do not trim whitespace or normalize Unicode.
    return hashlib.sha256(raw).hexdigest()


def identity(*, core_audio=None, core_foundation=None):
    """Return {device_id: positive int, uid_sha256: lowercase SHA-256 hex}.

    Raise Incomplete on unsupported platforms or failed/invalid native reads.
    Both libraries may be injected together for tests; no native load then occurs.
    A final default-device read rejects an observed route change during the probe.
    """
    if sys.platform != 'darwin':
        raise Incomplete('Default-output identity requires macOS')
    if (core_audio is None) != (core_foundation is None):
        raise Incomplete('Inject both CoreAudio and CoreFoundation libraries')
    try:
        if core_audio is None:
            core_audio = C.CDLL(
                '/System/Library/Frameworks/CoreAudio.framework/CoreAudio')
            core_foundation = C.CDLL(
                '/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation')
        _bind(core_audio, core_foundation)
    except (OSError, AttributeError):
        raise Incomplete('Required macOS frameworks or symbols unavailable') from None
    device = _default_output(core_audio)
    uid = _property(core_audio, device, _DEVICE_UID, C.c_void_p)
    if not uid.value:
        raise Incomplete('Null device UID')
    try:
        digest = _uid_hash(core_foundation, uid)
    finally:
        # AudioHardwareBase.h gives us one owned reference despite the Get name.
        # Do not CFRetain it: release exactly once, including validation failures.
        core_foundation.CFRelease(uid)
    if _default_output(core_audio) != device:
        raise Incomplete('Default output changed during identity read')
    return {'device_id': device, 'uid_sha256': digest}

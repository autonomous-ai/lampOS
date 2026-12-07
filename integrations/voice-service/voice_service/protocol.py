"""Wire format of the voice WebSocket.

Text frames: JSON control messages with a "type". Binary frames: audio only.
Up: PCM16 LE 16 kHz mono, no header. Down: an 8-byte header (u32 reply_id, u32 seq, LE), then PCM16 LE 24 kHz mono.
"""
import json
import struct

RATE_IN = 16000
RATE_OUT = 24000
FRAME_MS = 20
FRAME_BYTES = RATE_IN * 2 * FRAME_MS // 1000  # 640
HEADER = struct.Struct("<II")

# Server tools: reserved names; a client tool with one of these names is refused (bad_tool_schema).
SERVER_TOOL_NAMES = ("memory_search", "remember", "web_search")

LANGUAGES = ("en", "vi", "ja", "zh", "ko", "fr")


def pack_audio(reply_id: int, seq: int, pcm: bytes) -> bytes:
    return HEADER.pack(reply_id, seq) + pcm


def unpack_audio(frame: bytes) -> tuple[int, int, bytes]:
    reply_id, seq = HEADER.unpack_from(frame)
    return reply_id, seq, frame[HEADER.size:]


def msg(type_: str, **fields) -> str:
    return json.dumps({"type": type_, **fields}, ensure_ascii=False)


class ProtocolError(Exception):
    def __init__(self, code: str, message: str, fatal: bool = False):
        super().__init__(message)
        self.code = code
        self.message = message
        self.fatal = fatal


def check_tools(tools) -> list[dict]:
    """The client's tools: OpenAI function schemas. Each may carry "timeout_s" (kept apart, not sent to the model)."""
    if tools is None:
        return []
    if not isinstance(tools, list):
        raise ProtocolError("bad_tool_schema", "tools must be a list", fatal=True)
    out = []
    for t in tools:
        fn = t.get("function") if isinstance(t, dict) else None
        name = fn.get("name") if isinstance(fn, dict) else None
        if t.get("type") != "function" or not isinstance(name, str) or not name:
            raise ProtocolError("bad_tool_schema", "each tool needs type=function and function.name", fatal=True)
        if name in SERVER_TOOL_NAMES:
            raise ProtocolError("bad_tool_schema", f"{name} is a server tool name", fatal=True)
        out.append(t)
    return out

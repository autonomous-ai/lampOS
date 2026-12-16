"""Foxglove WebSocket protocol v1 framing, as the spec gives it:
https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md

Text messages are JSON objects with an "op". Binary messages begin with a one-byte opcode, and every
integer in them is little-endian.
"""

from __future__ import annotations

import struct

SUBPROTOCOL = "foxglove.websocket.v1"

# Binary opcodes the server sends.
MESSAGE_DATA = 0x01
TIME = 0x02
SERVICE_CALL_RESPONSE = 0x03
FETCH_ASSET_RESPONSE = 0x04

# Binary opcodes the client sends.
CLIENT_MESSAGE_DATA = 0x01
SERVICE_CALL_REQUEST = 0x02

_MESSAGE_DATA = struct.Struct("<BIQ")  # opcode, subscription id, receive time (ns)
_TIME = struct.Struct("<BQ")  # opcode, server time (ns)
_SERVICE_CALL = struct.Struct("<BIII")  # opcode, service id, call id, encoding length
_CLIENT_MESSAGE_DATA = struct.Struct("<BI")  # opcode, channel id


def client_message_data(channel_id: int, payload: bytes) -> bytes:
    """A Client Message Data frame: one message on a channel this client advertised."""
    return _CLIENT_MESSAGE_DATA.pack(CLIENT_MESSAGE_DATA, channel_id) + payload


def service_call_request(service_id: int, call_id: int, encoding: str, payload: bytes) -> bytes:
    """A Service Call Request frame."""
    name = encoding.encode()
    return _SERVICE_CALL.pack(SERVICE_CALL_REQUEST, service_id, call_id, len(name)) + name + payload


def message_data(data: bytes) -> tuple[int, int, bytes]:
    """A Message Data frame: (subscription id, receive time in ns, payload)."""
    _need(data, _MESSAGE_DATA.size, "message data")
    _, subscription, at = _MESSAGE_DATA.unpack_from(data)
    return subscription, at, data[_MESSAGE_DATA.size :]


def server_time(data: bytes) -> int:
    """A Time frame: the server's time in ns."""
    _need(data, _TIME.size, "time")
    return _TIME.unpack_from(data)[1]


def service_call_response(data: bytes) -> tuple[int, int, str, bytes]:
    """A Service Call Response frame: (service id, call id, encoding, payload)."""
    _need(data, _SERVICE_CALL.size, "service call response")
    _, service, call, length = _SERVICE_CALL.unpack_from(data)
    end = _SERVICE_CALL.size + length
    _need(data, end, "service call response")
    return service, call, data[_SERVICE_CALL.size : end].decode(), data[end:]


def _need(data: bytes, size: int, what: str) -> None:
    if len(data) < size:
        raise ValueError(f"a {what} frame of {len(data)} bytes is too short: at least {size}")

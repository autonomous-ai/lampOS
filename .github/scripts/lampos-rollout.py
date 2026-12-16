"""Construct rollout authorizations. No network, key lookup or publication."""
import base64
import hashlib
import json
import re

FORMAT = "lampos-rollout/1"
DOMAIN = FORMAT.encode("ascii") + b"\0"
LIMIT = 8192


def encoded(data):
    return json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("ascii")


def require(condition, error):
    if not condition:
        raise ValueError(error)


def gate_id(host):
    require(re.fullmatch(r"lamp-[0-9a-f]{4}", host), "invalid gate hostname")
    return hashlib.sha256(DOMAIN + host.encode("ascii")).hexdigest()


def payload(*, channel, sequence, github_envelope_sha256, cdn_envelope_sha256, audience,
            revision, not_before, expires_at, share_bps, gate_ids):
    """Inputs are the exact verified GitHub and CDN envelope digests, never URLs."""
    require(channel == "lamp-voice", "invalid channel")
    for digest in (github_envelope_sha256, cdn_envelope_sha256):
        require(isinstance(digest, str) and re.fullmatch("[a-f0-9]{64}", digest), "invalid digest")
    for number in (sequence, revision, not_before, expires_at):
        require(type(number) is int and 0 < number < 2**64, "invalid number")
    require(expires_at > not_before, "empty lease")
    require(type(share_bps) is int and share_bps in (0, 1000, 10000), "invalid share")
    require(isinstance(gate_ids, list) and all(isinstance(v, str) and re.fullmatch("[a-f0-9]{64}", v)
                                             for v in gate_ids), "invalid gate id")
    if audience == "stable":
        require(not gate_ids, "stable grant cannot name a gate")
    else:
        require(audience == "gate" and 1 <= len(gate_ids) <= 32 and len(set(gate_ids)) == len(gate_ids),
                "gate grant requires distinct devices")
    return encoded(dict(channel=channel, sequence=sequence, github_envelope_sha256=github_envelope_sha256,
                        cdn_envelope_sha256=cdn_envelope_sha256, audience=audience, revision=revision,
                        not_before=not_before, expires_at=expires_at, share_bps=share_bps, gate_ids=gate_ids))


def grant(public, sign, **fields):
    """The caller supplies a signing function and the raw Ed25519 verification key."""
    require(isinstance(public, bytes) and len(public) == 32, "invalid verification key")
    raw = payload(**fields)
    signature = sign(DOMAIN + raw)
    require(isinstance(signature, bytes) and len(signature) == 64, "invalid signature size")
    result = encoded(dict(format=FORMAT, key=hashlib.sha256(public).hexdigest()[:16],
                          authorization=base64.b64encode(raw).decode("ascii"),
                          signature=base64.b64encode(signature).decode("ascii")))
    require(len(result) <= LIMIT, "oversized authorization")
    return result

"""One Pollen handover for the camera and both PCMs, including cold boots."""
import http.client
import json
import sys
import time


def request(action, timeout=5):
    client = http.client.HTTPConnection("127.0.0.1", 8000, timeout=timeout)
    try:
        client.request("GET" if action == "status" else "POST", "/api/media/" + action)
        response = client.getresponse()
        if response.status != 200:
            raise RuntimeError(f"Pollen {action} returned HTTP {response.status}")
        return json.loads(response.read())
    finally:
        client.close()


# At power-on systemd starts Pollen's daemon at once, but its API answers only
# once uvicorn is up: 15 s after the start on the office robot (18 Dec). The
# five handover attempts below cover about 10 s, so a cold boot first waits
# here, well inside the unit's start timeout. Each look at its status is short,
# so a daemon that accepts but hangs still ends the wait in time: at most
# 62 s here, and 58 s each for the release and its give-back (hear-m2 on
# #11520), inside the unit's 200 s.
DAEMON_WAIT_S = 60
WAIT_REQUEST_S = 2


def wait_for_daemon(limit=DAEMON_WAIT_S):
    deadline = time.monotonic() + limit
    while True:
        try:
            request("status", timeout=WAIT_REQUEST_S)
            return
        except (OSError, http.client.HTTPException, ValueError, RuntimeError):
            if time.monotonic() >= deadline:
                raise
            time.sleep(2)


def handover(action):
    for attempt in range(5):
        try:
            request(action)
            if request("status").get("released") is (action == "release"):
                return
            raise RuntimeError(f"Pollen did not confirm {action}")
        except (OSError, http.client.HTTPException, ValueError, RuntimeError):
            if attempt == 4:
                raise
            time.sleep(2)


def main(args):
    if args == ["release"]:
        # Nothing has been asked of Pollen yet, so a daemon that never answers
        # leaves nothing to give back.
        wait_for_daemon()
        try:
            handover("release")
        except Exception:
            # A lost reply can leave Pollen without devices even on failed start.
            handover("acquire")
            raise
    elif args == ["acquire"]:
        handover("acquire")
    else:
        sys.exit("expected release or acquire")


if __name__ == "__main__":
    main(sys.argv[1:])

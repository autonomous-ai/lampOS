"""One Pollen handover for the camera and both PCMs, including cold boots."""
import http.client
import json
import sys
import time


def request(action):
    client = http.client.HTTPConnection("127.0.0.1", 8000, timeout=5)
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
# here, well inside the unit's start timeout.
DAEMON_WAIT_S = 90


def wait_for_daemon(limit=DAEMON_WAIT_S):
    deadline = time.monotonic() + limit
    while True:
        try:
            request("status")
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

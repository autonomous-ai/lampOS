# Run one user task, print compact progress, and speak its nonempty final answer.
# SDK follows tasks/step and tasks/status; services: think/slow, tasks/call, voice/say.
# Run: python think_slow_aloud.py 'Your task' [address]; or set LAMP.
import argparse
import unicodedata

import lamp


def on_step(step):
    # No private arguments/results; escape controls and bound even status fields.
    print("step", *(f"{key}={str(step.get(key, ''))[:48]!r}" for key in ("n", "kind", "tool")))


def main(address=None, task="Give me one short useful thought."):
    try:
        with lamp.connect(address):
            text = lamp.think_slow(task, on_step=on_step, timeout=600)
            if text is None or (isinstance(text, str) and not text.strip()):
                print("Task returned no words; nothing to speak.")
                return
            if not isinstance(text, str) or len(text.encode("utf-8")) > 900 or any(unicodedata.category(c) == "Cc" for c in text):
                raise ValueError("Final answer must be at most 900 UTF-8 bytes with no control characters")
            reply = lamp.call("voice/say", {"skill": "kit-demo", "text": text, "exact": True,
                              "quiet": True, "expires_in_ms": 5000}, timeout=30)
            print("voice/say:", reply)
            if not isinstance(reply, dict) or reply.get("outcome") != "spoken" or reply.get("error"):
                raise RuntimeError(f"Final answer was not spoken: {reply!r}")
            return reply
    except (TimeoutError, KeyboardInterrupt):
        print("Stopped waiting; the remote task or submitted speech may continue. This does not cancel it.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Run one task and read its final words aloud.")
    parser.add_argument("task")
    parser.add_argument("address", nargs="?")
    args = parser.parse_args()
    main(args.address, args.task)

import secrets
import time
import lamp

topic = "tutorial/hello/run_" + secrets.token_hex(4)
with lamp.connect(timeout=5):
    lamp.publish(topic, {"stage": "ready"})
    with lamp.listen(topic, timeout=5, queue_size=8) as messages:
        wanted = {"stage": "hello", "nonce": secrets.token_hex(8)}
        lamp.publish(topic, wanted)
        deadline = time.monotonic() + 5
        for message in messages:
            if time.monotonic() > deadline:
                raise RuntimeError("No matching message before the deadline")
            if message == wanted:
                print("Read back my fresh message")
                break
        else:
            raise RuntimeError("Stream ended before the fresh message arrived")
    print("Topic:", topic)

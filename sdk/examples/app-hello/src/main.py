"""The same import pai code, run as a Store app (DRAFT, sdk/docs/one-library.md).

Run it with no robot: pai sim --background, then pai sim app sdk/examples/app-hello.
"""
import pai

pai.connect()  # an app: its app socket, with app.json's grants and topics

presence = next(iter(pai.listen("room/presence", timeout=5)))
print("room/presence:", presence)

pai.publish("demo/hello", {"from": "app-hello", "someone": presence.get("someone")})
print("published demo/hello")

pai.say("Hello from an app.")
print("said a line")

try:
    pai.listen("camera/jpeg", timeout=1)
except pai.ServiceError as error:
    print("camera/jpeg:", error)

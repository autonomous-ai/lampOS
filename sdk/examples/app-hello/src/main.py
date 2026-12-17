"""The same import pai code, run as a Store app (DRAFT, sdk/docs/one-library.md).

Run it with no robot: pai sim --background, then pai sim app sdk/examples/app-hello.
Its app.json grants speak only. Topics in app.json ("topics": {"read": [...], "publish": [...]})
wait for the robot's own check to accept them; pai sim app already reads them.
"""
import pai

pai.connect()  # an app: its app socket, with app.json's grants

pai.say("Hello from an app.")
print("said a line")

try:
    pai.listen("room/presence", timeout=1)
except pai.ServiceError as error:
    print("room/presence:", error)

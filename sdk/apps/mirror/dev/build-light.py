"""Run with ROBOT set to the address of your simulator, then pick Build light in Mirror."""
import pai

with pai.connect(), pai.listen("work/build") as builds:
    print("Ready for Build light", flush=True)
    for build in builds:
        state = build["state"]
        if state in ("failed", "passed"):
            passed = state == "passed"
            with pai.light("green" if passed else "red", 3, wait=False):
                pai.gesture("laugh" if passed else "shy")
            print(state, flush=True)

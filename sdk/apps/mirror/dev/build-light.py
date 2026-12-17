"""Run with ROBOT set to the address of your simulator, then pick Build light in Mirror."""
import pai

with pai.connect(), pai.listen("work/build") as builds:
    print("Ready for Build light", flush=True)
    started = False
    for build in builds:
        state = build["state"]
        # The last result of an earlier run (the example's, say) is still kept: wait for a new build.
        if state == "running":
            started = True
        elif started and state in ("failed", "passed"):
            passed = state == "passed"
            with pai.light("green" if passed else "red", 3, wait=False):
                pai.gesture("laugh" if passed else "shy", wait=False)
                pai.sleep(3)
            print(state, flush=True)

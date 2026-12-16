"""Hello nod: come back to your desk, and the lamp greets you with a small nod and a warm glow."""
import pai

away_s = None                                        # how long the desk was empty, once seen empty
try:
    pai.connect()                                   # the lamp named in $ROBOT
    for presence in pai.listen("room/presence"):    # about once a second
        if not presence["someone"]:
            away_s = presence["nobody_s"]            # nobody here, for this many seconds
            continue
        if away_s and away_s >= 60 and presence.get("by") == "face":     # back, after a minute or more
            try:                                     # a warm glow that gives your light back, and a small nod
                pai.light("warm", 3, seconds=10, wait=False)
                pai.gesture("nod", source="skill:hello-nod", priority="skill")   # a skill's: it gives way to talk
                print(f"welcome back, after {away_s} s away")
            except pai.LampError as e:              # the body dropped it, and says why (asleep, someone talking)
                print("no nod:", e)
        away_s = None
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    pass

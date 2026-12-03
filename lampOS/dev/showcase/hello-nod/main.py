"""Hello nod: come back to your desk, and the lamp greets you with a small nod and a warm glow."""
import lamp


def main():
    lamp.connect()                                       # the lamp named in $LAMP
    away_s = None                                        # how long the desk was empty, once seen empty
    for presence in lamp.listen("room/presence"):        # about once a second
        if not presence["someone"]:
            away_s = presence["nobody_s"]                # nobody here, for this many seconds
            continue
        if away_s and away_s >= 60 and presence.get("by") == "face":     # back, after a minute or more
            lamp.call("body/mood", {"gesture": "nod",    # a small nod, asked as a skill's: it gives way to talk
                                    "source": "skill:hello-nod", "priority": "skill"})
            clock = lamp.latest("expression/state")["stamp"]              # the lamp's own clock
            lamp.publish("light/request", {              # a warm glow that gives your light back by itself
                "claim": {"source": "skill:hello-nod", "priority": "skill",
                          "clock_id": clock["clock_id"], "until_us": clock["at_us"] + 10_000_000},
                "light": {"on": True, "colour": "warm", "level": 3}})
            print(f"welcome back, after {away_s} s away")
        away_s = None


lamp.run(main)                                       # Ctrl-C ends it quietly

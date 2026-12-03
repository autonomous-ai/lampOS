import lamp

with lamp.connect(timeout=5):
    topics = lamp.topics()
    print("Joint topic:", any(t["topic"] == "body/joint_states" for t in topics))
    with lamp.listen("body/joint_states", timeout=3, queue_size=8) as messages:
        for number in range(1, 4):
            message = next(messages)
            print("Sample", number, "joints:", len(message["position"]))
    newest = lamp.latest("body/joint_states", timeout=2)
    print("Latest available:", newest is not None)

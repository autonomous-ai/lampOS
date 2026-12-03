import lamp


def progress(step):
    print("Step:", step.get("about") or step.get("kind", "unknown"))


with lamp.connect(timeout=5):
    answer = lamp.think_slow(
        "Reply with one sentence about a short desk break. Do not use tools, change files or contact anyone.",
        on_step=progress,
        timeout=90,
    )
    if not isinstance(answer, str) or not answer.strip():
        raise RuntimeError("No final answer; do not treat admission as completion")
    print("Final:", answer.strip())

"""Enforce startup only after a verified train and a seven-day trial."""
from datetime import datetime, timedelta, timezone
import os
from pathlib import Path


def report(outcome, first_green, now, summary):
    required = bool(first_green) and now >= (
        datetime.fromisoformat(first_green.replace("Z", "+00:00")) + timedelta(days=7)
    )
    mode = "required" if required else "report only"
    print(f"## Product unit startup — {outcome} ({mode})", file=summary)
    if outcome == "success":
        return 0
    message = (f"ARM64 product unit smoke {outcome} ({mode}). See the guest setup, "
               "FAIL lines and unit journals in the smoke step.")
    print(f"**{message}**", file=summary)
    print(("::error::" if required else "::warning::") + message)
    return int(required)


if __name__ == "__main__":
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as stream:
        raise SystemExit(report(os.environ["SMOKE_OUTCOME"], os.environ["FIRST_GREEN_TRAIN_UTC"],
                                datetime.now(timezone.utc), stream))

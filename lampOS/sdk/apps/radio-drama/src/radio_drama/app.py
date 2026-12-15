"""Radio drama, the smallest app that uses the `account` grant: it asks the lamp for the series list on the Autonomous
API and says the first title, then asks for an episode's play link. The app holds no key and no account token:
`lamp.account(method, path)` asks the lamp to make one of the three fixed calls built-in apps may make (`docs/apps.md`,
"Account calls"): `GET /radio-drama/series`, `GET /radio-drama/series/<slug>` and `POST /radio-drama/episodes/<id>/play`."""

import asyncio


def tonight(answer: dict) -> str:
    """The line to say for the series list's answer: the first title, or why there is none."""
    series = answer["body"].get("series", []) if answer["status"] == 200 else []
    return f"Tonight: {series[0]['title']}." if series else "There is nothing to play tonight."


async def main() -> None:
    """Connect on the app socket, say the first series once, ask for its first episode's play link, and end when the
    lamp's connection ends (the unit restarts it)."""
    from lampos import Lamp

    async with await Lamp.connect_app() as lamp:
        answer = await lamp.account("GET", "/radio-drama/series")
        await lamp.say(tonight(answer))
        series = answer["body"].get("series", []) if answer["status"] == 200 else []
        if series:
            one = await lamp.account("GET", f"/radio-drama/series/{series[0]['slug']}")
            episodes = one["body"].get("episodes", []) if one["status"] == 200 else []
            if episodes:
                await lamp.account("POST", f"/radio-drama/episodes/{episodes[0]['id']}/play")
        await lamp.wait_closed()


if __name__ == "__main__":
    asyncio.run(main())

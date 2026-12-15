"""Radio drama, the smallest app that uses the `account` grant: it asks the lamp for tonight's episode on the
Autonomous API and says its title. The app holds no key and no account token: `lamp.account(method, path, body)` asks
the lamp to make one of the calls `app.json`'s `account` list names, for the owner."""

import asyncio


def tonight(answer: dict) -> str:
    """The line to say for the backend's answer: its first episode's title, or why there is none."""
    if answer["status"] != 200:
        return "There is no episode tonight."
    episodes = answer["body"].get("episodes", [])
    return f"Tonight: {episodes[0]['title']}." if episodes else "There is no episode tonight."


async def main() -> None:
    """Connect on the app socket, say tonight's episode once, tell the backend it was played, and end when the lamp's
    connection ends (the unit restarts it)."""
    from lampos import Lamp

    async with await Lamp.connect_app() as lamp:
        answer = await lamp.account("GET", "/radio-drama/episodes")
        await lamp.say(tonight(answer))
        if answer["status"] == 200 and answer["body"].get("episodes"):
            await lamp.account("POST", "/radio-drama/plays", {"episode": answer["body"]["episodes"][0]["id"]})
        await lamp.wait_closed()


if __name__ == "__main__":
    asyncio.run(main())

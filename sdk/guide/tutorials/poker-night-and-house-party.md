# Poker night and the house party

Two rooms where your robot hosts friends. Each has three moments: a short scene
that sends your program events, and up to three goals that tick as your
robot reacts. Do [your first moment](your-first-moment.md) first if you have
never played one.

Each room has an easy, a normal and an expert moment.

| Room | Moment | Your robot should |
|---|---|---|
| Poker night | **Whose turn** | turn to each player under a white spotlight, and say the pot after every bet |
| Poker night | **Showdown** | say one line of suspense as the cards go up, then crown the winner with a light show |
| Poker night | **Shot clock** | warn a slow player with ten seconds left, count down with the light, stop when they act |
| House party | **Play something upbeat** | put music on when asked, then pulse its light to the beat |
| House party | **Midnight toast** | count down, lead the toast, then remind people leaving about water and a ride home |
| House party | **Keep it down** | when the neighbour texts, turn the music down, say why kindly and dim to a warm light |

## Play one

1. Start the simulator with `pai sim --background`, then open `pai mirror`.
2. Click the room name at the top and choose **Poker night** or **House party**.
   In a terminal, `pai sim scene poker-night` does the same.
3. Open **Moments**, pick one and press **Watch the example** to see it succeed.
4. Press **Starter code**, save it as a file and run it with `python`, or
   switch the card to **JavaScript** and run that one with `node` (see
   [the JavaScript kit](../../js/README.md)). When it prints **Ready for …**,
   press **Try my program**.
5. Change the lines marked with a comment: your words, colours and moves.
   Play again until every goal ticks.

From a terminal only: start your program, then run
`pai sim play whose-turn --check`. It prints each goal as met or missed.

## What the rooms send

| Topic | When | Fields |
|---|---|---|
| `cards/turn` | a player's turn | `player`, `who`, `yaw` (their direction in degrees), `pot`, `to_call`, and in Shot clock `clock_s` |
| `cards/bet` | a bet, call, raise or fold | `player`, `action`, `amount`, `pot` |
| `cards/reveal` | a hand goes face up | `player`, `hand`, `yaw` |
| `cards/winner` | the winner | `player`, `hand`, `pot`, `yaw` |
| `music/now` | a song starts or ends | `state` (`playing` or `ended`), `title`, `artist`, `bpm` |
| `party/clock` | ten seconds before, and at, midnight | `time`, `to_midnight_s`, `midnight` |
| `party/leaving` | guests get their coats | `who` |
| `phone/message` | a text comes in | `from`, `text`, `time` |

Your program asks for music by publishing `music/play` with
`{"mood": "upbeat"}` and `latest=True`, and turns it down with `music/volume`
and `{"level": "low"}`. The room's speaker listens to both.

## Tips

- **Listen before it happens.** Start your program before you press Try my
  program. An event sent before you listen is gone.
- **Stay within reach.** A lamp turns about 22° each way. The starters clamp
  `yaw` to ±20, so a player at 45° still gets a clear turn.
- **Give the light back.** Use `with pai.light(...):`. The ring returns to its
  own light when the block ends, which is one of the goals.
- **One line at a time.** `pai.say` waits until the line is spoken, so keep
  lines short when bets come fast.

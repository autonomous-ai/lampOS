# Lamp tutorials

Step by step, as ROS's beginner tutorials go, with the lamp in turtlesim's place and Mirror in
rqt's: no command line to learn and nothing to build, just Python and a browser.

Each tutorial has a goal, what you need first, numbered tasks with the exact code and the output
you'll see, a summary and the next step. Every step is checked against the library's fake bridge,
and the ones that only read are checked on a real lamp too.

| | Tutorial | You will | Time |
|---|---|---|---|
| 1 | [Connect, and open Mirror](01-connect.md) | See the lamp in Mirror and connect from Python | 5 min |
| 2 | [Topics: see and listen](02-topics.md) | List topics, read a kept value, listen | 10 min |
| 3 | [Services: say and nod](03-services.md) | Make it speak and nod, and see what the body did | 10 min |
| 4 | [Publish your own topic](04-publish.md) | Put your messages on the bus and read them back | 10 min |
| 5 | [Your first reflex: presence → nod](05-reflex.md) | Get a nod when you come back to the desk | 10 min |
| 6 | [Move the lamp](06-move.md) | Play your own move, in degrees | 10 min |
| 7 | [Camera and microphone](07-camera-and-mic.md) | Take a frame, read the room's loudness and the sound | 10 min |
| 8 | [Think fast](08-think-fast.md) | Get a line from the voice's chat model, then say it | 5 min |
| 9 | [Think slow](09-think-slow.md) | Give the lamp's agent a task, step by step | 10 min |
| 10 | Record and play back | Later | |

You need Python 3.10 or newer with the library (see [Build for your lamp](../README.md), about a
minute to install), and the lamp on your network with its bridge on.

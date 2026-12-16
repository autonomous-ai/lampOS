# Think fast

## Background

Think fast gets one quick line from the robot's chat model, in the robot's character.
Nothing is spoken, and no tools run.

```sh
pai fast 'Give me one short desk-break tip.'
```

It prints:

```text
This is a stand-in answer: no model runs on the simulated robot.
```

This is the output of `pai sim`. A real robot writes its own.

`--say` has the robot say it too. `--no-persona` drops the robot's character.
`pai doctor` says whether think fast is on.

Next → [Think slow](07-think-slow.md)

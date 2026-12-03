# Think fast

## Background

Think fast asks the lamp's chat model for one quick line, in the lamp's character.
You get text back: nothing is spoken, and no tools are used.

```sh
lm fast 'Give me one short desk-break tip.'
```

It prints:

```text
Time for a short walk.
```

Expected: one line, here from `lm sim`; on a lamp the wording varies. Add `--no-persona`
for a plain model answer instead of the lamp's character, and `--say` to have the lamp say
it too. `lm doctor` says whether think fast is on.

Next → [Think slow](07-think-slow.md)

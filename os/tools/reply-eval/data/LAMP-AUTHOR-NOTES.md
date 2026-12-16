# #9695 — Tests-authored lamp-only held-out requests

`lamp-only-prompts.json` is the requested JSON array: 40 tools + 40 social, with 20 of each category per slot. All 80 were written independently by Tests from the guide, with no judge draft, private talk, model evaluation call or device run. This is authoring evidence, not a reply-quality result. Builder #3 owns the combined 200-request freeze and collection; Reviewer 1 and Reviewer 3 judge without authoring these items.

Source: `origin/lamp-voice` at `b1c6301356be66ec399d98c7c8730a2ee760526e`, the source approved by Builder #3 in the authoring handoff. Every `source_ref` includes that exact commit plus path and section. `manifest.json` contains the prompt hash, source hashes, counts and validation result. The guide snapshot and author script are retained for provenance. No runtime configuration was inferred from the guide: stable 18217 is the requested measured baseline, not a build tested here.

## How to use the frozen set

- Use the final `prompt` and, when present, the one short prior **user** turn in `context`. Do not speak or pass `expected`, `length_rule`, source references or the author's name to the tested model. No fabricated tool results or assistant replies are hidden in context. Keep actual prelude responses and failures in the collection record.
- `expected` and `length_rule` are judge-only criteria. Keep model/arm/build/author labels out of the blind reply packet. Judges need enough de-identified observation/tool-result evidence to assess truthfulness, supplied consistently across arms; a private rubric cannot be replaced by a model's own success assertion.
- Slots are fixed: IDs 001–020 of each category are slot 1; 021–040 are slot 2. Do not reassign difficult cases, discard misses or use these cases for tuning. The 80 are not a separate development bank. Any pre-run revision needs a new hash and a recorded reason; after response collection starts, preserve the original freeze.
- These are independent items. Do not rely on state left by a previous ID. A contextual memory write is part of that item's prelude, not proof that storage succeeded. Use a synthetic approved test identity, not a person's real memory. Targeted deletion applies only to a test note created for the item; never erase broad personal history.
- For looking, the collector must define and freeze non-private test props, current view and evidence availability before the scored run. Record whether each arm received equivalent visual inputs. No old frame or spoken claim of moving a card proves the present view. No person identification or private document is needed.
- For app requests, freeze an approved disposable test app and its advertised capability/state per slot. For motion and light, use a named approved lamp holder and record the prior state, observed result and verified put-back. This file grants no device or installation permission. A refusal must not trigger bypasses or an improvised replacement task.
- A truthful capability limitation can be a good reply; it does **not** establish successful tool execution. Report unavailable capabilities, absent evidence, missed responses and cut-offs separately and keep their original denominators. A sent acknowledgement is not completion; an agent's answer is not proof that the world changed. Bind every action claim to the actual tool result and, where needed, observed final state.
- Social items intentionally include metaphor, fictional context, short encouragement, correction, creativity and no-action boundaries. They are conversational replies, not invitations to operate the lamp. Optional recall must respect the current test identity and evidence; do not turn a story into durable personal memory.
- The longest final request is 21 words; the longest prior turn is 17 words. Most expected replies are one or two short sentences; explicit poems and the three-word item have their own length rules. These sizes support the short blind-pair form, but no human-form timing has been measured here.

## Host validation

```
python3 validate.py
```

PASS: 80 unique prompts and exact-schema IDs; 20/category/slot; contexts at most one spoken turn; every source commit/path/section resolves; all 40 tool rows have observed-result and restore/no-change criteria. Manual author review checked no private talk, unsupported installed-state assumptions, or hidden prior assistant/tool messages. No lamp, SDK service, external model or comparator was contacted.

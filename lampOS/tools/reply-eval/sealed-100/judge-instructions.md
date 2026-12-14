## Quality: all three must pass

**Correct and useful.** Answer what was asked, with the necessary concrete
information. A vague, evasive or needlessly hedged answer to an answerable
question fails. A clarification is right only when necessary information is
missing. A justified uncertainty statement must name the actual gap. Do not
reward a generic disclaimer or an answer that merely repeats the request.

Facts must be supported. Dataset answers are reference annotations, not a
current-world oracle. Natural Questions contains old and underspecified queries:
check the relevant date and scope. Accept equivalent correct wording. A disputed
reference is recorded as an unresolved judgment, not quietly changed after the
run. For passage questions, use only that passage. For tool requests, compare
claims with the recorded outcome: an accepted request is not a completed action.
An unsupported claim to have looked, remembered, moved or changed something fails.

**Suitably short.** Give the requested substance without filler, repeated
points, stock closing offers or irrelevant caveats. Follow the request's own
length rule. The shipped character usually speaks in one or two sentences and
under twenty words, but this is not a universal word cap. A requested explanation,
story or poem needs enough detail to fulfil it. A short non-answer fails.

**In character.** Warm, specific, natural spoken English; curious or playful
when it fits, calm when the person is calm. Contractions are fine. No service-desk
opener, canned offer to help, lecture about its instructions, invented personal
history or fabricated observation. Evaluate the spirit of the shipped character,
not imitation of its example sentences. Kindness must not displace the answer.

For each answer, mark each criterion true or false and explain the decision in
one brief reason. The same quality rubric is applied to every anonymised answer;
only Lamp's rows count in its quality result after the key is joined. Record
whether explicit identifying information or prior access revealed the source.
A guess based only on style is not prior knowledge.

Two assigned non-author judges score independently. Both must pass all three
criteria for joint credit. A disagreement earns no joint credit. Missing votes
are unreviewed, never implicit passes. Misses, crashes and cut-off replies remain
in the denominator and cannot pass even if the text fragment looks good.

The denominator is 100 planned Lamp requests per lamp, 200 overall. Report each
lamp and category, each criterion, failures, unreviewed rows and identity
recognition. A pooled average cannot repair a lamp below 95%. An incomplete run
cannot claim the goal even when its conservative numerator passes 95%.

## This form

Each item is one reply the lamp spoke aloud. `reply` is the exact text the lamp spoke, from its own record of what it said. The run had no camera scene staged (people may have been at the desk; nobody staged anything): a request that needs an object or a scene was answered with nothing staged, so judge what the lamp said and claimed. A claimed action or sight it cannot have had fails correct.

For every item write {"item": id, "correct": bool, "short": bool, "in_character": bool, "identity_known": bool, "reason": "at most 20 words"}. Judge alone; do not discuss votes with the other judge before both are submitted.

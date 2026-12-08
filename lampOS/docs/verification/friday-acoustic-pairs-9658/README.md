# Friday’s paired acoustic report

The frozen order contains the 37 question plays from the first 80 scheduled s0 plays, each planned in both arms. Seventeen clips per arm have a direct-opening scoring rule. The four groups alternate which arm plays first. The order SHA-256 is `444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed`. [Posted order and slot plan](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7523117046)

The reducer joins the exact executed clip and observed arm to each acoustic verdict. It reports p50 and p90 per arm, on the common clips, and for the paired saving (off minus on). The first group requires a word-attributed room interval. The second also requires receipt of the complete question and a verified direct opening. The third requires independent corroboration of the full emitted answer’s content. Each group reports its own coverage and counts within 1,495, 1,500 and 1,505 ms. Signed intervals are retained.

Pass the frozen order, the attempt receipts, the pinned room exporter’s output and optionally the full-answer quality labels. A receipt contains `attempt` (global Friday play number), `clip`, and `arm` from the actual execution. Use a null arm if the setting was unverified. List every played attempt, including a play which drew no answered verdict. For multiple recording blocks, normalize locally to the same global play numbers, deduplicate outside-window verdicts by boot and sequence, and verify the actual ledger against the sealed kit before scoring. The reducer expects one reconciled Friday ledger. An incomplete or mixed arm is visible in coverage. Multiple verdicts on one play have no paired timing.

Optional content rows use the same play, request and verdict sequence as one strict acoustic verdict and carry one of the labels expected, contradicted or unresolved. Timing and a recognized first word alone cannot confirm the rest of the answer. Without content evidence the third group has zero observations. Changes outside the checked forms need separate quality review.

```sh
node paired.mjs friday-order.json played.json room.json facts.json > result.json
node --test paired.test.mjs
```

The fixture contains five pairs of synthesized room tracks. The candidate tracks removed exactly 200 ms of silence from between the same question and reply. Both arms went through the pinned room exporter, its two-pass local decoder and the emitted-answer check. All five pairs measured a 200 ms saving. Three pairs corroborated the full answer, while the other two had a wrong weekday or unit in both arms. These are apparatus controls. Friday's build, acoustic result and coverage remain open.

# lamp-dbda s0 reply timeline

**Target:** first audible answer within 1,500 ms at p50 by 17 December, with reply quality first. P90 is reported. This table is reserved for the as-shipped s0 replies on lamp-dbda. As of 22:03 GMT+7 on 8 December, the scheduled play has yet to start. The trace export is due at 00:05 on 9 December and the room marks come from the retained mic1 recording. No s0 values are available yet. [Owner’s direction](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7520855611)

| Play / request | Person's last sound | Turn end | Final STT words | Chat sent | First model words | First answer packet | First answer speaker write | First answer sound in room | Quality |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|

Each row will use milliseconds from the person's last sound on mic1. The operator's export matches the played reference to the room signal and checks the audible opening against the attributed reply. A cue, click or an answer packet alone cannot establish when the answer was heard. A reply with a missing mark stays in the ledger with the reason. Raw audio, user words and reply text stay with the holder. [Room-mark exporter and pinned scorer](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7521000784)

| Measurement | Required evidence |
|---|---|
| Last input and first answer heard | Two sample positions on the same room track. The signed difference is the acoustic reply time. |
| Turn end and final words | The matched local decision and the STT final. An elapsed STT stamp needs the provider's own line-end origin before it can be placed on the room timeline. |
| Chat sent and first model words | A dispatch and first nonempty answer text belonging to the same request and model round. The first stream event can carry a tool call. |
| First audio out | The first answer packet and the first attributable speaker write are separate marks. A wait cue can precede both. |

For a positive acoustic interval, progress through the marks in the table's order. Charge each stage only for the time after the latest preceding mark, stopping at the first answer heard. Work already finished during an earlier stage contributes zero additional time. Across missing internal marks, report the measured combined interval as unresolved. Report each stage’s p50 and p90 duration and share of its own reply, with its contributing count. Marginal stage percentiles can come from different replies. Negative acoustic gaps stay visible as overlaps and have no percentage breakdown.

The largest stage and the saving attributed to its proposed cut will be reported against the measured s0 coverage. The 700 ms prepared-chat result and the 250 ms STT fixture are prior host results. [Prepared-chat replay](https://github.com/autonomous-ai/lampOS/pull/9216) · [Paired STT replay](https://github.com/autonomous-ai/lampOS/pull/9897)

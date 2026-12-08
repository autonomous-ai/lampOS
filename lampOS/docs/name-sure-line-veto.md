# A different-name line beside a Sure hearing

Part of #9660. `LAMP_NAME_SURE_LINE_VETO=on` is an experimental guard on the
second route's existing `LAMP_NAME_WORDS=on` rule, itself used only with
`LAMP_SIMPLE_CALL=on`. It is off unless its value is exactly `on`; no product
unit enables it. It changes no score bar, quiet eligibility or second-read
schedule.

After the existing rule returns `Sure`, the guard refuses that name hearing
only if the **same request's available raw line** is classified
`GreetingAnotherName`. This existing class means a greeting followed by a
non-Lamp/non-alias token; it also includes "Hey can you help" and "Hello
there". It is not proof of a person's name, and enabling the guard can
reject such a genuine call at Sure confidence. No classifier change is
included. It writes `path=sure_another_name` in the existing
numeric/class journal. It keeps no transcript. Missing words, a line from
another request, `Other`, accented Lamp calls and every non-Sure result keep
the existing result. The line's `OK Lamp` refusal still comes first. A segment
read cannot override this refusal or supply the guard's evidence.

The provider notes the final line before inserting a carried prefix or
repairing the name. `Ruler::line` matches its request ID. The guard reuses
that snapshot after the existing decision; it starts no network call, reads
no file, takes no additional lock and adds no wait. Slow or missing STT does
not cause a new wait for this guard. Normal settlement still ignores a
second read for a Sure hearing.

## What a refusal means

This rejects the hearing as a **new name call**. It does not veto an existing
conversation, a recent call, a head tap, a computer-opened turn, the lamp's
own turn or an independently held quiet call. Care-line replies and the separate
unjudged kept-name path also bypass this guard. Those can still authorize a
reply. The final `simple_verdict` and quiet carrier decide as before. A
`no call` journal line alone is not evidence of an ignored non-call or an
inaudible reply. This is separate from #9863's admission after `NoPath`.

The existing one-entry raw-line cache is replaced by a newer line. It is not
a history lookup; an older request whose cache was replaced has no line
available to this guard. Existing retirement/privacy handling of pending
reads stays unchanged. Request IDs, live-turn authority and final output
privacy remain the engine's responsibility; this guard grants no authority.

## Evidence and limits

The [replay receipt](verification/name-sure-line-veto-20261208/README.md)
compiles the production rule on saved numeric/class inputs. Across 400
labelled calls it changes no outcome: **345 admitted before and after**, not
400 successful calls. Non-calls change **24/400 to 23/400**, closing only
0239. On the originally held-out half the corresponding counts are
**182/209 unchanged** and **11/206 to 10/206**. This material was already
inspected; it is development replay, not new held-out validation or a goal
score. Its 61 no-line cases keep their saved quiet outcomes and do not
exercise live carrier ownership.

The target is **zero added wait/network work**, with added per-evaluation
CPU cost p99 below 100 us and maximum below 1 ms. Host synthetic timing can
check only the pure function. First-use/repeated end-of-speech to answer
feedback, slow STT, capture gaps and final dispatch remain unmeasured on a
lamp. Activation requires a separately authorized matched lamp run with
ordinary/accented calls, Sure/Other calls 0663 and 0734, no-line quiet calls,
follow-ups and the explicit-name conflict. Retain runtime/build/switch,
request identity, raw class, decision and final reply ownership; missing
proof remains unknown. No device operation is authorized by this document.

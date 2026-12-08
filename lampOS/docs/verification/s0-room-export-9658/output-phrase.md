# First output phrase observed by the coordinator

This appendix divides the observed decision-to-packet interval at a timestamp already in the retained numeric K export. The timestamp is the coordinator’s first keyed, unfinished output transcript. On the second route, the engine emits the text for each speech piece and ends the output transcript with an empty finished event. Fixed replies also produce transcript events. A returned piece may contain filler. The event provides a later observation than the model’s first text token and cannot identify when the chat request was dispatched.

The reader requires an explicit numeric turn, an unambiguous session and turn-publisher identity, one corresponding ledger reply, and an output timestamp within its verified decision-to-packet interval. It requires the first keyed output phrase in the session for that request. If it falls outside the interval, a subsequent phrase is ineligible. Unkeyed input and finished transcript records are excluded. The output contains play, request, verdict sequence, timestamps and reason labels. All arithmetic uses the voice monotonic clock. Original acoustic and provider-relative intervals remain separate.

Run on the retained numeric files with Python’s standard library.

```sh
python3.12 -I output_phrase.py s0-kinds.tsv s0-joined.json
```

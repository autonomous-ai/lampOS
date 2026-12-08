# SDK discovery budget fixture verification

For #9748, 8 December 2026. This covers the discovery signature in the frozen
19:00 SDK timing census: run 47969057516, Mac job 147150177662. Its first attempt
failed `test_find_starts_no_fallback_lookup_once_its_time_is_spent` at 160.76 ms
against a 160 ms elapsed-time ceiling. That historical failure stays counted.
The current base, `4a4279679`, already includes the Mac `STALL` allowance added
by `4b9f871dcf`; this change does not alter that allowance or any assertion.

The two discovery tests stub DNS and a single IPv4 connection that consumes
its entire 80 ms budget. Previously that stub slept on the real clock. Host
scheduling could therefore affect the test of whether a fallback lookup starts
with no budget left. `DiscoveryTime` advances only when the injected lookup or
connection consumes time. The library and CLI modules use it only inside these
synchronous tests, and pytest restores their bindings afterward. The standard
library clock and sleep functions remain unchanged.

The fallback lookup still costs 200 ms in the fixture. Both tests retain their
original family-list predicate, elapsed predicate, timeout, exception or CLI
exit/message checks. The real deadline guards in the library and CLI are
unchanged. The fixture checks thread ownership and elapsed real time on each
clock access, failing after five seconds; this is a cooperative guard against
clock-polling regressions, not an interrupt for an arbitrary blocking call.
No SDK source, package version, network behavior or product deadline changes.

## Local checks

On macOS, Python 3.12, with `lampOS/dev/python/src` on `PYTHONPATH`:

```sh
python -B -m pytest -q -p no:cacheprovider \
  lampOS/dev/python/tests/test_client.py lampOS/dev/python/tests/test_cli.py
```

All 150 cases passed in 50.60 s. The two changed test functions are the only
existing test functions whose AST changed, and every existing assertion AST
in both files is identical to the base. All 28 SDK source files are byte
identical to the base; packaging and version files are unchanged.

Five additional local controls passed against the candidate checkout:

- Add a 250 ms host delay to the injected connection, with `STALL = 0` to
  exercise the original strict 160 ms ceiling: both original tests pass.
- Remove each product deadline guard separately in memory: both original tests
  fail at their original assertion because the observed families become IPv4
  followed by the forbidden full lookup. Neither failure comes from the
  fixture's five-second guard.
- Confirm the process-wide clock functions are untouched, module and socket
  bindings restore, and an expired real guard raises.

A separate before/after probe delays the socket stub by the same 250 ms on
both versions, again with `STALL = 0`. The base fails the original elapsed
assertions at 353 ms (CLI) and 343 ms (library), with only IPv4 looked up;
the candidate passes both. This comparison isolates host scheduling from
fake socket budget consumption, not real LAN latency.

These controls and logs are review evidence under
`/tmp/tests-sdk-discovery-budget-evidence`; they do not modify product source.
Hosted Mac and ARM64 gates remain separate. No physical lamp, network discovery
on a real LAN, audio, or end-to-end latency has been qualified by this fixture
change. Green runs do not erase the census's first-attempt failures or by
themselves establish that the 95% goal has been reached.

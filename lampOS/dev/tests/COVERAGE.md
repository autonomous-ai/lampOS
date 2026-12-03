# Developer kit coverage — evidence matrix

Snapshot: 2 December 2026; assigned source freeze from the lead’s 22:35 GMT+7 message, with the later Tests9ce host-gate receipt and completed persona reports reconciled on 2 December (first-timer/ROS batch through 22:43; later TEAM bug notes through 22:55). Deadline: **3 December 2026, 09:00 GMT+7**, per [the revised plan][PLAN]. This is an initial inventory, **not 100% coverage or final-stack qualification**. Current integration **source**: `54b9af09ad5d04fa550a256f2faed28bea0d1968` (`first/kit-integration`, confirmed in [the 22:53 receipt][YAWREAL]). The original 22:35 census used `94a165c06a8f4508afa527e187be0ccb4d205e8b`; prior receipts keep their original heads. Installed binary identities and final train/signed release remain unqualified. Combined host source gates passed at the earlier 94a165c freeze with Tests9ce. The unchanged component paths and later tutorial checks are identified below; this is not a combined test of the newer lifecycle implementation. Hosted CI and final installed qualification remain pending.

The [later correction][TRAIN] replaces the proposed installable integration-branch build: Phase 1 uses the manually started latest bridge from about 23:30; Phase 2 repeats the full run on the train-built, signed lamp-voice release, adding fast/slow, camera and developer-mode lifecycle. A branch CI build is not an installed-release receipt.

## Reading the cells

- `PASS` means only the explicitly named observation at the receipt's source/installed heads. Historical or partially attested receipts remain labelled as such. They do not qualify a newer frozen inventory head or the final stack. One successful status/catalog request is not every operation of that service; a tutorial Python block is not its browser/preparation steps.
- `WAIT` means a named producer dependency is outstanding; it is neither PASS nor a reproduced failure. The remaining step-event WAIT is G5b, the separate CLI/weather workflow; RC2 tutorial/module callbacks now have scoped evidence below. The original dependency was assigned to Builder #4 by the lead’s 3 December00:13 instruction (`mk35kwic`). Historical failures remain in their original receipts.
- `FAIL (NR)` means **not run or not verified for that exact row/environment**. Its link identifies the source of the gap or a partial report; it is not a fabricated execution failure. Source inspection, syntax checks, test existence, aggregate counts, and review approval alone do not earn a functional PASS.
- `FAIL (RF)` means an actual reproduced failure at the head named in the linked receipt. `RF expected` is an observed intentional refusal: correct refusal semantics do **not** satisfy the functional operation. Old reproduced failures are not asserted to persist after untested fixes.
- Fake bridge includes host Python fixtures and native bridge loopback with explicitly synthetic private Unix producers. It never means real daemon/hardware success. Sim means the MuJoCo kit simulator, not a generic fake. Physical speech/motion requires independent observation beyond `spoken` / `sent` protocol replies.
- All three cells are populated, including environments where a feature is deliberately unavailable. WAIT is counted separately from PASS and FAIL. No N/A, missing or unverified cell is silently counted as PASS.

## Assigned integration source inventory


The current row source links and census below use **one assigned head**, [54b9af09ad5d04fa550a256f2faed28bea0d1968][INTEGRATION], fetched from `first/kit-integration`. Unlike the original 94a165c freeze, this source includes #9438 developer-mode lifecycle code and unit/install wiring. Its installed On/Off/update/reset behavior remains unqualified. The worktree branch is unchanged; only this document is edited. A source assignment is not an installed-binary attestation or signed-release qualification.

| Inventory at 54b9af09 | Exact source | Count |
|---|---|---:|
| Start guide | [README.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | 8 sections / 33 action rows |
| Tutorials | [tutorials/](https://github.com/autonomous-ai/lampOS/tree/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials) | 9 pages / 28 numbered tasks |
| Cookbook | [examples/README.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/README.md) | 8 recipe cards/scripts |
| Command line | [cli.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | 17 commands (including loop-generated start/stop/rm) |
| Public library | [module](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py), [client](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py), [wire](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py) | 63 function/method/property/protocol rows |
| Bridge services | [Service::ALL/name](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | 20: original14 + apps6 |
| Bridge-made channels | [channels.rs](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/channels.rs) | 2 fixed names + dynamic apps/<name>/log family |
| Concepts / CLI prose | [concepts.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md), [cli.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/cli.md) | 7 concept sections + CLI setup/output; 17 command sections map to C rows |
| Runbook | [HACKATHON.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | 20 checklist/timed/troubleshooting rows |

The tutorial tree byte-matches bbff0d3b72; examples match a8ce8adafa; cli.md matches 2a1e66309a; HACKATHON.md matches 9f6bf32e38. Conformance tests still match 9ce and the Python tree matches 836d. These source equivalences preserve receipt interpretation but do not turn component runs into a combined execution PASS. The current guide's sim launch is `uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim`; the earlier SIMNEW launch omitted `--python 3.12`, so that earlier receipt did not qualify the revised command; SIMMAC3 below later reports the exact kit-checkout launch separately. `reference/` is present with generated topics/services pages and its generator; the earlier component-branch absence is historical. Runtime-dependent topic names still need an installed census;122 observed topics is not a source list.

### Historical component freezes and receipts

The following earlier producer heads are preserved as provenance, not competing current integration targets. Matrix PASS/FAIL cells describe exactly the observations at their linked receipt heads; all unrun current integration behavior remains pending.

These are immutable full hashes captured for this matrix, not floating branch promises. Producer descriptions and their issue comments were read via GitHub API; inventories were read from committed Git objects. The worktree remains on `tests/9418-kit-coverage` at base `452c7aba0c661280cc1328d9ba2ce8fd0b00e00d`; it does not contain the combined stack.

| Producer | Frozen head | Inventory / role |
|---|---|---|
| [#9426](https://github.com/autonomous-ai/lampOS/pull/9426) | `9c28367f63e6501d3e157c5f15c59a57c24c0009` | Eyes camera/image producer and cleanup; latest read retains a cleanup-debt HOLD |
| [#9427](https://github.com/autonomous-ai/lampOS/pull/9427) | `16a9db483ce3feff3c1ecfb80d54e4b8fe84bfc5` | dev/README.md; python/src/lamp/{__init__,client,cli,wire}.py; new apps client functions included |
| [#9429](https://github.com/autonomous-ai/lampOS/pull/9429) | `a98630ef03cee8832b1a8c39ad1ec0a0859e8aa5` | dev/examples/README.md eight numbered recipe cards + eight scripts (a986 requested snapshot) |
| [#9430](https://github.com/autonomous-ai/lampOS/pull/9430) | `17a0adc7f0c5924225e0a6ac1daeea4514dbb10c` | dev/tests conformance / native fixture / CI, historical 154-test base |
| [#9431](https://github.com/autonomous-ai/lampOS/pull/9431) | `665d03eba7c1f56762547f51ccd1d15f59ae9824` | dev/bridge/src/services.rs Service::ALL/name; channels.rs MADE_TOPICS; current memory refusal |
| [#9432](https://github.com/autonomous-ai/lampOS/pull/9432) | `08f09f9be44d6b6bb4f4565799cf8bbe8384ff83` | dev/mirror source/dist; browser work is separate from tutorial Python |
| [#9433](https://github.com/autonomous-ai/lampOS/pull/9433) | `34bb895f26edd47e817e0b05ec089fbad07751af` | slow task/event producer layered on bridge 665d03eb |
| [#9434](https://github.com/autonomous-ai/lampOS/pull/9434) | `a42b29c92116826d97cf31a89877669170c3ca72` | Tasks think.sock producer, default-off |
| [#9438](https://github.com/autonomous-ai/lampOS/pull/9438) | `b7f850210d7da5e43a40e3d5ec983079dda4f6bb` | dev/product and unit lifecycle; storage contract awaiting final integration |
| [#9441](https://github.com/autonomous-ai/lampOS/pull/9441) | `47478f7bb56d6581c32381bb9e7da54c567bf9a4` | dev/HACKATHON.md organiser/team/runbook checks |
| [#9444](https://github.com/autonomous-ai/lampOS/pull/9444) | `5dd532d9facd0a0ecbb3fe772ba404176c6f5fdb` | dev/sim first-cut successor; README section 6 runnable overlay; sim source unchanged from 1b123ee2 |
| [#9445](https://github.com/autonomous-ai/lampOS/pull/9445) | `ccbbd88c5519395b5f36ccb41cef6a21d25c7de0` | dev/tutorials/01–09, VERIFICATION.md, tests, metadata receipt (ccbb requested snapshot) |

### Settled source addendum

Final prose overlay: tutorial `364a14510cfb6c505b17c3946212fa6d23726a29` ([VERIFICATION][TUTFINAL]) corrects FT-7 event/nonretained Mirror guidance, FT-3 coordinate explanation, and the sleeping/delayed-drop boundary. All nine Python blocks and the complete tests tree were compared to10846 and are identical. This is a source/prose correction, not a new device run. Rows T02/T04/T06 now link this prose; historical observations remain below.


| Producer | Additional frozen head | Scope and historical relationship |
|---|---|---|
| #9430 | `d709fb73f7db9e294f62f8e817676d96fcd7428e` | Published successor to 17a0; native closed-memory and exact lm/lampctl CI ownership corrected. The initial working-tree result is now attached to this published head by CURRENT. |
| #9445 | `10846defd49608a9e50262cc8e848284e17a361c` | Successor to ccbb; only page 7, its tests and VERIFICATION change. T07 rows use this source; final364a later changes only prose on pages2/4/6; old page/test/live receipts are retained as historical. |
| #9446 / #9443 | `577e1c2d0139fb45fa55a91e2276ee1c71906ce9` | concepts.md (7 sections) and cli.md (17 command sections plus setup and output/exit guidance). Command examples map to existing C rows; 9 new reference-guide rows cover the other sections. Earlier 5be091ba receipt is explicitly older than this frozen head. |
| #9427 guide overlay | `836d95399ac2023008561cf32dda5871f41decc8` | Quiet-listen change, including `seconds=5, timeout=2`. This does not replace the matrix's installed Python16a9 freeze. QUIETFIX independently resolves the focused silent/flowing/disconnected source regression; it does not qualify the complete guide or stale installs. |

Additional source boundaries:

- #9436 is the tutorial assignment; #9445 is its actual producer PR. #9435 is the simulator assignment; #9444 is its actual PR. #9437 is the runbook assignment; #9441 is its PR. [#9443](https://github.com/autonomous-ai/lampOS/issues/9443) now has producer [#9446][REFDOC], frozen separately below; concepts/CLI source exists, while the earlier guide-link 404 remains historical and INT-links now records integrated navigation at d9c1; reading the pages remains separate. `reference/` was absent from that historical Python snapshot and is present at assigned d9c1.
- Sim historical first cut: `4eb3401b94248a67c915eab4cccbbed1cd355def`; assembled preview: `1031c910c4da3159998c1fa77fb5d063b7b0fe92`. Later event-advertisement fix: `1b123ee2dd244f4eeb48c2825181f006c1e1707b`; current inventory above includes its unchanged sim plus the guide merge. The old preview report does not automatically qualify the new pairing.
- The apps contract comes from [PLAN]: services `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove`, `apps/list`, dynamic `apps/<name>/log`; commands `deploy`, `apps`, `logs [-f]`, `start`, `stop`, `rm`. That historical Python snapshot already contained helpers while bridge665d had14 entries. Assigned d9c1 now implements six apps services (including apps/logs), for20 total, through #9447 a23573c39832c387380d0b6cc26a90d7f77d0ec9. Apps storage defaults to `/var/lib/lampos-bridge/apps`; the `StateDirectory=lampos-bridge` / `LAMP_BRIDGE_APPS` lifecycle wiring from #9438 is present at 54b9af09; reset/supervision/backoff/isolated Python import and vendored dependency behavior require actual execution.
- The one-page guide has eight numbered sections. Actions below include each command/program, setup prerequisite, navigation target and five troubleshooting bullets (the dropped/missing-socket bullet stays one diagnostic row). Its ten-row API summary maps to the exhaustive CLI/library rows rather than being counted twice. The original freeze used the #9444 section6 overlay; assigned d9c1 has the runnable --python3.12 command directly in README. Foxglove's deferred integration sentence is retained as a gap.
- Tutorials have nine pages and **28 numbered tasks** (4 on page 1, 3 on every other page). Each numbered task has its own row. Whole tasks that also require Mirror/physical observation remain FAIL even if the embedded Python/output is proven separately.
- Cookbook numbering follows the actual a986 README, **not the original assignment order**: recipe 7 is slow-aloud; recipe 8 is record/replay; custom gesture and clap are cards 4 and 2. Reports of “7/8 pass” cannot be mapped by ordinal alone. Ten project ideas are explicitly ideas, not ten additional implemented recipes.
- Public Python scope includes every top-level non-private module function, exported `move_counts`, every public Lamp/Listener/Subscription method/property plus constructor/context/iterator protocol, non-private client helpers, and wire functions. This intentionally includes low-level helpers so none disappear from the census. Exception types/constants/`py.typed` are exports, not callable function implementations; internal underscored workers are excluded. `record()` / `replay()` are not implemented library calls; recorder coverage is recipe 8.
- Bridge-made channels are exactly `camera/jpeg` and `think/slow/events` from `MADE_TOPICS`, plus dynamic `apps/<name>/log` implemented in assigned d9c1. Ordinary bus channels (`camera/image`, `mic*/audio`, body, room, etc.) are forwarded, not made. A fresh complete advertised-topic receipt remains required; the old count 118 is not a frozen current inventory of all live topics.

## Evidence receipts

| ID | Source / installed identity | Exact recorded command or procedure | Outcome and limits |
|---|---|---|---|
| [HOST][HOST] | conformance `17a0adc7f0c5924225e0a6ac1daeea4514dbb10c`; installed Python `2aded288fe04e9b8431adce99b9513165bf9fbd3`; private-built bridge identity not restated in this comment | `LAMP_BRIDGE_BIN=<private-built-bridge> python -I -m pytest -q -p no:cacheprovider <installed-library-source>/tests lampOS/dev/tests` | 154 passed / 25.73 s: 77 library, 65 verdict, 12 transport. Two P2s fixed. Old base, not new CLI/events/memory contract integration. |
| [MEM][MEM] | runner 17a0; native bridge `665d03eba7c1f56762547f51ccd1d15f59ae9824`; Python `452c7aba0c661280cc1328d9ba2ce8fd0b00e00d` | Comment names `pytest test_conformance.py + test_bridge_client.py`, actual bridge binary and retained `current-integration.log`; full expanded command not pasted | 74 pass / 3 fail: all native memory fixtures conflict with intentional refusal. Historical mismatch, corrected by d709 in CURRENT; do not request opening memory. |
| [LIVE][LIVE] | runner `4f2b10161238858c1c1df8da388501389f33a64b`; Python 2aded; holder-reported bridge `07f43be4ca`, Mirror `3743fe64ef`, not independently attested | `python -I lampOS/dev/tests/conformance.py 127.0.0.1 --port 18765 --limited-live --observe-seconds 3 --timeout 10 --live-topic body/joint_states --live-topic mic1/audio --report <new-report.json>` | 21:14:09–21:14:13 GMT+7, exit 1 / 4.708 s. 118 topics, 14 services, joints 39, mic1 0, mic2 142, JPEG 6. Speech response 1393.530 ms; nod dispatch 3.349 ms. No independent actuation. SHA256 `45925ee528b8f38052d600e9b2e9de5e1f7f9438d8a57a75dc6b7da3430e9ae6`. |
| [TUT][TUT] / [READ][READ] | tutorial ccbb; stacked Python 9078, execution used installed current event-aware branch ZIP; exact installed Git head and bridge/Mirror head absent from metadata receipt | `python -I -m pytest -q -p no:cacheprovider -o junit_family=xunit1 lampOS/dev/tutorials/tests --junitxml=<new.xml>`; live: `python -I lampOS/dev/tutorials/verify_readonly.py 127.0.0.1:18765 --report new-readonly-report.json` | 27 pass / 4.20 s. Exact Markdown blocks, output and negative controls. Historical live pages 1/2/7; old page 7 hash is superseded. Its fake camera omitted native event kind, so that page's 27-test success is not native-contract qualification (TUTHOLD). No browser, mutation or physical output. Fresh macOS venv install + pip check, not clean OS/Linux. |
| [COOK][COOK] / [COOK2][COOK2] | cookbook a986; installed f7dca and 9078, later reviewer 452c | `LAMP_PYTHON_SOURCE=/private/tmp/third-kit-python-20261202/lampOS/dev/python /private/tmp/third-kit9418-venv/bin/python -m pytest -q --tb=short lampOS/dev/examples/tests` (PR body) | 134 tests + 59 subtests; current slow event fixture, task/store match, pre-reply and failure controls. Recipe-specific synthetic cases, no eight physical holder results or 50-minute dwell. |
| [SIM][SIM] / [SIM2][SIM2] | first cut 4eb3401 / preview 1031c910; slow fix 1b123ee2; historical inventory5dd532d; current assigned source d9c1 | Launch: `uv run --project lampOS/dev/sim lamp-kit-sim`; per-recipe commands/client/script hashes absent from report | Four tests, Python 3.12 and installed wheel 3.10; Chrome joints 12–13 Hz, 320×240 camera. Seven starters reported, 781-message minute capture/replay, gesture began/over. Superseded for mapped starter outcomes by SIMNEW below. Slow explicitly refuses; newer fixture verifies SDK reaches that refusal. |
| [CLI][CLI] | Python 452c; bridge 665d; Mirror `08f09f9be4`; product build 17414, holder reported | `lm doctor`; `lm ls`; `lm echo light/state --once`; `lm echo room/presence --once`; `lm echo air/state --once`; `lm hz body/joint_states` | First five exit 0; hz exit 142. Lists cut short and presence redacted. No real call/move/model/deploy claim. |
| [PY][PY] / [PUB][PUB] | 111 supplied + 17 independent checks at 452c; CLI publication reproduction at 9078 against native 665d | Publication repro: `python -m lamp --lamp 127.0.0.1:<port> pub invalid//topic '{"n":1}'`; detailed retained logs linked in comments | Older pub returned 0 despite rejection; newer frozen 16a9 changes require fresh receipt. Discovery deadline fixed at 452c. CURRENT later qualifies the 16a9 installed package and supplied library tests; it does not qualify actual app processes or whole workflows. |
| [SLOW][SLOW] | actual bridge `34bb895f26edd47e817e0b05ec089fbad07751af`, actual Python `9078d7453e9e7aa9dceb72ec8dad009ff6f0114f`, private synthetic Unix Tasks | `cargo test --locked --offline -p lamp-bridge`; paired-client executable/command retained at linked local evidence directory, not expanded in comment | 45 pass; repeated full run 150-topic timeout retained, isolated pass. Paired answer 7.64 ms / one prepare+confirm. Narrow host protocol observation only, fresh receipt schema still required. |
| [NATIVE][NATIVE] | bridge 665d, Python f7dca | `cargo +1.96.0 test --offline --locked -q -p lamp-bridge`; reviewer loopback probes | 32 native tests and five smoke groups; memory/slow refusal is negative-control evidence, not successful work. |
| [RUNBOOK][RUNBOOK] | runbook 47478f7 | three shell blocks `bash -n`, Python `ast.parse`, Markdown parser / whitespace checks | Document validation only; no clean laptop, timing, venue or physical walkthrough. |

Recipe unit/loopback evidence is retained without promoting whole recipe workflows: a986 `tests/test_wire_examples.py` has `test_arrival_uses_actual_worker_and_keeps_reading_during_model`, `test_nudge_actual_payloads`, `test_face_dispatch_latency_first_and_repeated`, `test_clap_first_event_and_cooldown`, and `test_slow_actual_client_follows_matching_events_only`; `tests/test_reflexes.py` has `test_sound_real_client_publishes_and_restores_on_timeout`; `tests/test_record_gesture.py` has `test_move_uses_encoder_counts_and_waits_for_body` and `test_record_multiple_topics_and_replay_separate_names`. These exercise actual program functions and request payloads, with synthetic inputs/shortened clocks where stated. The 134-test count is not proof of every recipe's setup, shell command, user interaction, optional edit or physical outcome.

## Settled receipt addendum

- **[CURRENT][CURRENT], now published at d709:** bridge `665d03eba7c1f56762547f51ccd1d15f59ae9824`, freshly installed Python `16a9db483ce3feff3c1ecfb80d54e4b8fe84bfc5`, macOS/Python3.12. `LAMP_BRIDGE_BIN=<built-bridge> python -I -m pytest -q -p no:cacheprovider <python-export>/tests lampOS/dev/tests`: **199 passed in 35.48 s**, no deselections/skips (122 library, 65 verdict, 12 transport). [Complete log][CURRENTLOG] was read. The run began as a local working-tree correction; the later published receipt explicitly binds it to d709. Native memory requires `ServiceError` and **zero producer contacts**, including a valid private producer; malformed-memory shape tests stay in unit fixtures. Successful refusal testing does not turn functional memory/call into PASS.
- At the same native bridge head: `cargo +1.96.0 fmt -p lamp-bridge --check`; `cargo +1.96.0 clippy --offline --locked -q -p lamp-bridge --all-targets -- -D warnings`; `cargo +1.96.0 test --offline --locked -q -p lamp-bridge` (**32 passed**); `cargo +1.96.0 build --offline --locked -q -p lamp-bridge` all pass. Fresh noneditable installation, `python -m pip check`, isolated namespace/type-marker and exact **lm/lampctl → lamp.cli:main** checks pass. Ten workflow shell blocks and whitespace pass. Initial export omitted README and caused three FileNotFound errors; that failed log is retained, then the exact same-head README was included before the complete rerun. Hosted/final integrated suites remain pending.
- **[TUTHOLD][TUTHOLD], historical ccbb defect:** `latest("camera/jpeg")` returns None for native `lamp_kind: event`; a continuously emitting native-kind loopback probe reproduced page 7 failure despite the original 27 tests passing. That fake camera omitted its kind. Those old exact-step fake results are **mismodelled fixture evidence, not qualified PASS for the native event contract**. The old live page-7 hash remains evidence only for its earlier tested combination.
- **[TUTFIX][TUTFIX] / [TUTNEW][TUTNEW], current 10846 correction:** bounded camera stream, three-second timeout, queue size one; camera and microphone fixture channels both advertise event and emit continuously. Corrected fixture against old page was **2 fail / 1 pass**, then corrected page and complete suite **28 pass / 5.86 s**, installed Python16a9. Command: `LAMP_PYTHON_SOURCE=<16a9 source>/lampOS/dev/python python -I -m pytest -q -p no:cacheprovider -o junit_family=xunit1 lampOS/dev/tutorials/tests --junitxml=/tmp/9445-camera-tests.xml`. Silent camera raises Timeout, closes the connection and sends no calls/publications. This producer receipt itself contains no new lamp/browser run.
- **Separate completed persona evidence:** [exact corrected-page run][LIVEPAGE] at 22:19:42, `.venv/bin/python 07-camera-and-mic.py`, exit0 in0.58s, JPEG6119 bytes; mic2,16000Hz,mono,640 PCM bytes. [Readonly verifier command/log][LIVEVERIFY] at 22:20:11 and [metadata receipt][LIVENEW] show pages1/2/7 passing; all three page hashes were independently matched to 10846 Git blobs. Updated page7 hash is `5c06ee15846141606e7b84daedbb544e5b9a19335fa3f628375ccba7f2a73ac7`, JPEG5865 bytes in that verifier run. Page1 observes122 topics/20services, **not a frozen complete service census**. Ledger identifies client836d; bridge/Mirror installed hashes remain unattested. This qualifies only the exact read-only blocks, not browser preparation, full persona completion or final stack.
- **[QUIET][QUIET], historical guide16a9 failure:** exact Markdown first program still waiting at6s on a silent advertised presence topic, one subscription/zero service calls. [Guide836d][GUIDENEW] changes the listener; the later QUIETFIX independently verifies its silence/disconnect paths, superseding the earlier unverified-fix status. [REFREAD][REFREAD] reports an exact-snippet synthetic probe (silent2.143s/one say, flowing5.117s/one say, disconnect0.111s/nonzero/zero say); retain that report without substituting the 199-test16a9 run for verification of836d. Persona FT-5 also reproduced same-version reinstall retaining16a9 and rejecting the new `seconds` argument, followed by a successful fresh-venv flowing run. This is a distinct install/guide-pairing gap.
- **[REFDOC][REFDOC] / [REFCLI][REFCLI]:** frozen577e1c2d concepts/CLI has all17 command examples. Fake captures use actual installed16a9 and existing fake bridge/FakeApps; no process is launched. Real excerpts retain CLI's earlier452c/665d/build17414 provenance and hz exit142. Source/output comparison, all17 parses, shell/Markdown/fence/link checks and exact85-byte deployed fixture are reported. The fake examples qualify only their captured commands, not real deployment, mDNS or browser rendering.

Final focused guide receipt [QUIETFIX][QUIETFIX] at836d: the exact README Python block with that head's client and private fake bridge ends after **2.017s silent / 5.005s flowing / 0.040s disconnected**. Silent/flowing each submit one fake Hello; disconnected raises SystemExit and submits zero. All connections close. Only the target was changed to loopback. Source/program/results are at `/tmp/tests-guide-836/`; the initial incorrect internal-attribute probe and corrected logs are both retained. The historical16a9 quiet hang is resolved for this focused source regression. FT-5 stale pip installation remains separate, and no whole-guide, app helper, device or model approval follows.

## Assigned-head read-only receipt

[READ364][READ364] records the exact tutorial364a programs with **installed client16a9**, through the existing holder endpoint, on2Dec approximately22:3x GMT+7. Command: `/Volumes/LampSSD/tests/9430-current-integration/venv/bin/python -I lampOS/dev/tutorials/verify_readonly.py 127.0.0.1:18765 --report /tmp/9445-current-readonly-364a.json`, cwd the tutorial worktree; exit0. The verifier disables service/publication/move/model methods on module and Lamp APIs.

- Page1:17.845ms,122 topics/20 services/closed, SHA256 `9b8127a07ddd847d0a224641c3dc7510216601e1a9a4adad1febb2da6fc2ce13`.
- Page2:153.897ms,three samples/five joints/latest available, SHA256 `ebd2656b952a6b60c10a60d4c57a6a26dbe6dc97b868870310ff90d0ce90717f`.
- Corrected page7:334.651ms,JPEG6094bytes,mic2/16000Hz/mono/640PCMbytes, SHA256 `5c06ee15846141606e7b84daedbb544e5b9a19335fa3f628375ccba7f2a73ac7`.

All three page hashes were compared with assigned d9c1 source and match. Report SHA256 `4c54cfcab4a121cae3328e4b61cb2ebaae4fd8c0defe6634dab2856af02ac622`. The holder says the endpoint runs the integration bridge; **no independent installed bridge/Mirror hash was attested**. Client16a9 is also not the integration source's836d client. Thus these are exact-program live observations, not whole-stack compatibility, full current inventory, browser or physical-actuation qualification. No new runtime run was made by this matrix audit.

[#9447][APPS] at `a23573c39832c387380d0b6cc26a90d7f77d0ec9` adds `apps/logs {name} → {lines}` (last200 lines) alongside deploy/start/stop/remove/list. The made `apps/<name>/log` event carries stream/line/ts; `channels.rs::add_made` adds dynamic channels, while `MADE_TOPICS` still names only camera/jpeg and think/slow/events. The PR reports host/app tests and lamp availability, but those aggregate statements do not qualify all d9c1 app lifecycle cells. Combined host source gates now pass at [INTHOST][INTHOST] with the Tests9ce fixture overlay; #9438 was excluded from that historical host freeze; its source is included at current 54b9af09 and installed qualification is pending.

## Combined host receipt and content equivalence

Current 54b9af09 differs from original 94a165c in 48 paths, including this ledger (47 other paths), tutorials, recipe/runbook/CLI prose and #9438 lifecycle, setup, update, cloud and unit files. `git diff --name-only 94a165c 54b9af09 -- lampOS/dev/bridge lampOS/dev/python lampOS/dev/reference lampOS/dev/mirror lampOS/dev/sim lampOS/crates/bus lampOS/crates/msgs lampOS/Cargo.lock lampOS/Cargo.toml` is empty. This preserves those component source identities, not full-stack qualification. The earlier combined results below remain historical. Revised tutorials have their own 28-test and exact-yaw receipts; revised recipes and lifecycle require their own validation. The reference introduction is unchanged and its `import lampos` failure remains in RG15.

Publication head `bb7f7a7fb5393496fc4e02b83b05387ef69998b7` differs from native source freeze94a165c **only in `lampOS/dev/tests/COVERAGE.md`**, verified with `git diff --name-only`. The host-tested source at that earlier publication remains 94a165c; bb7f7 is not a new runtime or installed-release receipt. The current source inventory is 54b9af09.

The lead advanced the assigned head from d9c1 to
`94a165c06a8f4508afa527e187be0ccb4d205e8b` at22:35 by merging Tests9ce.
The full Git diff contains exactly the three tested overlay files: workflow,
conformance README and native fixture. Each is byte-identical to the tested
Tests9ce file; every other source is unchanged. Therefore the host results
below apply by exact content equivalence to94a165c. No additional execution or
new hosted/device result is claimed. That earlier host qualification remains
attached to 94a165c; current source links use 54b9af09 and older receipt
identities remain unchanged.


[INTHOST][INTHOST] records source `d9c1e755c636807026bc4954c663d00de9b9a461`,
freshly installed Python from that export, and Tests overlay
`9ce414aa9f16d03860cd0f1455e27dc0a11fe5d3`. Source export and logs are under
`/Volumes/LampSSD/tests/9418-integration-d9c1/` on Mac2. This is the earlier tested host
combination, not byte-identical unmodified d9c1: its old conformance fixture
needed the private apps-store and three-status adaptations. Both initial
failures are retained in the receipt; no production code was changed.

- Native `cargo +1.96.0 fmt -p lamp-bridge --check`, strict
  `clippy --offline --locked -q -p lamp-bridge --all-targets -- -D warnings`,
  `test --offline --locked -q -p lamp-bridge` and `build --offline --locked -q
  -p lamp-bridge`: PASS; **55 tests** (33 unit,2 CLI,20 integration).
- Installed-wheel `python -I -m pytest -q -p no:cacheprovider` with the exported
  `dev/python/tests`: **125pass/25.16s**. The same command with
  `LAMP_PYTHON_SOURCE=<export>/dev/python` and `dev/examples/tests`:
  **134pass+59subtests/10.66s**; `dev/tutorials/tests` plus
  `-o junit_family=xunit1`: **28pass/5.72s**.
- Tests9ce `dev/tests`, with `LAMP_BRIDGE_BIN` set to that newly built bridge:
  **77pass/14.17s**, no skips/deselection. `pip check`, isolated package/entry-point
  ownership, workflow shell syntax and whitespace pass.
- The native app suite exercises all six apps services in a private temp store.
  `a_deployed_program_runs_publishes_and_logs` exercises deploy/start/stop/remove/logs
  and dynamic stdout log events with a synthetic library; it never calls apps/list.
  Other suite tests call apps/list through `app_state` and invalid-deploy checks.
  `a_deployed_program_with_the_real_lamp_library_publishes`
  separately checks the embedded real library. These justify only scoped host
  protocol cells, not on-lamp imports/process supervision or whole CLI flows.
- The current conformance runner deliberately fails all six extra apps services
  as uncovered; the native app tests do not turn its full device verdict green.
  Closed memory remains unavailable. No new real-lamp actuation/deployment here.

The installed Python `test_deploy.py` additionally executes connection deploy/list/logs/start/stop/remove, module deploy/list, and the six CLI app commands against FakeApps. Only those explicit synthetic call/output cells are promoted below; remaining module wrappers and actual on-lamp behavior remain gaps.

## Receipt gaps

A FAIL linked here records the audit finding that **no qualifying execution receipt for that exact cell was found in the cited frozen sources and records**. The row's source link identifies the concrete action to run. It does not assert the feature is broken. Preserve prior successes/failures at their recorded heads; add a new receipt instead of rewriting history.

Current gaps: hosted/signed-release integration beyond the completed d9c1 host suites plus Tests9ce fixture overlay; native closed-memory fixture and exact lm/lampctl package ownership are now verified at CURRENT; archived exact per-recipe sim argv/logs (SIMNEW now identifies script/client heads and individual outcomes); remaining browser guide/tutorial preparation and physical checks; complete physical recipe runs and final-stack showcase qualification (the completed team report is now recorded in the later batch); clean macOS and Linux walkthroughs; actual fast provider and slow progress callbacks (slow completion now observed); developer-mode install/upgrade/Off/reset; full installed apps lifecycle including backlog UX, restart/import/supervision variants and final-stack qualification beyond the scoped ROS receipts; fresh full topic/service census and showcase programs. Mirror/camera/product review findings are linked, not silently waived by host totals. No new device, SSH, browser, deployment, post, commit or push was performed for this document.

A new receipt must contain:

```json
{
  "schema": "lamp-kit-coverage/1",
  "row_ids": ["T01.3"],
  "environment": "fake-bridge | sim | real-lamp",
  "source_heads": {"guide": "full SHA", "client": "full SHA", "bridge": "full SHA", "mirror": "full SHA", "producer": "full SHA"},
  "installed_heads": {"client": "attested SHA or explicitly unknown", "lamp_build": "build and manifest/hash", "bridge": "binary sha256 and source", "mirror": "asset hash/source", "sim": "wheel/source if used"},
  "command": "exact argv, environment overrides, cwd and entry point; no credentials",
  "time": "timestamp with timezone",
  "outcome": {"status": "PASS | FAIL", "reason": "not-run | reproduced-failure | observed-success", "exit_code": 0, "observations": "bounded metadata and separate physical observation"},
  "evidence_url": "immutable artifact/comment link and checksum",
  "limits": ["unrun options, omitted steps, synthetic producers, unknown identities"]
}
```

The schema is the requirement for new promotion receipts. Historical rows whose comments lack an exact expanded command or independently attested install remain labelled observations, not final acceptance. No secrets, room images/audio, personal payloads or free-text model output need be retained.

## Matrix

Each item links to its frozen source. The cell text is the acceptance scope; all omitted variants remain gaps. Scoped PASS observations below are **not** final-stack PASS counts.

### Persona receipt

Historical read through22:21: no persona `REPORT.md` was present then. The completed first-timer and ROS reports are reconciled in the dated batch below; the team report was still absent at that historical read; its later completed report appears below. Historical observations below retain their original source boundaries. Local evidence paths below are exact Mac 2 receipts awaiting durable publication, not portable GitHub artifacts. Keep their FAIL observations and provenance limitation visible.

- [BUGS.md](/Users/autonomous/lamp-tools/lamp-sdk/e2e/BUGS.md), first-timer FT-1 at 22:09, confirmed by [S7-links.txt][FTLINK] timestamp 22:10:08 +0700: tutorials, examples, concepts, CLI and library reference all returned 404 on floating `first/kit-python`. No source hash is supplied in this receipt. This reproduces the navigation failure; it does not prove any individual producer's content is absent on its own branch.
- FT-2: `lm call body/mood '{"gesture": "nod"}'` at 22:03:15/22:03:56 and `lm move '[[0,0,0,0,0],[12,0,0,0,0],[0,0,0,0,0]]' --step-ms 750` at 22:08:27 returned `sent: true`. [Nod feedback][FTNOD]: 114 joint messages / no pitch change / zero body/gesture messages. [Move feedback][FTMOVE]: 89 messages, about 9 degrees shoulder/elbow change, no intended 12-degree pitch change, zero body/gesture messages. This is a reproduced feedback discrepancy, not independent physical observation; exact installed heads are still missing. The later standing-nod feedback supersedes this G2c failure for that narrow observation; G5c pitch failure persists in the standing rerun.
- FT-3 reports confusing Mirror versus joint-state units/zero points; preserve as an open interpretation gap, not proof of a physical sign fault. No screenshot or room recording was opened/copied for this audit. Later FT-3 explains the zero-point difference through body/limits; the explanation gap remains, not a demonstrated sign fault. FT-4 records a116.2MB ZIP/46s install; FT-5 records stale same-version reinstall; FT-6 records the old camera event failure and corrected exact-page rerun; FT-2 update records a delayed dropped gesture and suggests night-sleep as a cause (inference, not proven physical failure); FT-7 records the page4 Mirror row showing nothing after publication. Completed facts are used individually below; pending personas earn no aggregate PASS.

[SIMNEW][SIMNEW] supersedes the earlier aggregate sim report for the mapped outcomes: simulator `5dd532d9facd0a0ecbb3fe772ba404176c6f5fdb`; preview `6a63940f35a79e83a5bd3c13c4d2efa3c6309019` includes Python/guide 452c, Mirror 08f09f9be and examples a986. It identifies all seven successful scripts by behavior and the failing slow-aloud script, so card 8 replay can now be mapped; card 7 slow remains FAIL. Conformance command: `python lampOS/dev/tests/conformance.py localhost --live-topic body/joint_states --live-topic camera/jpeg --report sim-run.json`. It observed 40 joint messages / 15 JPEGs in 3 seconds, fresh nonce roundtrip, successful say/mood/gaze/fast fixtures, ten unsupported service failures and overall exit 1. Fresh default-port guide launch and exact nod command also ran. Individual recipe argv/exit/log artifacts remain absent from the comment; these scoped reported successes are not final promotion receipts or real-model/physical success.


### Persona batch 2026-12-02

Completed [first-timer report][FTREPORT] (22:00–22:40) and [ROS developer report][RDREPORT] (22:00–22:43) are present, saved by the coordinator from the agents' final messages. [BUGS][BUGS] is reconciled through its22:40 cross-reference. At that batch, `e2e/team/REPORT.md` was absent and remained **pending**; partial team files are not a completed report. This batch ends here and does not wait for future reports. Neither **28 of36** nor **130 of147** is imported into this matrix: only the exact observed action named in each cell is counted.

Provenance: first-timer used Python16a9 then fresh836d, tutorial364a-matching scripts, cookbook a986/pinned9078 and integration d9c1 navigation; ROS reports client16a9, bridge22:07 then0eac4590… from22:20:41, Mirror08f09f9be4 then707a2a1cf1. These are report identities, not independently hashed installed binaries. Both use a loopback tunnel instead of mDNS/direct venue setup. Existing host results at 94a165c remain separate from the newer 54b9af09 inventory. Local receipt links require Mac2 access and durable publication is still pending. No room images/audio, location or model answer text were copied; this audit read selected text receipts and source scripts only, and ran no device actions.

- **Motion:** FT-10 and RD-12 are one pitch-motion defect. First-timer's standing nod has151 joint samples, shoulder11.07°/elbow16.70° and began→over3.08s. ROS independently reports telemetry and Mirror following nod/yaw; its5° yaw command produces4.04° yaw after a roughly50° unfold. This is telemetry/UI evidence, not a human physical attestation. Guide +12° and tutorial6 +5° pitch still produce began/over with no commanded or measured pitch change; cookbook4 yaw moves4.75° but pitch frames do nothing. Earlier FT-2 sleep/fold/drop and FT-8 delayed-drop timeout stay historical failures. The lead's22:39 night-sleep-off/stand100 statement is readiness context, **not physical proof** or a new rerun. A later fold is recorded in the reports.
- **Slow:** the real long task exits0 in **168.162s**, with a nonempty final answer. Only completion earns S-think/slow PASS. Its event stream has queued/starting/working/finished and **no step field**; the library callback probe has an empty steps list. G5b, C-slow, L-lamp.think_slow and B-think/slow/events remain FAIL for progress. The exact tutorial9 and slow-aloud recipe have not been run live by the first-timer; generic task completion does not qualify them. Fast still reports a missing socket.
- **CLI:** FT-9 duplicates **RD-5(b)** (hidden macOS send error); count once. RD-5(a), absent service advertisement, is separate. `find --seconds 4 --json` exits1 in **0.193s** while the send probe returns errno65. `echo --timeout25` on a not-yet-advertised topic exits1 in **2.786s**. Default `lm logs` misses startup backlog; direct `apps/logs` returns it. Follow/seconds log streaming succeeds separately. Plain `call` truncates a tool list. These failures are not overridden by the broad persona PASS summaries.
- **Navigation and task scope:** INT-links resolves tutorial/cookbook/reference directories and concepts/CLI/runbook pages on d9c1. G7a/G7b/G7e record navigation only; G7c/G7d and reference reading cells do not become PASS merely from HTTP200. `reference/` exists. Saved tutorial03,04,06 programs each byte-match364a's Python block; tutorial06 SHA256 is `003b979f929fe3ea4a698171c04554f12a2d606107b02b5ffe2787a379344209`. Those historical T06 executions qualify dispatch/output only and reproduce no-motion; the newer yaw program has separate evidence below. Sim feedback is distinct from real-lamp results and does not prove the omitted Mirror task checks.
- **Apps and recipes:** selected ROS CLI/module/service receipts prove a heartbeat deploy/list/future logs/stop/restart/remove sequence, not the separately unqualified #9438 developer-mode lifecycle or every app variant. Class-method rows remain unpromoted by module-helper results. First-timer record/replay proves810 payloads over60s and replay topic visibility; no raw payload file was copied. Sound/light restoration is partial evidence; speech-driven brightening remains unverified. Full eight-recipe physical coverage is still absent.

The SHA256 inventory below pins the report/source bytes and selected supporting receipts used for this batch. Hashes identify the read files; they do not attest the running lamp. Current source links use 54b9af09; historical receipt heads retain their own identities.

| Report or source | SHA256 |
|---|---|
| [first-timer/REPORT.md](/Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/REPORT.md) | `1dba69a7a5ec68f6f29be9f87622c94337ec5a05d07779baba5e5cf1f9feaa02` |
| [ros-dev/REPORT.md](/Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/REPORT.md) | `c5a7563941c781633fd184cf6a0af7ea9f8ab597b39e55c700d6075ead51c144` |
| [BUGS.md](/Users/autonomous/lamp-tools/lamp-sdk/e2e/BUGS.md) | `bba513e1003c759674be79eafb5be65f463dcada2b9544873155869b88283a53` |
| [first-timer/tut/03-services.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/tut/03-services.py) | `b4ed6bc336c231556011915a370f0981df3aea22098599462eca3457ae065fbc` |
| [first-timer/tut/04-publish.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/tut/04-publish.py) | `4bfdc961928ba3fc7a2ef2992b9ea38d46917a16c69bc06de1ab237b131be724` |
| [first-timer/tut/06-move.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/tut/06-move.py) | `003b979f929fe3ea4a698171c04554f12a2d606107b02b5ffe2787a379344209` |
| [ros-dev/tools/lib_apps.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/tools/lib_apps.py) | `6f34bf823dd8d102d4d8e930baa0176ab55ba3773c8a008496c6a08b5376aa82` |
| [ros-dev/tools/lib_think.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/tools/lib_think.py) | `0e61ceea62bf97c6f05f7b0ec3cdbb5950baaa8b6b03d1043f11e1c3ab4c12ca` |
| tutorial364a [`03-services.md`](https://github.com/autonomous-ai/lampOS/blob/364a14510cfb6c505b17c3946212fa6d23726a29/lampOS/dev/tutorials/03-services.md) | `3ae6f4469c04711a451f308123b8f727fd307bd8e8a8cc13e4de0bc8b82915c4` |
| tutorial364a [`04-publish.md`](https://github.com/autonomous-ai/lampOS/blob/364a14510cfb6c505b17c3946212fa6d23726a29/lampOS/dev/tutorials/04-publish.md) | `25a8a31bee6c11cf600efe8923ff1740e61c57eca1e4ccede6b954a45f766a00` |
| tutorial364a [`06-move.md`](https://github.com/autonomous-ai/lampOS/blob/364a14510cfb6c505b17c3946212fa6d23726a29/lampOS/dev/tutorials/06-move.md) | `e89153cf1d26f535c690ec37e0414acd5ff45db108aa54ee105f3d2832a9f583` |

| Selected receipt (relative to e2e/) | SHA256 |
|---|---|
| [ros-dev/evidence/find-seconds-json.txt][PB01] | `7e1d4b2c61c046443cd255f988a2f962cdceb0a07c7ab6eb0dd71e652b099e2b` |
| [ros-dev/evidence/find-sendto-probe.txt][PB02] | `fd8eb4ae9ab8b1d3a4818371ff06d11ca1ebacf319ad71b1aa12504d9e38c820` |
| [first-timer/evidence/R3-standing-first-nod.txt][PB03] | `da8e57f193e7c3e4d35f3f3e32c890df705602b1af4f5b6ad8d61e99e02b3367` |
| [first-timer/evidence/R3-standing-first-nod-joints.txt][PB04] | `808227ddcd19325ff7f993b6f63ed82e86de9f59c7258e4c1be104ceae10d853` |
| [first-timer/evidence/S2c-lm-doctor.txt][PB05] | `4aebb86ef2b05438299758097630bb866ab4ca4d10e97a6bff90ce4d8c378196` |
| [first-timer/evidence/S3a-lm-mirror.txt][PB06] | `472d880048619f16a13714ee2c9d02a5a66c41bc6747ba44671a01b9ff44e468` |
| [ros-dev/evidence/mirror-read-console.txt][PB07] | `dd57b8005d14f3c812a4000a69aa0e8d222692d1b3ea6f26c0de37e1dfaab334` |
| [ros-dev/evidence/mirror-publish-console.txt][PB08] | `de5a83bd489747613b284b2a59ef6c6c585fff997e1259ca35e327e0778cddd6` |
| [first-timer/evidence/S3b-lm-ls-services.txt][PB09] | `00815f85e2afd5fcd0d930d248b83bf73a366de4e7d5e1a9b0bffef3cadfe186` |
| [first-timer/evidence/S3d-lm-hz-joints.txt][PB10] | `1ce9b498cea2fd040f2d2a87792efb6836b50d90e05a6be1568c01953ad0e403` |
| [ros-dev/evidence/w10-slow-steps.txt][PB11] | `63843b47ba5eed3bfb266475743c9e0c0819230ea2e53d8a25064dcf0ea6f736` |
| [ros-dev/evidence/w09-events-during.txt][PB12] | `c53877989e50e6bf78e7928af41c5a307e75ebc0c9b06414313302a26c8bcacd` |
| [first-timer/evidence/R4-standing-lm-move.txt][PB13] | `6870e4bad8def4c71f25ae6d53fed87344d9e1670ca2c45956a9900292a2b9d3` |
| [first-timer/evidence/R4-standing-lm-move-joints.txt][PB14] | `994eb2be4c7a928174f771d6c1cc44744129f82ce88bd4142fa4aec282c8b9a3` |
| [first-timer/evidence/S6d-sim-voice-heard.txt][PB15] | `1ba4b1214585a49c381dc6e1f1d91f7eec8cfa94d5849ec31e6dc047447ba52d` |
| [first-timer/evidence/INT-links.txt][PB16] | `24112ac60853812894138dd2ca283c13c9ce1231d9f3ecd820f9429cc7e476ee` |
| [first-timer/evidence/T01-1-mirror.txt][PB17] | `8a92ea2a80c34ba056ec530bf4ab3e5657a349f4b162663320edf9f4cfcd50bf` |
| [first-timer/evidence/T01-2-install.txt][PB18] | `7c88c736b8cb05d3706e166c4492092b20b465275ea7bbe2eb57fcfebffd8665` |
| [first-timer/evidence/T03-services.txt][PB19] | `053197bfc97dda58a64ce0f3565d972636e7b3e4187a0d9d98e7c30278c10988` |
| [first-timer/evidence/T04-publish.txt][PB20] | `f2e60a4e6ff4685c9f3a32684859f1667846450ef58bac3274112052cdf195cc` |
| [first-timer/evidence/R5-standing-tutorial-06.txt][PB21] | `cb73366b78488182f4786f413806cd50e8053942c1b39971faba419ec3eb79ce` |
| [first-timer/evidence/R5-standing-tutorial-06-joints.txt][PB22] | `d4c98d14eaa636c752ccdcf7e8355244890ef69361b75be7f038b03e9687f345` |
| [first-timer/evidence/S6g-sim-tutorial-06.txt][PB23] | `b7248850cdcaff8ba7982208fc0172d2f114594ccbc4c92c53e1c793eec7455e` |
| [first-timer/evidence/S6g-sim-t06-joints.txt][PB24] | `c0f6f1689ddc003fb1ad1e0c2232b3194c35d76603aa21305e681c9f39506160` |
| [first-timer/evidence/R6-standing-new-gesture.txt][PB25] | `45ee276a269ef3fd9d7475b3764ef96b47556bc8fad254e1dcb5c4bd4ae361bc` |
| [first-timer/evidence/R6-standing-new-gesture-joints.txt][PB26] | `6cebd0f1af6168f8d3273285258696078a12ab6a86a28211c5ca4417602e0f19` |
| [first-timer/evidence/C4-new-gesture.txt][PB27] | `60526179e9144fff2cd4b0c4cd958bae9ed0092678d868b66c314cea3864d566` |
| [first-timer/evidence/C5-sound-light.txt][PB28] | `00b5e196cd116395b108d2fa9698be9c0e9cee5dc15010f16465328e0db548c2` |
| [first-timer/evidence/C5-light.txt][PB29] | `4819f475525f2b7a61c6a04590577f7794c7bc162b94ee050496a315ad26202b` |
| [first-timer/evidence/C8a-record.txt][PB30] | `78f548da0df12bc015c691ab969aaee0f7ebd4b4855f7d93a4ee5bef7a60ca79` |
| [first-timer/evidence/C8b-replay.txt][PB31] | `fc6356cfd9846e0e4abf51de55fa41fc915b93ffd9453411cd1cc8ec3c7817e5` |
| [first-timer/evidence/C8c-replay-watch.txt][PB32] | `eed08259ed9d2a531f00c0de398b85fe6b326e32190e652ac0c2e8b27a807182` |
| [first-timer/evidence/C8d-mirror-replay.txt][PB33] | `120cab23369bea15ef72d13ab52e127d8b5fb0934c8801dc38184839d0b192ec` |
| [ros-dev/evidence/p16-echo-sees-mirror.txt][PB34] | `012f0e742868503ad3cfed9f65fe688ded96f070f3acb49273a4676791cebeb4` |
| [ros-dev/evidence/p12-pub.txt][PB35] | `c260cb651ac5779ea4e7b304da2b4391a98c5a7c58df4823123bb0e932d94e4c` |
| [ros-dev/evidence/p11-echo-sees-pub.txt][PB36] | `ad98cfdfb3c05e103515cc4afa75c36b8a6c2e43d0226f3a2213671a5e39aaea` |
| [ros-dev/evidence/s01-actions-tools.txt][PB37] | `267ec3ea2e6dca670fea14b553b1a0f7e70d46f6f359a70066bf168b8b809575` |
| [ros-dev/evidence/f10-fast-plain.txt][PB38] | `ea8c6457182e1e209b9710e87588c474771462e8b042b4a2208ff00f30a61be5` |
| [ros-dev/evidence/b23-move-yaw.txt][PB39] | `c4e8357e45c5a7de164ea0ecdc0a3230b7498805570f54b335a113a7542a1446` |
| [ros-dev/evidence/b21-body-watch-yaw.txt][PB40] | `290bdafaaed8284fd17f30ad90ba7dd3bd48c5c10a8316112dc599d5fb94737c` |
| [ros-dev/evidence/b22-mirror-watch-yaw-console.txt][PB41] | `72abf526528df86bfe46b6d4c992248758de9ded2ccb4e8e5620c59011c89b25` |
| [ros-dev/evidence/dA02-deploy.txt][PB42] | `069341218b45536a6684e03b15f4c4c79edd5e20687090daa37fd7eef2e8bd18` |
| [ros-dev/evidence/dA06-logs-follow.txt][PB43] | `8664e53c0ac63b97df655405f3f36ec1eec6edf300b1db37127ee7049e5ec437` |
| [ros-dev/evidence/dA03-apps.txt][PB44] | `f7bd93392a022239e4ddac31dfaa99313ee14d89825dac3f0b27c607ed39e412` |
| [ros-dev/evidence/dA14-start.txt][PB45] | `f17ee5904d0e0b3d5876f6811c1d8dd4cecadf91593799dc241f7d57f24a6ebb` |
| [ros-dev/evidence/dA15-logs-after-start.txt][PB46] | `1dda0e079793b049a7b4077806baafbb2989bdcf2a5540005dee42d0485084e6` |
| [ros-dev/evidence/dA11-stop.txt][PB47] | `87ed92ed320a9486f9f74a9e76abac96671402c7baafc4d6324ecd786680515a` |
| [ros-dev/evidence/dA12-apps-stopped.txt][PB48] | `75e70377b00f1fa25811d783dce5880d26b303ab60be29725e0cd4ffea471af4` |
| [ros-dev/evidence/dA18-rm.txt][PB49] | `b0602d8c42c3eee6d7bd4f2490fef3902667574ad615c7fc84a9b8ab0074a492` |
| [ros-dev/evidence/dA19-apps-after-rm.txt][PB50] | `525d8f42885299c2e565d1d03112632f0dbf279ba66b151e35a6a685167cd7d8` |
| [ros-dev/evidence/dA05-logs-default.txt][PB51] | `b2b80ac51200f8294f2071c1a31d0328c00bbc04825bafefcbd79f3566735d9c` |
| [ros-dev/evidence/dA10-call-apps-logs.txt][PB52] | `b2d537073d3e274ef460734137bbf7a3c5dfaff71fbd0ea037a5589bedb095c9` |
| [ros-dev/evidence/dA07-logs-json.txt][PB53] | `06f51dbad00f1ad88c6627cce47f451c5d645dea040836c6f857f3a35ff16384` |
| [ros-dev/evidence/t03-library-think.txt][PB54] | `a09cfd8b7c9b1b7253f1f0ea92703db760ae69d28e478dbccc9f71eb74bb7443` |
| [ros-dev/evidence/dB19-library.txt][PB55] | `c47accbc9399c589574d96dd366091a07717c1a9f69c303a17d07f55902f8fb2` |
| [ros-dev/evidence/b05-gaze-face.txt][PB56] | `d9b6f39af4aa2c75899027fb6477eb1e00edde3d7acd1467a9bc506d964017f5` |
| [ros-dev/evidence/b06-gaze-none.txt][PB57] | `a5fc6790b21a6d35b61cdb57efe91f73910763e64385f8c0663700ce2caf373c` |
| [ros-dev/evidence/b01-body-watch.txt][PB58] | `4760ff0858b6662987a3a604bce9f46888ca8ff9e9f0c1060284fdb2beb1e8ac` |
| [ros-dev/evidence/s05-memory-refused.txt][PB59] | `035ba9a4a96653674e40833ae805f377cdbfbd7fe4ecd8aebb8f2ad7a6002dc6` |
| [first-timer/evidence/H1-runbook-read-one-value.txt][PB60] | `0bb4c6b57b5f466db524532d28443b6b1c272dc3a9857486bb34a990427ffcbc` |

### Later arrivals — partial TEAM notes and simulator correction

The shared BUGS.md changed during verification: its earlier through-22:40 hash was `484b0774a399ad690c41edd644aea4ef5b3bcae7ba5977d9d6309c221747a635`. The table above now pins the read version containing TEAM notes through 22:55. These were partial evidence while team/REPORT.md was absent; the later completed report is recorded below. No team program receives an aggregate PASS.

- TEAM-1 reports timed light claims working on the real lamp by borrowing an expression-state boot-clock stamp; the kit lacks a documented relative-duration helper. This is a reported discovery/API gap, not a promise that a `glow` API exists.
- TEAM-2 reports Task news speaking a kit task's result in addition to the program's own speech. Its 22:55 update reports the same task announced twice. This interference remains an open showcase/slow-integration finding; final task completion does not demonstrate exclusive or timely speech delivery.
- TEAM-3 extends FT-8/RD-12: a nod drops without a reason, then a later nod plays; downward pitch moves while upward pitch does not. Do not count these as new independent defects or infer a fix to the earlier pitch failure.
- TEAM-4 finds stale `think/slow` documentation in the generated service reference (old not-written status and incomplete response). TEAM-5 reports missing simulated topics/apps/light-request behavior and unsupported gesture names mapped to a nod. TEAM-6 reports the older Intel-Mac MuJoCo install failure and a working integrated pin. TEAM-7 reports a simulated publication refusal followed by a misleading sent/exit0. These remain attributed reports with their local evidence paths in [BUGS][BUGS]; no raw audio, image, location or generated answer is copied here.

Separately, [Builder 2's simulator receipt][SIMFT10] at `9c0c23d5441afe3e2bcae5565daad56362951073` reports the standing-build17414 pitch replay now matches the real failure: 157 simulated samples, zero pitch position/command span (all five joints zero), despite sent/began/over, versus the previous simulator's 11.37° pitch movement. It reports 18 tests on Python 3.10 and 3.12 plus Ruff. This later simulator head is **not** the unchanged sim at source54b9af09. It qualifies the reported replay only; older sim successes are not transferred to it, and this audit did not rerun it.

### 3 December RC2 real Mirror, read-only browser

[MIRRORRC2][MIRRORRC2] records one headless Chromium158/Playwright1.65.1 tab,
04:54:13.296–04:55:32.458 GMT+7, via the held localhost tunnel. Before/after
bridge984ca4e500/client0.1.32 agrees; all four served Mirror assets byte-match
RC2 dist. Browser/context closed well before05:20. HTTP GET and WebSocket
subscribe/unsubscribe only; no lock needed for read-only use, no Call/Publish,
Listen, actuator, injection, SSH or setting changes. No screenshots, camera
frames, audio, caption transcripts, HAR or tracing saved.

Page/model load606ms;813 joint messages match model target conversion exactly,
and650 drawn-pose samples follow natural posture changes (max instantaneous
smoothing difference2.142degrees).63 ring/chip observations match light/drawn.
The exact eight-topic baseline, camera close unsubscribe, ears/level row open/
close subscribe/unsubscribe and shared joint-subscription retention all pass.
The caption subscriptions exist and65 voice-state updates match, but no heard/
said event arrives: actual caption rendering remains unobserved, not a pass.

One30s window per state measures15.163KiB/s camera open and4.962KiB/s closed,
versus #9490's fake estimates14.9/4.0. Camera contributes10.344KiB/s open and
zero messages/bytes closed; data-frames counter6→56 then stays56 (received count
copied on image load, not a count of separately decoded images). Incoming
WebSocket payload boundary includes the13-byte protocol message header, excludes
HTTP/assets and transport/tunnel framing. No worst-case or venue-capacity claim.

Exactly8 real-cell descriptions change; no verdict/source/host/sim change.
Current browser checks replace historical attribution only within their scope.
G3b hand tilt stays NR; G3a's historical direct-name CLI failure remains RF
because the current browser-only tunnel check does not retest it. No simulated
caption, physical movement, acoustic, Call/Publish or mic-playback qualification.
The blanket step-WAIT wording above is narrowed to remainingG5b per review.

### 3 December exact tutorial RC3 batch

[TUTRC34][TUTRC34] records exact tutorial be1a00ad28 programs on bridge
147f2417c3 with the fresh GitHub0.1.34 wheel,07:06:33.265–07:07:53.174 GMT+7.
The bridge's built-in library note is0.1.33; the laptop's independently verified
client is0.1.34, release source 27b9bbe718. The lead explicitly authorized that
client while documented 0.1.35 was pending. No 0.1.35 or signed/product-binary
qualification is implied. Before/after/between-lesson identity checks agree;
all connections and the owned lock were released. Two earlier acquisitions
stopped at the holder's install lock before any tutorial or observer.

All nine exact Python programs pass their own checks. Lesson 04's fresh nonce
reads back in 76.908 ms and08 returns fast text in 1176.257 ms; the prior RC2
failures do not reproduce in this single run. Lesson 09's90 s deadline returns
one actual Step and Final in 3004.481 ms.31 host tutorial tests also pass with
installed 0.1.34/matching release fixtures; historical source receipts remain.

Lesson 05 now observes the real topic's empty-to-occupied condition without
injection and requests one nod after 52.055 s. No human leave/return was staged
or independently observed. Critically, that nod begins and then drops during
lesson 06: the runner advances only 0.2 s after raw delivery, overlapping the
pending motion; the body gives no reason. T05.2 gains scoped delivery PASS,
but T05.3 becomes RF for the incomplete nod. Do not call this nine complete
human lessons or a successful physical reflex. No dropped motion was retried.

Lesson 03's nod has 3079.832 ms began/over. Lesson 06 reports2000.820 ms began/over;
66 joint samples span1.494141 degrees yaw, not proof of reaching requested3 degrees.
76 light/drawn messages remain orange/level2/on; no light-change test. One
known Hello voice/line matches the request, an earlier ambient reply is not
attributed, and no voice/said or human acoustic check exists. No task-news line
appears during09/its 10 s tail; that does not qualify #9461 or prove silence.
No new browser, human arrival, physical-clearance, app-switch or CLI/weather
checks. No camera/PCM/heard transcripts or generated answer/step text saved.

Exactly25 real-cell descriptions change; source/host/sim columns are unchanged.
Transitions: 6 RF→PASS, 2 NR→PASS, 1 NR→RF; all other verdicts unchanged. Earlier failures remain in their archived receipts. G5b remains WAIT.

### 3 December exact tutorial RC2 batch

[TUTRC32][TUTRC32] records the nine unchanged Python blocks at tutorial
`d376bd6c603eead79f155bec6f736379390edcb3`, run04:38:27.848–04:39:51.875 GMT+7
under the shared lock on holder-reassigned RC2. Before/after version agrees on
bridge984ca4e500/client0.1.32; all eight fresh lamp-shelf installed Python files
match that integration. Installed bridge binary/product identity remains unattested.
The earlier RC1 preflight stopped before lock/action when the holder changed
versions; it is not a device pass. Own lock/connections were released after84.029s.

Six programs complete their intended result (01/02/03/06/07/09);05 exits its
60-second window without a transition, so its exercise remains NR.04 times out
without readback output and08 still reports no such fast socket. No retries,
injected presence, extra wake, deployment, SSH or product-setting changes.
The lead independently reports1/19 failures and identifies a bridge ordering/
advertisement race (message marwxwrb,04:43); Tests did not inspect those raw logs.
Record04 as an intermittent bridge FAIL; no tutorial workaround or RC3 pass.
Exact program/page hashes, observer timestamps, source hashes and retained
probe are archived; five archive hashes are in manifest.json. Captured exceptions
leave wrapper exit0, so per-row status/output rather than process exit qualifies
operations. No camera/PCM/heard transcripts or model answer/step text is archived.

Lesson6's exact wait=True result closes its current program-run gap:
2063.035ms program/cleanup; began→over2024.523ms on host receive timestamps.
Its69 joint samples over the program plus3s tail span2.637degrees yaw; that
broader window and body events are not independent physical motion proof.
The lesson3 nod arrives during later lessons,3077.707ms began→over; an unrelated
called gesture during05 is not attributed to the reflex.84 light/drawn receipts
remain orange/level2/on; no light-change test. One voice/line matches requested
Hello; no voice/said event or human acoustic observation. Browser access failed,
so previous Mirror receipts remain historical and current visual steps are open.

Exactly25 real-cell descriptions change; source/host/sim columns remain identical.
T04.2/.3 demote PASS→RF. T09.3, L-lamp.think_slow and B-think/slow/events gain
scoped WAIT→PASS for one actual step plus final. The bridge row explicitly
identifies callback evidence inferred from the installed helper contract, not
an independent raw-wire capture. G5b remains WAIT for the separate CLI/weather
workflow. Earlier0.1.20 no-step and RC1 results remain in their historical sections.
All natural-person and physical-clearance gaps remain NR.

Separately,31 host tutorial tests pass/6.63s with #9493's freshly installed
95e769fbcbe client0.1.32. Lesson6 already waits; lessons3/5 retain raw-service
sent replies. No tutorial program was changed for this API check or device run.

### 3 December Mac3 laptop RC1 report

[LAPTOPRC1][LAPTOPRC1] archives the supplied tester summary with five lamp-IP
occurrences on three lines replaced by `<the lamp's IP>`; all other bytes are
unchanged. Redacted archive SHA256
`637530e1bd873572ffc6a570a280afcdbd0fee63ac94f4671676e1631946015f`. It reports start-guide source a2b058ec15,
client0.1.28 installed in a fresh Python3.12.16 venv, and an actuation window
03:25:01–03:32:34. Raw commands/output/observer logs and the two program sources
remain under `/Users/macstudio/harnesses/kit-laptop-test-2/round2/`; they were
not independently inspected here. The report does not independently attest the
installed bridge binary or product build. No deployed-app operations occurred.

Transport scope matters: direct hostname Python/pip/lm requests fail in the
launchd→tmux session because its Local Network permission cannot be granted via
the documented GUI app step. The tester then installs/runs through a localhost
relay, which is stopped at the end. This is not an all-direct-LAN qualification.
Named find/doctor now explain errno65 better; mirror still refuses before opening
and lacks that fix text. A mocked reach check only verifies IP-format output.
The Local Network recovery stays NR; observed direct-name command errors stay
RF, explicitly environment-dependent rather than kit regression claims. Earlier
tunnel successes remain historical. The bare find exit1 is now documented.

Later yaw guide/CLI moves and repeated new_gesture runs pass within their reported
scope; this does not repair or retest the earlier pitch-only recipe. The lesson6
2.0s began/over report predates the new wait=True tutorial61068e6b61. G3b/T06.1
physical preparation gaps are not inferred closed. Tutorial8/fast still lack a
socket; folded gaze returns sent without movement. Lesson7 now states that gaze
needs a standing lamp. The newer lesson code has host tests, not a new device run.

Two custom laptop programs report light/thumbnail success: ponder uses slow
fallback (2.9s/3.3s), and sunflower holds light49s then restores it, thumbnail
about10ms/frame at1.65Hz. Its final run changes contrast/deadband and sends three
turn requests; no torch/big visible turn was observed. Earlier flicker was the
program's own coupling of lighting to turns. These are attributed observations,
not new rows silently added to the frozen54b9 API inventory. light/drawn versus
light/state, unchanged rejected-input count and voice-state observations remain
in the archive. No raw room frames, audio or model response is copied here.
Only20 real-cell descriptions change; source/host/sim cells remain unchanged.

### 3 December 03:06 RC0.1.28 regression and real API batch

[RC028][RC028] archives the executed probe, its metadata receipt, fresh-install
identity and two-file heartbeat source. Fresh lamp-served lampos-kit0.1.28 /
websockets15.0.1 passes pip check; all eight installed Python files match
integration a2b058ec15. /version reports bridge a2b058ec15/client0.1.28 before
and after; installed bridge binary hash remains unattested. The five archived
inputs/receipts are hash-pinned by manifest.json.

Under its own lamp.lock, Tests ran from 03:06:41.955 to03:06:48.119. The own
idle heartbeat app gave a startup line then stayed quiet. `lm logs -f --seconds
2` exits0 in3.046s; `--seconds 2` without -f exits0 in2.261s; default kept logs
exits0 in0.193s. Each sees startup and has empty stderr. These are complete
subprocess timings including startup/handshake/drain, not precise two-second
UX promises. This closes the historical bounded-follow hang for this RC path;
TEAM1203's older failure remains recorded.

Twelve previously NR real-library rows now have scoped observations: explicit
client/Lamp connection construction, own-app payload/name preparation, isolated
nonce publish/readback with local topic validation, module joint subscription
and close, and four original wire helpers instrumented during those actual
requests/responses. Pure helpers qualify only the named real-workflow preparation
or framing path. server_time and Listener/Subscription constructor rows are not
inferred from aggregate execution. The grouped wire-counter elapsed field is
assertion time, not network latency. App name derivation was checked locally;
deployment used an explicit name override.

Own app was removed and absent; preexisting app names were unchanged; connection
and lock cleanup completed. Only an isolated tests/rc028 event topic was published
(it may remain advertised); no sensor/actuator topic, model request, explicit
speech/motion/light, settings or SSH action occurred. No raw media/model output
was retained. Thirteen real cells change (12 NR→PASS, C-logs RF→PASS); source,
host and simulator cells remain unchanged. This is scoped RC evidence, not final
signed-release acceptance or clearance for untested user workflows.

### 3 December four-program team deployment logs

[TEAM1203][TEAM1203] is a metadata-only summary produced from the supplied
`/Users/autonomous/lamp-tools/lamp-sdk/e2e/team-1203/` sources and logs. It pins
the inspected program sources, logs and report by SHA256 and lists command
labels, timestamps, recorded exits and PID changes. The lead-supplied REPORT.md
arrived during reconciliation and is archived verbatim: it reports bridge
e4a901b15d and lamp-served client0.1.23 at start and end. Kit source, product
build and installed byte identities are not attested. Current source hashes
are not proof of the bytes deployed during the run.

Between 02:21:51 and 02:36:06, four custom programs show deploy, list, logs,
stop, restart with a new PID and fresh timestamped output, remove, and an empty
app list. Logs include a two-file helper deployment and a single-file --name
case. Every recorded CLI exit is zero, but the first p1 bounded follow has no
exit marker and the report explicitly says `lm logs -f --seconds N` never ends.
C-logs therefore becomes RF for bounded-follow termination; its successful
kept/default reads remain explicit. The report's aggregate all-exits-zero claim
does not override that failure. The other five CLI rows retain scoped PASS. They do not qualify
class APIs merely because CLI internals use them. I-showcase remains NR for the
complete canonical showcase/physical workflow; four custom examples are partial
evidence, not the supplied six-showcase set.

Program behavior limits stay visible: initial sleepy motion dropped, later
restart played; curtain-call used a written fallback because fast was unavailable.
Slow reported two progress lines and a final answer, but its weather/tool task
is not lesson 9's bounded desk-break program. That observation does not close all
four pending agent-step rows. Body journal distinguishes folded-to-standing
admission from hand-hold drops; it does not prove every first move is dropped.
The new lesson 6/9 prose follow-up is at tutorial39463fc685, separately from this
ledger. No raw model text, images, audio or topic captures are copied here.
No new lamp action or PASS promotion is made in this batch; C-logs is demoted
for the reported bounded-follow failure.

### 3 December lead real-lamp tutorial batch on 0.1.23

[REAL023][REAL023] archives the lead's 12 receipt objects covering 16 rows
verbatim (SHA256 `610af4515a418fa191d88012cb56e449c208ed64c90586b55bf4eb46d1a3856d`). The report labels
11 PASS and 5 BLOCKED. Ledger interpretation is narrower: seven scoped PASS,
six NR and three reproduced failures. All 39 distinct evidence-file hashes
were checked against files under
`/Users/autonomous/lamp-tools/lamp-sdk/e2e/real-batch-1203/`; raw logs,
screenshots and bus captures are not copied into this archive. Hash checks
confirm file identity, not independent observation of their entire contents.

Reported guide/bridge is `e4a901b15d7b05b7377e26fe5e19026418ed3112`, client
lamp-served lampos-kit 0.1.23 (source SHA unknown), product build17414 /
`88c2bbca99db27e83ee45eb4c050eef608427cd2`. Bridge identity is from /version;
the installed binary hash was not read. Served Mirror assets are hash-identified
in each receipt. The local build-artifact hash is not installation attestation.
The lead held lamp.lock and reports releasing it at 01:56:12. Browser
observations are attributed to the lead's headless Chrome run; nobody was at
the desk. Camera content/captions were covered; no human sight/hearing claimed.

T05 keeps all three real-lamp rows NR: the tester published presence, contrary
to the lesson's instruction, so the one-nod telemetry is a controlled injection
observation only. The kept-occupied guard was not exercised. The raw receipt
attributes that injection to a first-builder instruction; the dispatch asked
for exact numbered steps and did not request presence injection. Possible visit
records and 120-second standing behavior are recorded as limitations, not
silently treated as a clean natural-arrival test.

T03.3 remains NR: own-mic level rose during say and nod telemetry was recorded,
but no person heard or saw the requested behavior. It was spoken twice for
evidence. T06.1's clearance check remains NR despite supporting turn telemetry;
G3b needs a hand and is removed from the newer guide, but remains in the frozen
inventory. T08's BLOCKED label includes actual exit-1 no-such-socket evidence:
those three rows are RF, not successful fast thinking. T02.3's UI/output PASS
retains the reported coordinate mismatch: Mirror uses its built-in STAND rather
than body/limits as the prose claims. Product false-wake/thinking motion and
post-nod give-way behavior were also observed; the batch does not establish
exclusive behavior or full signed-stack acceptance. Main source census and
host/simulator cells are unchanged by this real-lamp reconciliation.

### 3 December 01:35 Mac 3 host and simulator batches

The lead supplied [M3HOST21][M3HOST21] and [M3SIM21][M3SIM21], archived
verbatim. Both report kit `23da13a12e4baa745a865d1fc99e08967f12f90b` and
lampos-kit 0.1.21; sim reports `ac93cceb70470f34f8b4d6a8099735dfae7f3278`
with lamp-kit-sim 0.1.0. Host reports 122 cells: 113 PASS, 8 NR, one expected
failure. Sim reports 124: 75 PASS, 41 expected refusals, 8 NR. These are reported
identities and outcomes, not independently inspected raw traces or a change to
the 54b9af09 main source inventory.

- Host summary SHA256: `52f76860d1ed8cd3e6694cf8188444fcee8e1f804591b3df9a73ed87d8c8c0a6`.
- Sim summary SHA256: `9ab5ad2332e3a7dca5faa572793ad97b556247c53b51fd3d773f8f21c8353122`.
- Host raw receipts: `/Users/macstudio/harnesses/cx-guide-audit/coverage/evidence/`
  (`combined-host-receipts.json`, `complete-cell-details.txt`, validation/cleanup).
- Sim raw receipts: `/Users/macstudio/harnesses/cx-sim-read/coverage/`
  (`row-table.tsv`, `results.json`, `report.txt` and linked probes).

Host uses synthetic fixtures and reports 29 tutorial tests. Nonzero passing
exits are deliberate negative cases or Ctrl-C, not successful operation claims.
Subprocess duration is not interaction latency. R6 uses six seconds; R8 completes
minute capture/replay but independent replay observation covers room/presence.
H-D5 leaves the permission prompt untested. All eight host NR limits remain.
Explicit module/class/protocol row attribution resolves only the earlier
summary's naming ambiguity; raw invocation details remain uninspected here.

Sim reports rerunning all runtime batches on ac93 after an earlier failing
5145d080b9 run: 54 sim tests/18.01s and 29 prerequisite tests/5.63s. R3's
post-three-nods face/yaw evidence now passes; earlier failures stay historical.
Mic streams are simulated silence; speech uses `--silent`; fast is synthetic;
slow/apps remain unsupported. No T07 full-program success is inferred. C-find's
new PASS covers explicit localhost only, so the ledger retains its earlier
bare-macOS RF. C-mirror is URL/open only; G7d is CLI/reference introduction/index.
server_time decodes a local frame using a sim timestamp, not an emitted TIME
stream. R8 saves 841 and observes 839 replayed messages, not lossless. All eight
sim NR visual/prerequisite limits remain; no H/RG/showcase sim results are supplied.
Real-lamp and source cells are unchanged in this batch.

### 3 December Mac 3 simulator report

[SIMMAC3][SIMMAC3] is the lead-forwarded Claude tester report received at
00:38, archived verbatim (SHA256 `9a309aea1a58a4e59b0694e6a80033241d6eb2b7a6eb00953ac6104d72bf2dba`). It reports kit
`cae700cfc0` / lampos-kit 0.1.20, simulator #9460 `6b3a6f9e04`, and input
ledger `1901a7de35`. These are reported identities, not independently checked
installed bytes or a migration of the main 54b9af09 source census. The exact
kit-checkout launch test uses the kit's older simulator; it is separate from
the main 6b3a run with `--mirror-dir`.

Raw commands, outputs, timing, captures and screenshot remain on Mac 3 at
`/Users/macstudio/harnesses/kit-sim-test-2/evidence/steps/<ID>.txt` (with the
report's named JSONL/image/log exceptions). This audit read the forwarded
summary, not those raw files, and did not rerun the simulator. Every SIMMAC3
cell is an attributed observation within that report's scope. The archived
report preserves exact evidence filenames, setup snags and all reported
outcomes, including items too broad to promote a complete ledger row.

Four reported failure groups are retained: R3 loses face tracking after nods
although a fresh sim works; T07 has JPEG but no mic topics; bare macOS `lm find`
does not discover names; the focus-buddy card has the wrong deployment path.
R3's pitch-window explanation is the tester's hypothesis, not an independently
proved root cause. Earlier TEAM5 success remains historical and does not erase
the longer-session failure. Unsupported slow/apps/other services stay expected
refusals. Local showcase runs use `see-you --now` and focus `minutes:0.05`;
no natural departure, full focus interval or deployment lifecycle is qualified.

The report groups L-connect/topics/etc. without distinguishing module wrappers
from Lamp methods, and groups enter/exit without identifying classes. Those
ambiguous callable rows are **not promoted**; explicit Lamp properties and
Listener/Subscription dropped/close are mapped only as reported. Tutorial
preparation rows lacking separate evidence, T06's full Mirror/filter task,
H/RG sections and other I rows retain their gaps. No microphone or real-model
success is inferred from a fixed greeting/JPEG. No fake-bridge or real-lamp
cell changes in this batch; real agent step coverage remains WAIT.

### 3 December real-lamp0.1.20 batch

[The committed run identity and probe archive][REAL020] records the fresh
lamp-served0.1.20 client with websockets15.0.1; all eight installed source files
match `cae700cfc00f9fff3f34276d113986d89cbc76c1`. The initial version wascae700;
the bridge advanced to **ca04d9d001** before app/slow/read-surface checks.
The app receipt records only a pre-run version; slow and read-surface receipts
record their own before/after versions. The exact tutorial suite passed
**28 tests in5.81s** with matching source fixtures. The unchanged read-only
pages1/2/7 passed in26.434/129.301/542.782ms, but that page receipt lacks its own
version pair: it is not independently pinned to one of those bridge heads.
This later execution batch does not migrate the main54b9af09 source census.

- **Apps, under the shared lock:** one new two-file heartbeat app imports its
  helper, lamp and websockets and connects read-only from the lamp. Direct
  `Lamp.deploy/apps/logs/stop_app/start_app/remove_app` all execute; startup
  history is visible through both class logs and `lm logs`, resolving RD-1 for
  that specific0.1.20 case. Stop is confirmed, restart returns a new running
  PID, own app is removed and preexisting app names are preserved. No restart
  backoff, upgrade/reset lifecycle or all-showcase deployment claim. The log
  read after restart includes kept history, so it is **not fresh-startup proof
  for that new PID**. The CLI log assertion timer is not CLI subprocess latency.
- **Slow, under the shared lock:** exact tutorial09 returns a nonempty answer
  in2.860s; a direct class call returns one in2.093s with queued/working state
  callbacks. Neither emits an `on_step` callback. A separate `lm slow --json`
  exits0 in2.285s with queued/starting/working and a final answer; zero step
  events. These no-tools prompts are deliberately bounded; no generated answer
  text is retained. State progress/completion are verified; **agent step lines
  wait for Builder #4**. `on_state` does not emit done in this client: the return
  of the answer is completion. Historical RD-8 receipts remain below; WAIT
  replaces the affected current step-coverage verdicts, per the lead.
- **Read-only class surfaces:** topics/services, protocol/server-info,
  latest/listen/subscribe, apps/list call, connection/context closure and
  listener/subscription cleanup execute. Deliberately delayed consumers on
  body/joint_states observe7 listener drops and6 subscription drops with
  queue_size1; these are controlled queue-loss checks, not ambient data loss.
  Only the named basic paths are qualified, not all options/reconnection/errors.
- **Camera/mic:** a fresh JPEG event has4724 bytes and valid SOI/EOI markers;
  mic2 supplies640 S16LE bytes at16kHz mono. First-event waits are353.327ms and
  178.505ms respectively, not capture age or physical latency. mic1 is not
  advertised. Bytes are decoded in memory and discarded. Privacy close/regrant,
  visible image quality and rendered Mirror checks remain unverified.
- Browser tools return no surfaces (native pipe/browser host unavailable).
  The lead routed Mirror tutorial checks to Mac3's00:30–01:15 reserved slot;
  those cells remain pending until its receipt arrives. All our mutable steps
  ended by00:14:03, with the lock released. No SSH, product settings, privacy
  changes, explicit speech or motion commands were issued. Submitted slow tasks
  may leave records; autonomous Task news/acoustic output was not independently
  observed, so no silence claim is made.

The four probe sources and their JSON outcomes are committed with hashes in
[REAL020][REAL020]. These are archived execution recipes, not a background job
or permission to run during another tester's slot. They create/remove only the
named test app; their guard checks the reserved window and their own lock token.
Host/sim columns and source links remain unchanged; only explicitly mapped
real-lamp cells below change. No raw room image/audio, transcript or model
answer payload is committed.

### TEAM-5 simulator and completed team report — later receipt batch

[#9460's exact-head receipt][TEAM5] reports simulator
`6b3a6f9e0426763a3ec6e31fa2ba87988a4f657a`, stacked on
`9c0c23d5441afe3e2bcae5565daad56362951073`, with installed client
`f57c8bf0e6ce31b923ccf445da5825ebb8293d6a` (lampos-kit0.1.17).
It runs the eight starters at `4ef86e1d19300670dff63fab79efd534a8421bf0`
and six showcases at `3649ae31a974bd9252efee827475304403cbdfda` unchanged.
These are **later component receipts**, not an update of the main54b9af09
inventory or final installed qualification. This audit read the PR, its linked
assignment and source tests/README; it did not rerun MuJoCo. The exact runner,
raw results and latency traces are on Mac1 at
`/private/tmp/third-sim9459-20261202/` and were not accessible for independent
execution/hash verification here. All outcomes below are attributed to Third.

- **33 tests in11.11s**, Ruff and whitespace pass, on CPython3.12.2/MuJoCo3.2.7.
  The wire test explicitly covers advertised failure of all six apps services
  and think/slow. Advertising a service does not implement its operation.
- Eight starters: arrival speech fixture; clap toggle; face-follow yaw0.138rad
  across118 samples; custom gesture began/over; sound-driven light level;
  sitting with `--minutes 0.05`; slow-aloud unsupported;841 messages recorded
  over60s and replayed over60s. Continuous programs end with bounded Ctrl-C.
  No acoustic output, physical motion, full dwell or all recipe UI steps claimed.
- Temporary light uses the session clock and expiry; `light/state` keeps the
  person's setting while `light/drawn` shows the selected output/restoration.
  **Patterns, pixels and fades render as steady representative light**: no
  breathing/pulse/fade rendering equivalence. FT-10 reach clamping is retained.
- Five host-only light trials report publication→drawn receipt0.368–0.497ms
  (target<100ms), expiry deadline→restoration receipt0.944–11.438ms
  (target<200ms). Boundaries exclude rendering and physical hardware.
- Initial runner failures were incorrect expectations (hello-nod speech,
  missing slow argument, see-you completion timing and plan-evening exit code).
  The corrected runner repeated all14 programs; these failures and the initial
  wire-metadata test correction remain in the producer's evidence.

| Showcase at3649ae31 | Reported simulation observation | Explicit limit |
|---|---|---|
| hello-nod | Fresh-arrival nod/light path exercised | Start before first4s arrival; later short absences do not meet the minute-away gate; no speech claim |
| clap-light | Paired scripted claps toggle light | Synthetic sound, not physical clap detection |
| little-dance | Scripted music drives custom motion with began/over | No real music/beat synchrony or physical movement claim |
| see-you | Documented `--now` runs the action with a local fast fixture | Not natural departure after30min, and not model quality |
| plan-evening | Explicit unsupported think/slow path | No agent answer, steps or task success |
| focus-buddy | Public `focus/start` with0.05min reaches break-time and stretch | Laptop-run only; apps unsupported, no25min focus, two-minute departure/return or breathing/pulse rendering |

This table is receipt detail for I-showcase, not six additional census rows.
The complete build/deploy/log/stop/remove lifecycle remains unverified on sim;
its app services intentionally refuse. The recipe cells now reference the newer
reported component observations, while [SIMNEW][SIMNEW] retains the older ones.

The **completed team report** (22:16–23:12) is now available at [TEAMREPORT][TEAMREPORT],
saved by the coordinator from the agent's final message. It reports client16a9
and integrationd9c1 context, plus synthetic one-sense relay triggers on real
body/light/voice hardware. Do not label these uncoached natural encounters.
Fourteen aggregate fake tests are not individually promoted. Reported real
observations: hello-nod glow/nod after unfolding (earlier unexplained drop);
scripted claps toggle while real claps reached only+7dB and did not; little-dance
moves to a real track but beat synchronization remains unproven; see-you uses a
stubbed fast answer and then its fallback because real fast is absent;
plan-evening completes/speaks but Task news repeats answers and progress steps
are absent; focus-buddy's shortened copy demonstrates transitions, with a
separate reported unmodified deploy/list/log/start/stop/remove sequence.
These are attributed scoped results, not six complete physical PASSes.

Current local source bytes for five showcase programs match committed3649ae31.
The current local plan-evening differs: it now gates its final nod on a spoken
outcome; that later local edit cannot attest the earlier run's exact bytes.
The report's source/runtime provenance remains partial, and no earlier output
is transferred to that edit. TEAM-10's move-name capacity failure, TEAM-2's
repeated task news and RD-8's absent steps remain historical failures; fixes
need their own exact-head evidence. No image, audio, model answer or location
payload was copied, and this audit performed no device action.

| Later local artifact | SHA256 |
|---|---|
| [REPORT.md](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/REPORT.md) | `ba960679e0df7affc0726ce164c3171d4c82325d969606b9672d003ebde491c3` |
| [programs/clap-light/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/clap-light/main.py) | `110c0913cf5a5d12f53c0712b61b83eb688f3bf2dc293df0af4a90a85afc6623` |
| [programs/focus-buddy/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/focus-buddy/main.py) | `6f227fee41dc326275cad0158d1a66e69b9a11c723980cb5a88b3d6a0bbfb1bc` |
| [programs/hello-nod/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/hello-nod/main.py) | `4175ca40644a03a4d961938fc496acc4d1d455cf899ade16cdd6b214b07cb117` |
| [programs/little-dance/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/little-dance/main.py) | `aa0da721c6e4f164d536f63ec75fcf4b5ef955552453f248f95e59f2dde8a850` |
| [programs/plan-evening/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/plan-evening/main.py) | `dd501e99d4192fc484c66b46983f72f7af6f5e73dda23202ab349338104c5421` |
| [programs/see-you/main.py](/Users/autonomous/lamp-tools/lamp-sdk/e2e/team/programs/see-you/main.py) | `f8d965b427f852abb19bd56e9cb00586d80336a0c4e36642656e646fc292e738` |

### Settled tutorial install and read-only receipt

[Tests' committed metadata][INSTALL017] independently records the actual
lamp-served install at bridge69146cffe7/library0.1.17: fresh pip install0.965s
(excluding venv creation), both wheel hashes checked, pip check/imports/doctor
passed. The GitHub fallback upgrades0.1.15→0.1.17; all eight installed package
files match69146cffe7. With the lamp-served websockets15.0.1 client,28 exact
program tests pass and real read-only pages1/2/7 pass. This closes the later
install rollout gaps only; it does not rewrite G1's historical stale-install
failure or qualify venue discovery, clean Linux, browser tasks or the full stack.

### Tutorial source overlay — 2 December 2026

[#9445](https://github.com/autonomous-ai/lampOS/pull/9445) follow-up `bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c` changes tutorial6 to a **3° base-yaw** turn/return named `tutorial-turn`. This source is included in current 54b9af09. Matrix links now point to it; the old 364a pitch results remain as historical failures, not evidence about the new yaw program. FT-10/RD-12 still records failure of the old pitch program. The new program was initially unrun on the real lamp; the settled22:53 receipt below now supplies its own scoped PASS, independently of the earlier ROS5° yaw test.

The committed [verification record](https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/VERIFICATION.md) reports28 exact-program host tests passing in5.72s, plus the unchanged new block on MuJoCo: **2.844° yaw span,0.139° return error,27 joint samples; began4ms/over2.004s**. The [sim-only receipt](https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/evidence/yaw-sim-20261202.json) names d9c1 as simulator/client source; its `page_sha256` independently matches the entire revised page at bbff0d3b72, not the old364a program. These results qualify only that host/sim observation, not the complete browser task or physical motion. Reader-facing team jargon is removed; optional verification stays in the learner folder with quoted absolute `LAMP_SOURCE`, tested with spaces in both learner/source paths. Existing environment reuse and read-only runner `--help` are not a clean install or new real-lamp execution.

| Revised tutorial artifact | SHA256 |
|---|---|
| [06-move.md](https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/06-move.md) | `728bd023a2efacc35eacbee95f14e30ee7a953ad0ba0cbd46bdb16085a3021e9` |
| [VERIFICATION.md](https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/VERIFICATION.md) | `fee7df3b868e8f0dad5801e870ed9182eaf821c4b5d002ae057553af90a40ba6` |
| [evidence/yaw-sim-20261202.json](https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/evidence/yaw-sim-20261202.json) | `18e81d4d465c1fa91b662d29d85a79603dbe803257d05d7988ee6dafcde38280` |

#### Settled real-lamp yaw receipt — 22:53 GMT+7

[The first builder's receipt][YAWREAL] reports the exact bbff0d3b72 page6 program on a standing real V2 lamp, **product build17414, installed client836d95399**: expected dispatch output and exit0. Over **8s of body/joint_states**, measured base-yaw span was **2.6°**, every other joint span **0.0°**; the holder reports the3° turn played and returned. This is **holder-reported actual measured motion**, not this assistant's visual observation or a new execution by this audit. The comment does not supply installed binary/asset hashes, raw joint telemetry, real began/over timing, or the complete Mirror/filter walkthrough; no such evidence is inferred from the sim timing.

| Existing task ID / new-source scope | Real-lamp overlay verdict | Receipt |
|---|---|---|
| T06.2 — exact bbff0d3b72 tutorial-turn program | PASS — exact program ran with client836, expected output, exit0 | [holder receipt][YAWREAL] |
| T06.3 — measured turn/return of that exact new program only | PASS — holder reports8s telemetry, yaw span2.6°, other joints0.0°, turned and returned; full browser/task checks not qualified | [holder receipt][YAWREAL] |

These observations are **not additional inventory rows/cells**. T06 now points to the yaw program; the old frozen94a pitch FAIL is retained in the persona batch and linked raw receipt. The receipt reports integration at `54b9af09ad5d04fa550a256f2faed28bea0d1968`, including recipea8ce8adafa, CLI2a1e66309a and runbook9f6bf32e38. This audit independently verified that54b9af09ad's page6 bytes match bbff0d3b72 (SHA256 `728bd023a2efacc35eacbee95f14e30ee7a953ad0ba0cbd46bdb16085a3021e9`). Integration source is not an installed-stack attestation. The source census now uses 54b9af09; host qualification stays attached to its actual tested source, with the unchanged-path comparison in the combined-host section. No other recipe, CLI or runbook physical outcome is promoted.

### Review correction and pending overlays — 2 December 2026

[Review HOLD7351040656][COVHOLD] identified the executable reference introduction missing from the census. New **RG15** covers frozen94a `reference/topics.md:5–12` separately from RG10 reading. The reviewer executed that exact block using the isolated installed836d kit wheel and reproduced `ModuleNotFoundError: No module named 'lampos'` at the import, before connection. The [independent #9449 receipt][REFINTRO] records the same defect at reference36e584fc16e4d647a3dbd84a593b2183b0d57092 with installed836. This is host execution failure, not a sim/device run; those two cells remain NR. A passing generator `--check` does not validate the executable entry path. G7d now states that the reference exists while retaining unverified reading scope; the historical component404 is separate. Native six-service coverage is attributed to the app suite, and RG10's143 topics are the declared/observed/bridge-made union, separate from66 shared-type sections.

The current source census also includes recipe [#9429 at a8ce8adafaf02e1efe5bbf7a2f44b08788bf8a3f](https://github.com/autonomous-ai/lampOS/commit/a8ce8adafaf02e1efe5bbf7a2f44b08788bf8a3f), which changes gesture frames/timing and refusal presentation, and runbook [#9441 at9f6bf32e38c7a016d5a4740ed39a2b7b3983a04d](https://github.com/autonomous-ai/lampOS/commit/9f6bf32e38c7a016d5a4740ed39a2b7b3983a04d), which aligns installation and gesture guidance. The settled yaw receipt reports these overlays integrated at54b9af09ad, along with CLI2a1e66309a2c08505b0fe67adcb9be07d7f3c7f7. Current source links now use that integration head; the source update does not qualify any revised recipe/runbook physical workflow. R4/R5/R8 and runbook observations retain their original source boundaries; no older physical receipt is promoted to either overlay. Reference implementation is unchanged by this coverage-only correction.

### Guide (33 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `G1a` [Create/activate venv (macOS/Linux; Windows alternative)](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 1.364s [M3HOST21][M3HOST21] | PASS — Mac 3 reports Python 3.12 venv; system 3.9.6 too old, not clean Linux/Windows qualification [SIMMAC3][SIMMAC3] | PASS — Mac3 laptop RC report: fresh round2 folder/venv, Python3.12.16; system3.9 check catches old interpreter, not clean OS/Linux/Windows qualification [LAPTOPRC1][LAPTOPRC1] |
| `G1b` [Install the branch ZIP with pip](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — Mac 3 reports local wheel/pip check only; literal GitHub ZIP unrun; reported exit 0, 0.615s [M3HOST21][M3HOST21] | PASS — Mac 3 reports GitHub ZIP install in 24s; simulated /pip/ returns 404 [SIMMAC3][SIMMAC3] | FAIL (RF) — Mac3 laptop RC report: direct-name lamp shelf pip fails errno65 then misleading no-distribution; relay installs0.1.28; literal frozen ZIP path not qualified [LAPTOPRC1][LAPTOPRC1] |
| `G1c` [Same LAN and developer bridge prerequisite](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — developer-mode readiness and venue reachability [GAP][GAP] | FAIL (NR) — developer-mode readiness and venue reachability [GAP][GAP] | FAIL (NR) — developer-mode readiness and venue reachability [GAP][GAP] |
| `G2a` [lm find](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.073s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit localhost / ::1 address selection; no real mDNS or Windows claim [SIMMAC3][SIMMAC3] | FAIL (RF) — Mac3 laptop RC report: named find exits3 with errno65 and improved fix text under tmux/launchd; explicit environment permission limitation [LAPTOPRC1][LAPTOPRC1] |
| `G2b` [Set LAMP / --lamp address (Windows set alternative)](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.071s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit localhost / ::1 address selection; no real mDNS or Windows claim [SIMMAC3][SIMMAC3] | FAIL (NR) — address-selection walkthrough [GAP][GAP] |
| `G2c` [lm call body/mood nod and observe it](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — independent visible nod [GAP][GAP] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | PASS — standing rerun: nod began→over in 3.08s, shoulder11.07°/elbow16.70° feedback; ROS report also observes Mirror follow; telemetry/UI scope, no independent human physical attestation [receipt][PB03] [receipt][PB04] |
| `G2d` [lm doctor](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.197s [M3HOST21][M3HOST21] | PASS — Mac 3 reports doctor lists 21 topics / 20 services; lamp library-match line absent [SIMMAC3][SIMMAC3] | FAIL (RF) — Mac3 laptop RC report: doctor by name exits3; relay passes131 topics/20 services/matching versions and folded note; direct-name environment failure retained [LAPTOPRC1][LAPTOPRC1] |
| `G3a` [lm mirror and browser connection](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 5.481s [M3HOST21][M3HOST21] | PASS — Mac 3 reports Chrome connected with 3D lamp 13Hz, JPEG 4.8Hz/320×240; no sound topic [SIMMAC3][SIMMAC3] | FAIL (RF) — historical direct-name CLI failure remains unretested; current RC2 browser connects through held tunnel in606ms with byte-matched assets; browser success does not qualify name/CLI path [MIRRORRC2][MIRRORRC2] |
| `G3b` [Mirror pose follows hand tilt](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — physical pose/sign check [GAP][GAP] | FAIL (NR) — physical pose/sign check [GAP][GAP] | FAIL (NR) — RC2 stage follows813 natural joint updates/650 drawn samples, but no hand-tilt/physical sign test; frozen hand-step remains unverified [MIRRORRC2][MIRRORRC2] |
| `G3c` [Mirror camera, microphone, topics, Publish and Call panels](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 4.036s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports panels/camera work but no microphone/sound topic; complete panel task unavailable [SIMMAC3][SIMMAC3] | PASS — current RC2 six panels load; camera/row subscriptions and15.16→4.96KiB/s measured; Listen off and Call/Publish untouched; captions subscribed but no heard/said events; earlier interactive receipt historical [MIRRORRC2][MIRRORRC2] |
| `G3d` [lm ls --services](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.070s [M3HOST21][M3HOST21] | PASS — Mac 3 reports 20 services listed [SIMMAC3][SIMMAC3] | PASS — exact lm ls --services exit0/0.32s, historical14-service list; not current20-service census [receipt][PB09] |
| `G3e` [lm echo room/presence --once](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.070s [M3HOST21][M3HOST21] | PASS — Mac 3 reports presence echo works [SIMMAC3][SIMMAC3] | PASS — earlier exact command, Python 452c / bridge 665d; placeholders only [CLI][CLI] |
| `G3f` [lm hz body/joint_states --seconds 3](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 3.084s [M3HOST21][M3HOST21] | PASS — Mac 3 reports joint stream 13.0Hz versus approximate guide 12Hz [SIMMAC3][SIMMAC3] | PASS — exact --seconds 3 command exit0/3.37s, 12.76–13.19Hz; tunnel/client16a9 observation [receipt][PB10] |
| `G4a` [Save and execute complete hello.py; listen five seconds, say and close](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — exact836d block: quiet2.017s/flowing5.005s one fakeHello each; disconnect0.040s zero; allclosed; focused only [QUIETFIX][QUIETFIX] | PASS — Mac 3 reports guide program receives six presence messages and synthetic spoken response in 7.6s; no acoustic claim [SIMMAC3][SIMMAC3] | FAIL (NR) — fresh-venv flowing run reported, but stale16a9 install TypeError reproduced; no complete bounded/physical qualification [BUGS][BUGS] |
| `G5a` [lm fast greeting](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.075s [M3HOST21][M3HOST21] | PASS — Mac 3 reports fixed synthetic greeting, independent of prompt; no model quality claim [SIMMAC3][SIMMAC3] | FAIL (RF) — Mac3 laptop RC report: think/fast no such socket on tested product; no configured fast-model answer [LAPTOPRC1][LAPTOPRC1] |
| `G5b` [lm slow weather with progress and final answer](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 2.212s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports think/slow not in sim, CLI exit 1 [SIMMAC3][SIMMAC3] | WAIT — agent step-line demonstration waits for Builder #4; short0.1.20 task state/final output works, original weather/tool example not rerun [REAL020][REAL020] |
| `G5c` [lm move three frames --step-ms 750](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — Mac 3 reports physical motion observation unavailable; reported exit 0, 2.512s [M3HOST21][M3HOST21] | PASS — Mac 3 reports played move in 2.49s, yaw span 28.3°, other joints still [SIMMAC3][SIMMAC3] | PASS — Mac3 laptop RC report: a2b guide move plays with about +12°/-13° base turns; later yaw recipe, not proof the historical pitch-only failure is fixed [LAPTOPRC1][LAPTOPRC1] |
| `G6a` [Start sim: uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — fresh frozen sim launch [GAP][GAP] | PASS — Mac 3 reports exact kit-checkout launch serves Mirror after 18.6s cold; separate 6b3a sim requires --mirror-dir, 21s initial setup [SIMMAC3][SIMMAC3] | FAIL (NR) — fresh frozen sim launch [GAP][GAP] |
| `G6b` [Open sim Mirror localhost:8765](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — exact current sim/asset browser receipt [GAP][GAP] | PASS — Mac 3 reports Chrome connected with 3D lamp 13Hz, JPEG 4.8Hz/320×240; no sound topic [SIMMAC3][SIMMAC3] | FAIL (NR) — exact current sim/asset browser receipt [GAP][GAP] |
| `G6c` [Call sim nod from lm or connect localhost in Python](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — exact sim command receipt [GAP][GAP] | PASS — Mac 3 reports nod sent/played, exit 0 in 0.99s; simulated dispatch [SIMMAC3][SIMMAC3] | FAIL (NR) — exact sim command receipt [GAP][GAP] |
| `G6d` [Type line in sim terminal → voice/heard](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — typed-input receipt [GAP][GAP] | PASS — Mac 3 reports typed terminal input received on voice/heard [SIMMAC3][SIMMAC3] | FAIL (NR) — typed-input receipt [GAP][GAP] |
| `G7a` [Follow Tutorials link](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.975s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — route resolves on integration d9c1 (directory redirect followed where needed); historical first/kit-python404 retained in persona evidence [receipt][PB16] |
| `G7b` [Follow Cookbook link](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 2.514s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — route resolves on integration d9c1 (directory redirect followed where needed); historical first/kit-python404 retained in persona evidence [receipt][PB16] |
| `G7c` [Read concepts.md](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 1.210s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (NR) — concepts route200 at d9c1; complete concept reading/walkthrough is not established by navigation [receipt][PB16] |
| `G7d` [Read cli.md and reference/](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 18.738s [M3HOST21][M3HOST21] | PASS — Mac 3 reports CLI plus reference introduction/index only [M3SIM21][M3SIM21] | FAIL (NR) — cli.md200 and reference/ redirect→200 at d9c1; reference exists, but combined reading workflow is unverified [receipt][PB16] |
| `G7e` [Follow hackathon runbook](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 1.074s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — route resolves on integration d9c1 (directory redirect followed where needed); historical first/kit-python404 retained in persona evidence [receipt][PB16] |
| `G8a` [Run lm doctor before diagnosis](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.093s [M3HOST21][M3HOST21] | PASS — Mac 3 reports doctor lists 21 topics / 20 services; lamp library-match line absent [SIMMAC3][SIMMAC3] | FAIL (NR) — diagnostic walkthrough [GAP][GAP] |
| `G8b` [Recover externally-managed-environment with venv](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — Mac 3 reports no Linux packaging-error reproduction; reported exit —, —s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports no Linux packaging-error reproduction [M3SIM21][M3SIM21] | FAIL (NR) — reproduced Linux recovery [GAP][GAP] |
| `G8c` [Recover unresolved name using address](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.147s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (NR) — real name/address recovery [GAP][GAP] |
| `G8d` [Recover macOS No route to host using Local Network settings](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — real clean-machine permission recovery [GAP][GAP] | FAIL (NR) — real clean-machine permission recovery [GAP][GAP] | FAIL (NR) — Mac3 laptop RC report: tmux started by launchd has no allow-able GUI app; Local Network recovery blocked, not executed or disproved [LAPTOPRC1][LAPTOPRC1] |
| `G8e` [Diagnose typo room/presense and rescan newly published topic](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | PASS — Mac 3 reports negative-case exit 1; scoped typo/rescan check; reported exit 1, 6.030s [M3HOST21][M3HOST21] | PASS — Mac 3 reports typo suggestion and new-topic rescan after 0.1s [SIMMAC3][SIMMAC3] | FAIL (NR) — exact typo/rescan walkthrough [GAP][GAP] |
| `G8f` [Interpret dropped gesture/speech and missing socket](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (RF expected) — Mac 3 reports controlled asleep/busy/missing-socket diagnostics; no successful actuation/model claim; reported exit 1, 0.348s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports sleep/busy/missing-socket prerequisites unavailable [M3SIM21][M3SIM21] | FAIL (NR) — negative outcome diagnosis; no functional-success inference [GAP][GAP] |
| `G8g` [Connect Foxglove at ws://lamp:8765 (integration later)](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/README.md) | FAIL (NR) — Foxglove integration [GAP][GAP] | FAIL (NR) — Foxglove integration [GAP][GAP] | FAIL (NR) — Foxglove integration [GAP][GAP] |

### Tutorials (28 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `T01.1` [01-connect.md: Look at Mirror first](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/01-connect.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.424s [M3HOST21][M3HOST21] | PASS — Mac 3 reports Chrome Mirror connection; simulated view only [SIMMAC3][SIMMAC3] | PASS — current RC2 headless Chromium loads connected Mirror/model in606ms; six panels present,145 topics/20 services, zero page/console errors; forwarded-address scope [MIRRORRC2][MIRRORRC2] |
| `T01.2` [01-connect.md: Make one environment and install once](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/01-connect.md#L25) | PASS — fresh macOS venv ZIP install + pip check; host setup only, not clean OS [TUT][TUT] | PASS — Mac 3 reports Python 3.12 venv, ZIP fallback and pip check; sim /pip/ unsupported [SIMMAC3][SIMMAC3] | PASS — fresh GitHub0.1.34 wheel/pip check; digest and nine installed files match release 27b9bbe718; explicit override of pending documented 0.1.35; not clean OS [TUTRC34][TUTRC34] |
| `T01.3` [01-connect.md: Run your first program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/01-connect.md#L45) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports connect program and 21-topic / 20-service result [SIMMAC3][SIMMAC3] | PASS — exact be1a program on RC3:184 topics/20 services/closed in 47.824 ms; bridge 147f2417c3 stable before/after [TUTRC34][TUTRC34] |
| `T01.4` [01-connect.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/01-connect.md#L59) | PASS — exact printed-output assertion, fake values [TUT][TUT] | PASS — Mac 3 reports connect program and 21-topic / 20-service result [SIMMAC3][SIMMAC3] | PASS — current exact console output checked; inventory counts are observations, not all-producer health [TUTRC34][TUTRC34] |
| `T02.1` [02-topics.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/02-topics.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 3.296s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | PASS — current RC2 body/joint_states filter and expanded live row verified; closing retains subscription used by3D lamp [MIRRORRC2][MIRRORRC2] |
| `T02.2` [02-topics.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/02-topics.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports topic program/result; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact RC3 program:three five-joint samples/latest available in 186.363 ms; no new browser check [TUTRC34][TUTRC34] |
| `T02.3` [02-topics.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/02-topics.md#L41) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.428s [M3HOST21][M3HOST21] | PASS — Mac 3 reports topic program/result; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — current RC2 row has five joint-array keys at12Hz;813 incoming messages match model target conversion exactly, drawn pose follows; no independent physical comparison [MIRRORRC2][MIRRORRC2] |
| `T03.1` [03-services.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/03-services.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.450s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | PASS — Lead reports Mirror lists 20 services including voice/say and body/mood; Call not pressed [REAL023][REAL023] |
| `T03.2` [03-services.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/03-services.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports service program with synthetic spoken/sent responses; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact RC3 service checks:spoken/nod sent in 1422.317 ms; nod began/over3079.832 ms apart [TUTRC34][TUTRC34] |
| `T03.3` [03-services.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/03-services.md#L45) | FAIL (NR) — Mac 3 reports physical speech/movement observation unavailable; reported exit 0, 0.538s [M3HOST21][M3HOST21] | PASS — Mac 3 reports service program with synthetic spoken/sent responses; preparation details not independently inspected [SIMMAC3][SIMMAC3] | FAIL (NR) — RC3 requested Hello matches voice/line; no voice/said or human hearing/motion check; service/lifecycle evidence only [TUTRC34][TUTRC34] |
| `T04.1` [04-publish.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/04-publish.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.967s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — Lead reports own tutorial nonce topic added; census 129→130, no extra topic-name change [REAL023][REAL023] |
| `T04.2` [04-publish.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/04-publish.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports publish program with fresh nonce readback; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact unchanged program on RC3 reads its fresh nonce in 76.908 ms; single run, no retry or reliability-rate claim [TUTRC34][TUTRC34] |
| `T04.3` [04-publish.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/04-publish.md#L50) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.480s [M3HOST21][M3HOST21] | PASS — Mac 3 reports publish program with fresh nonce readback; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact fresh-readback output checked on RC3; no new Mirror topic-filter check; earlier intermittent failure retained [TUTRC34][TUTRC34] |
| `T05.1` [05-reflex.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/05-reflex.md#L19) | FAIL (NR) — Mac 3 reports physical leave/return preparation unavailable; reported exit 0, 1.272s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (NR) — no person staged or independently observed leaving/returning; real presence topic transition occurred without injection, not identity/arrival proof [TUTRC34][TUTRC34] |
| `T05.2` [05-reflex.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/05-reflex.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports reflex program, one nod after empty→occupied in 35s; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact RC3 program reports one nod request after real topic empty→occupied in 52055.049 ms; delivery only, subsequent nod dropped [TUTRC34][TUTRC34] |
| `T05.3` [05-reflex.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/05-reflex.md#L53) | PASS — exact printed-output assertion, fake values [TUT][TUT] | PASS — Mac 3 reports reflex program, one nod after empty→occupied in 35s; preparation details not independently inspected [SIMMAC3][SIMMAC3] | FAIL (RF) — requested nod began then dropped during next lesson 06; no matching over; runner advances0.2 s after delivery, overlapping pending motion; cause unspecified [TUTRC34][TUTRC34] |
| `T06.1` [06-move.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/06-move.md#L19) | FAIL (NR) — Mac 3 reports physical clearance unavailable; reported exit —, —s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | FAIL (NR) — RC3 shoulder 2624 counts versus stand 2641 meets telemetry threshold; physical desk clearance remains unobserved [TUTRC34][TUTRC34] |
| `T06.2` [06-move.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/06-move.md#L23) | PASS — exact bbff yaw block/output; 28 host tests, including quoted paths with spaces [verification][YAWVERIFY] | PASS — Mac 3 reports yaw program spans 2.9°, returns with 0.000° error, began/over; earlier d9c1 receipt retained in history [SIMMAC3][SIMMAC3] | PASS — exact wait=True RC3 program prints named completion in 2073.878 ms; began/over2000.820 ms apart [TUTRC34][TUTRC34] |
| `T06.3` [06-move.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/06-move.md#L42) | FAIL (NR) — Mac 3 reports physical observation unavailable; reported exit 0, 0.723s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | PASS — scoped RC3 lifecycle plus66 joint samples over program/tail; yaw span1.494141 degrees; not proof of requested3 degrees or independent physical/Mirror check [TUTRC34][TUTRC34] |
| `T07.1` [07-camera-and-mic.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/07-camera-and-mic.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.349s [M3HOST21][M3HOST21] | FAIL (NR) — Mac 3 reports required visual/browser observation unavailable; telemetry does not close step [M3SIM21][M3SIM21] | PASS — current RC2 camera receives50 JPEG messages in30s; data-frames counter6→56 (received count copied on image load); closing hides frame/unsubscribes and stops JPEG traffic; Listen remains off, no image/audio retained [MIRRORRC2][MIRRORRC2] |
| `T07.2` [07-camera-and-mic.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/07-camera-and-mic.md#L23) | PASS — 10846 exact block; native-kind continuous camera/mic plus 3s silent cleanup; 28-test receipt [TUTFIX][TUTFIX] | FAIL (RF) — Mac 3 reports JPEG 5759 bytes then No microphone topic advertised, exit 1; read-only verifier also fails [SIMMAC3][SIMMAC3] | PASS — exact RC3 program in 628.357 ms; JPEG 18226 bytes and mic2/16000 Hz/mono/640 PCMbytes; payload discarded [TUTRC34][TUTRC34] |
| `T07.3` [07-camera-and-mic.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/07-camera-and-mic.md#L57) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.689s [M3HOST21][M3HOST21] | FAIL (RF) — Mac 3 reports JPEG 5759 bytes then No microphone topic advertised, exit 1; read-only verifier also fails [SIMMAC3][SIMMAC3] | PASS — prior exact program metadata retained; current RC2 camera counter6→56 open and56→56 closed; no content, mic playback or caption-rendering qualification [MIRRORRC2][MIRRORRC2] |
| `T08.1` [08-think-fast.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/08-think-fast.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.496s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — configured fast endpoint answers exact RC3 request; current readiness demonstrated, not inferred from advertisement alone [TUTRC34][TUTRC34] |
| `T08.2` [08-think-fast.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/08-think-fast.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | PASS — Mac 3 reports fast program with fixed greeting, not a real model; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — exact RC3 program returns nonempty fast text in 1176.257 ms; no fallback/retry; text discarded [TUTRC34][TUTRC34] |
| `T08.3` [08-think-fast.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/08-think-fast.md#L41) | PASS — exact printed-output assertion, fake values [TUT][TUT] | PASS — Mac 3 reports fast program with fixed greeting, not a real model; preparation details not independently inspected [SIMMAC3][SIMMAC3] | PASS — nonempty Answer output observed,14 characters including prefix; exact wording/model quality and one-second latency target unqualified [TUTRC34][TUTRC34] |
| `T09.1` [09-think-slow.md: Prepare](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/09-think-slow.md#L19) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 5.880s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —31 host gates pass with installed 0.1.34/matching release fixtures; actual RC3 agent also returns final; no app lifecycle qualification [TUTRC34][TUTRC34] |
| `T09.2` [09-think-slow.md: Run the program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/09-think-slow.md#L23) | PASS — exact Markdown Python block/output; 27-test tutorial run [TUT][TUT] | FAIL (RF expected) — Mac 3 reports think/slow ServiceError not in sim; no progress/final-answer success [SIMMAC3][SIMMAC3] | PASS — exact90 s-deadline RC3 program emits one Step and nonempty Final in 3004.481 ms; text discarded [TUTRC34][TUTRC34] |
| `T09.3` [09-think-slow.md: Check the result](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/tutorials/09-think-slow.md#L46) | PASS — exact printed-output assertion, fake values [TUT][TUT] | FAIL (RF expected) — Mac 3 reports think/slow ServiceError not in sim; no progress/final-answer success [SIMMAC3][SIMMAC3] | PASS — actual step/final output observed, lengths 43/117 include prefixes; no task-news line in 10 s tail, not proof of physical silence [TUTRC34][TUTRC34] |

### Recipes (8 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `R1` [Welcome back — arrival_greeting.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/arrival_greeting.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit 0, 4.789s [M3HOST21][M3HOST21] | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim [M3SIM21][M3SIM21] | FAIL (NR) — physical recipe result and final installed stack [GAP][GAP] |
| `R2` [Clap for light — clap_light.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/clap_light.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit -2, 4.381s [M3HOST21][M3HOST21] | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim [M3SIM21][M3SIM21] | FAIL (NR) — physical recipe result and final installed stack [GAP][GAP] |
| `R3` [Look this way — turn_to_face.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/turn_to_face.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit -2, 2.050s [M3HOST21][M3HOST21] | PASS — Mac 3 reports ac93 fresh 250 faces/22.148° yaw; after three nods 273 faces/26.279° yaw; pitch [1696,1696,1696,1696]; older failure remains historical [M3SIM21][M3SIM21] | FAIL (NR) — physical recipe result and final installed stack [GAP][GAP] |
| `R4` [Give it a curious look — new_gesture.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/new_gesture.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit 0, 3.580s [M3HOST21][M3HOST21] | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim [M3SIM21][M3SIM21] | PASS — Mac3 laptop RC report: a2b new_gesture.py reports kit-curious over twice with fixed name reuse; no per-joint telemetry or older pitch-failure repair claim [LAPTOPRC1][LAPTOPRC1] |
| `R5` [Light that listens — sound_light.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/sound_light.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit -2, 2.146s [M3HOST21][M3HOST21] | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim [M3SIM21][M3SIM21] | FAIL (NR) — dimming and Ctrl-C restoration observed in light/state; program exits130/KeyboardInterrupt, speech-driven brightening and full recipe unverified [receipt][PB28] [receipt][PB29] |
| `R6` [A little stretch reminder — sitting_nudge.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/sitting_nudge.py) | PASS — Mac 3 reports six-second synthetic demonstration, not 50-minute dwell; reported exit 0, 7.335s [M3HOST21][M3HOST21] | PASS — Mac 3 reports six-second threshold, not 50-minute dwell [M3SIM21][M3SIM21] | FAIL (NR) — physical recipe result and final installed stack [GAP][GAP] |
| `R7` [Give it a task, hear the answer — think_slow_aloud.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/think_slow_aloud.py) | PASS — Mac 3 reports recipe process with synthetic input/output; no physical behavior claim; reported exit 0, 2.161s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | FAIL (NR) — physical recipe result and final installed stack [GAP][GAP] |
| `R8` [Replay a minute — record_replay.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/examples/record_replay.py) | PASS — Mac 3 reports full 60s capture/replay; independent replay observation only room/presence; reported exit 0, 120.810s [M3HOST21][M3HOST21] | PASS — Mac 3 reports 60.141s record/60.175s replay; 841 saved/839 observed; no lossless claim [M3SIM21][M3SIM21] | PASS — a986/pinned9078 record810 payloads/60s and replay exit0, echo/Mirror replay topics observed; scoped record/replay, no loss/complete recipe or final-stack claim [receipt][PB30] [receipt][PB31] [receipt][PB32] [receipt][PB33] |

### CLI (17 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `C-find` [lm find](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only; injected mDNS, no network discovery proof [REFCLI][REFCLI] | FAIL (RF) — Mac 3 reports explicit localhost succeeds; earlier bare macOS form failure remains unresolved [M3SIM21][M3SIM21] | FAIL (RF) — Mac3 laptop RC report: name form errno65/exit3; bare form exit1 now documented; environment and documented refusal kept distinct [LAPTOPRC1][LAPTOPRC1] |
| `C-doctor` [lm doctor](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 1.142s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (RF) — Mac3 laptop RC report: direct name exits3 in tmux; relay passes with folded diagnostic; later environment limit, earlier tunnel success retained [LAPTOPRC1][LAPTOPRC1] |
| `C-mirror` [lm mirror](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only; URL/open request, no rendered browser [REFCLI][REFCLI] | PASS — Mac 3 reports URL/open behavior only, no new browser-panel observation [M3SIM21][M3SIM21] | FAIL (RF) — Mac3 laptop RC report: direct name exits3 before opening despite browser reachability; relay URL works; fabricated reach check not live proof [LAPTOPRC1][LAPTOPRC1] |
| `C-ls` [lm ls](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.945s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — specific earlier read-only capture, Python 452c / bridge 665d [CLI][CLI] |
| `C-echo` [lm echo](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — Mac 3 reports negative-case exit 1; not blanket successful streaming; reported exit 1, 1.648s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (RF) — RD-4: unknown topic with --timeout25 exits1/2.786s; older existing-topic --once PASS remains historical [receipt][PB34] |
| `C-hz` [lm hz](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 5.198s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — bounded joints --seconds3 exits0/3.37s at12.76–13.19Hz; supersedes old exit142 for this option only [receipt][PB10] |
| `C-pub` [lm pub](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only [REFCLI][REFCLI] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — one native JSON publication exit0/0.775s, matching echo readback; echo later times out/exit1, not a whole-command-options PASS [receipt][PB35] [receipt][PB36] |
| `C-call` [lm call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only [REFCLI][REFCLI] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (RF) — RD-2: plain actions/tools hides18 tools as a count; successful JSON/service-specific calls do not resolve plain-output loss [receipt][PB37] |
| `C-fast` [lm fast](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only [REFCLI][REFCLI] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (RF) — Mac3 laptop RC report: RC still reports think/fast no such socket, exit1 [LAPTOPRC1][LAPTOPRC1] |
| `C-slow` [lm slow](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only [REFCLI][REFCLI] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS —0.1.20 --json returns queued/starting/working then nonempty final answer, exit0/2.285s; on_step lines still wait, not claimed [REAL020][REAL020] |
| `C-move` [lm move](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — 16a9 exact documented fake capture only [REFCLI][REFCLI] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | PASS — Mac3 laptop RC report: RC guide move reports played move and about +12°/-13° base turns; no historical pitch-only repair claim [LAPTOPRC1][LAPTOPRC1] |
| `C-deploy` [lm deploy](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — one421-byte heartbeat app deployed/started, exit0/0.233s; logs confirm live output; ROS16a9, not signed-release lifecycle [receipt][PB42] [receipt][PB43]; later team logs: four custom team apps deployed/started; includes folder+helper and single-file --name paths, reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |
| `C-apps` [lm apps](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — running heartbeat listed, exit0/0.228s; raw epoch formatting RD-6 remains; ROS16a9, not signed-release lifecycle [receipt][PB44]; later team logs: four custom apps listed running, stopped, restarted with new PID, then empty after removal, reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |
| `C-logs` [lm logs [-f / --seconds]](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — fresh RC0.1.28: logs -f --seconds 2 exits0/3.046s; --seconds 2 exits0/2.261s; default exits0/0.193s; own idle app startup visible, stderr empty; older hang retained in TEAM1203 [RC028][RC028] |
| `C-start` [lm start](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — stopped heartbeat restarted exit0/0.209s, new output observed; ROS16a9, not signed-release lifecycle [receipt][PB45] [receipt][PB46]; later team logs: all four custom apps restart with new PID and new timestamped output, reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |
| `C-stop` [lm stop](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — heartbeat stop exit0/0.212s, apps shows stopped; ROS16a9, not signed-release lifecycle [receipt][PB47] [receipt][PB48]; later team logs: all four custom apps stop with exit0 and stopped listing, reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |
| `C-rm` [lm rm](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/cli.py) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports CLI refusal: not in the sim, exit 1 [M3SIM21][M3SIM21] | PASS — heartbeat removed exit0/0.232s, apps list empty; ROS16a9, not signed-release lifecycle [receipt][PB49] [receipt][PB50]; later team logs: all four custom apps removed with exit0 and subsequent empty list, reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |

### Library (63 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `L-lamp.connect` [lamp.connect](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L75) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-lamp.topics` [lamp.topics](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L102) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-lamp.services` [lamp.services](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L106) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-lamp.listen` [lamp.listen](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L110) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-lamp.subscribe` [lamp.subscribe](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L116) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.516s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — module callback receives live five-joint sample; subscription context closed [RC028][RC028] |
| `L-lamp.latest` [lamp.latest](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L122) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-lamp.publish` [lamp.publish](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L126) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.268s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — module API in exact364a-matching tutorial4 publishes and reads fresh nonce; scoped script use only [receipt][PB20] |
| `L-lamp.call` [lamp.call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L130) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — module API in exact364a-matching tutorial3 receives spoken and nod-dispatch replies; no physical actuation inference [receipt][PB19] |
| `L-lamp.think_fast` [lamp.think_fast](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L134) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — exact module call on RC3/installed 0.1.34 returns nonempty text in 1176.257 ms; source identity verified; no separate CLI/persona-false qualification [TUTRC34][TUTRC34] |
| `L-lamp.think_slow` [lamp.think_slow](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L138) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — exact module call on RC3 returns nonempty final after one on_step output in 3004.481 ms; no CLI/weather/tool claim [TUTRC34][TUTRC34] |
| `L-lamp.move` [lamp.move](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L144) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (RF) — exact364a tutorial module call dispatches but standing pitch stays unchanged despite began/over; FT-10/RD-12 [receipt][PB21] [receipt][PB22] |
| `L-lamp.deploy` [lamp.deploy](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L150) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: one heartbeat directory deploys/runs; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.apps` [lamp.apps](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L156) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: running app listed; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.logs` [lamp.logs](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L160) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.263s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: one future stdout log received; history not tested by this API probe; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.start_app` [lamp.start_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L164) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.281s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: running state/new pid returned; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.stop_app` [lamp.stop_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L168) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.248s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: stopped state returned; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.remove_app` [lamp.remove_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L172) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.239s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — module API probe: removed true, subsequent start refused; exact helper use only, class-method contract not separately promoted [receipt][PB55] |
| `L-lamp.close` [lamp.close](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/__init__.py#L176) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.244s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — module default connection explicitly closes after live joint callback; closed flag true [RC028][RC028] |
| `L-lamp.move_counts` [lamp.move_counts](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L1238) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.222s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-lamp.client.connect` [lamp.client.connect](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L84) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.248s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — explicit client.connect to live RC, 20 services, 16.312ms [RC028][RC028] |
| `L-Lamp.__init__` [Lamp.__init__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L96) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.248s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — explicit Lamp constructor to live RC, 130 topics, 17.228ms [RC028][RC028] |
| `L-Lamp.closed` [Lamp.closed](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L178) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.255s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit property in grouped L-libcheck report; raw trace not independently inspected [SIMMAC3][SIMMAC3] | PASS —0.1.20 class API: open before context and closed after; explicit repeated close stays closed; scoped path only [REAL020][REAL020] |
| `L-Lamp.protocol` [Lamp.protocol](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L184) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.243s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit property in grouped L-libcheck report; raw trace not independently inspected [SIMMAC3][SIMMAC3] | PASS —0.1.20 class API: negotiated foxglove.websocket.v1; scoped path only [REAL020][REAL020] |
| `L-Lamp.server_info` [Lamp.server_info](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L189) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.237s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit property in grouped L-libcheck report; raw trace not independently inspected [SIMMAC3][SIMMAC3] | PASS —0.1.20 class API: lamp-bridge identity and advertised capabilities returned; scoped path only [REAL020][REAL020] |
| `L-Lamp.topics` [Lamp.topics](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L194) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.238s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: 128 topic/type entries, body/joint_states present; scoped path only [REAL020][REAL020] |
| `L-Lamp.services` [Lamp.services](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L204) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.241s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: 20 service names, apps/list present; scoped path only [REAL020][REAL020] |
| `L-Lamp.listen` [Lamp.listen](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L210) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.237s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: real five-joint messages with bounded queue1 and explicit cleanup; scoped path only [REAL020][REAL020] |
| `L-Lamp.subscribe` [Lamp.subscribe](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L227) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.253s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: real five-joint callback and context cleanup; bounded queue1; scoped path only [REAL020][REAL020] |
| `L-Lamp.latest` [Lamp.latest](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L240) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.241s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: kept five-joint body state returned; scoped path only [REAL020][REAL020] |
| `L-Lamp.publish` [Lamp.publish](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L268) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.244s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — isolated tests/rc028 nonce topic published and exact payload read back; no sensor/actuator publication [RC028][RC028] |
| `L-Lamp.call` [Lamp.call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L307) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.238s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: read-only apps/list returns a list; other service/error paths not implied; scoped path only [REAL020][REAL020] |
| `L-Lamp.think_fast` [Lamp.think_fast](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L349) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.236s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-Lamp.think_slow` [Lamp.think_slow](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L361) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.252s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — direct0.1.20 class call returns nonempty answer in2.093s and queued/working callbacks; on_step path remains waiting [REAL020][REAL020] |
| `L-Lamp.move` [Lamp.move](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L432) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.350s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-Lamp.deploy` [Lamp.deploy](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L453) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: two-file own heartbeat starts, helper/lamp/websockets imports and local connection observed; scoped path only [REAL020][REAL020] |
| `L-Lamp.apps` [Lamp.apps](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L471) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: own running record then stopped record checked; scoped path only [REAL020][REAL020] |
| `L-Lamp.logs` [Lamp.logs](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L475) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: own startup in kept history and follow stream; fresh post-restart stdout not distinguished; scoped path only [REAL020][REAL020] |
| `L-Lamp.start_app` [Lamp.start_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L480) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: stopped own app returns running with new PID; later fresh startup not separately qualified; scoped path only [REAL020][REAL020] |
| `L-Lamp.stop_app` [Lamp.stop_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L484) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: own app returns stopped, subsequent list confirms stopped; scoped path only [REAL020][REAL020] |
| `L-Lamp.remove_app` [Lamp.remove_app](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L488) | PASS — installed d9c1 library test_deploy.py executes this API/CLI with FakeApps; synthetic replies only [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS —0.1.20 class API: own app removed/absent; preexisting app names preserved; scoped path only [REAL020][REAL020] |
| `L-Lamp.close` [Lamp.close](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L492) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.243s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 class API: context exit plus explicit repeated close leaves closed true; scoped path only [REAL020][REAL020] |
| `L-Lamp.__enter__` [Lamp.__enter__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L508) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-Lamp.__exit__` [Lamp.__exit__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L511) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-Listener.__init__` [Listener.__init__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L874) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.244s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-Listener.dropped` [Listener.dropped](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L882) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.260s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit Listener.dropped in grouped L-libcheck; detailed bounds/cleanup trace unavailable here [SIMMAC3][SIMMAC3] | PASS —0.1.20 real read-only probe: queue1 with0.6s delayed consumption records7 drops [REAL020][REAL020] |
| `L-Listener.__iter__` [Listener.__iter__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L886) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 real read-only probe: iter returns same listener, next yields five-joint messages [REAL020][REAL020] |
| `L-Listener.__next__` [Listener.__next__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L889) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-Listener.close` [Listener.close](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L913) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.342s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit Listener.close in grouped L-libcheck; detailed bounds/cleanup trace unavailable here [SIMMAC3][SIMMAC3] | PASS —0.1.20 real read-only probe: context close and explicit close end iteration with StopIteration [REAL020][REAL020] |
| `L-Listener.__enter__` [Listener.__enter__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L917) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-Listener.__exit__` [Listener.__exit__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L920) | PASS — executed in exact tutorial block at recorded earlier client; historical client execution; assigned d9c1 revalidation pending [TUT][TUT] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — read-only tutorial use only; no full method contract / final-head claim [READ][READ] |
| `L-Subscription.__init__` [Subscription.__init__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L934) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.357s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-Subscription.dropped` [Subscription.dropped](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L943) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.274s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit Subscription.dropped in grouped L-libcheck; detailed bounds/cleanup trace unavailable here [SIMMAC3][SIMMAC3] | PASS —0.1.20 real read-only probe: queue1 slow callback records6 dropped messages [REAL020][REAL020] |
| `L-Subscription.close` [Subscription.close](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L947) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.353s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit Subscription.close in grouped L-libcheck; detailed bounds/cleanup trace unavailable here [SIMMAC3][SIMMAC3] | PASS —0.1.20 real read-only probe: explicit/context close; no new callback in following0.25s observation [REAL020][REAL020] |
| `L-Subscription.__enter__` [Subscription.__enter__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L951) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.364s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 real read-only probe: with returns subscription and callback runs [REAL020][REAL020] |
| `L-Subscription.__exit__` [Subscription.__exit__](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L954) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.357s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS —0.1.20 real read-only probe: context closes subscription; callback count stops [REAL020][REAL020] |
| `L-lamp.client.topic_problem` [lamp.client.topic_problem](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L1189) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.279s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — actual nonce topic accepted; invalid double-slash name rejected locally, then valid real readback [RC028][RC028] |
| `L-lamp.client.app_files` [lamp.client.app_files](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L1201) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.243s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — two-file helper payload prepared and deployed successfully; only this real-app preparation path [RC028][RC028] |
| `L-lamp.client.app_name` [lamp.client.app_name](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/client.py#L1228) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.247s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — local folder name derived as heartbeat before successful real deploy with explicit name override; no general naming claim [RC028][RC028] |
| `L-lamp.wire.client_message_data` [lamp.wire.client_message_data](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py#L30) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.249s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — wrapped original helper observed 2 calls on actual isolated-topic/app request/readback path; no exhaustive protocol or raw payload claim [RC028][RC028] |
| `L-lamp.wire.service_call_request` [lamp.wire.service_call_request](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py#L35) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.239s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — wrapped original helper observed 3 calls on actual isolated-topic/app request/readback path; no exhaustive protocol or raw payload claim [RC028][RC028] |
| `L-lamp.wire.message_data` [lamp.wire.message_data](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py#L41) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.247s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — wrapped original helper observed 2 calls on actual isolated-topic/app request/readback path; no exhaustive protocol or raw payload claim [RC028][RC028] |
| `L-lamp.wire.server_time` [lamp.wire.server_time](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py#L48) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.246s [M3HOST21][M3HOST21] | PASS — Mac 3 reports local frame from sim-message timestamp; sim emits no TIME stream [M3SIM21][M3SIM21] | FAIL (NR) — assigned d9c1 function not individually reconciled; earlier component evidence retained [GAP][GAP] |
| `L-lamp.wire.service_call_response` [lamp.wire.service_call_response](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/python/src/lamp/wire.py#L54) | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here; reported exit 0, 0.251s [M3HOST21][M3HOST21] | PASS — Mac 3 reports explicit named callable/protocol receipt; raw invocation uninspected here [M3SIM21][M3SIM21] | PASS — wrapped original helper observed 3 calls on actual isolated-topic/app request/readback path; no exhaustive protocol or raw payload claim [RC028][RC028] |

### Services (20 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `S-voice/say` [voice/say](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.839s [M3HOST21][M3HOST21] | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim [M3SIM21][M3SIM21] | PASS — spoken reply [LIVE][LIVE] |
| `S-body/mood` [body/mood](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 3.787s [M3HOST21][M3HOST21] | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim [M3SIM21][M3SIM21] | PASS — standing nod has began/over and measured arm feedback; Mirror follow reported, no independent human physical attestation [receipt][PB04] |
| `S-body/gaze` [body/gaze](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.839s [M3HOST21][M3HOST21] | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim [M3SIM21][M3SIM21] | FAIL (RF) — Mac3 laptop RC report: folded body returns sent true without movement or result; standing prerequisite now noted in tutorial7 [LAPTOPRC1][LAPTOPRC1] |
| `S-actions/call` [actions/call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.533s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-actions/tools` [actions/tools](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.840s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-skills/call` [skills/call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.829s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | FAIL (NR) — current native producer, request/response and integration receipt [GAP][GAP] |
| `S-skills/tools` [skills/tools](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.825s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-schedule/call` [schedule/call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.839s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-memory/call` [memory/call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | FAIL (RF expected) — intentional ServiceError/zero producer contact verified at d709; fixture mismatch fixed, functional memory remains closed [CURRENT][CURRENT] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | FAIL (RF expected) — status intentionally refused: memory is not open to kit; exit1/0.241s, no successful memory operation [receipt][PB59] |
| `S-eyes/who` [eyes/who](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.932s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-tasks/call` [tasks/call](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.831s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-think/fast` [think/fast](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.842s [M3HOST21][M3HOST21] | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim [M3SIM21][M3SIM21] | PASS — exact RC3 fast request returns text via verified0.1.34 service client; prior no-socket failure retained; single model request only [TUTRC34][TUTRC34] |
| `S-think/slow` [think/slow](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — actual bridge 34bb + Python 9078 + synthetic Tasks; exact final answer, one prepare/confirm [SLOW][SLOW] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — real task completion/final answer in168.162s, exit0; lifecycle queued/starting/working/finished only, progress remains FAIL in B/C/G/L rows [receipt][PB11] [receipt][PB12] |
| `S-lamp/socket` [lamp/socket](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — Mac 3 reports named synthetic service invocation; no physical/model claim; reported exit 0, 0.847s [M3HOST21][M3HOST21] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — limited-live specific status/catalog response only; old runner/base, no whole-service qualification [LIVE][LIVE] |
| `S-apps/deploy` [apps/deploy](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — one heartbeat deployed/started and emits output; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB42] [receipt][PB55] |
| `S-apps/start` [apps/start](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — heartbeat restarts and emits output; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB45] [receipt][PB55] |
| `S-apps/stop` [apps/stop](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — heartbeat stopped state observed; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB48] [receipt][PB55] |
| `S-apps/remove` [apps/remove](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — removed heartbeat absent from list; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB50] [receipt][PB55] |
| `S-apps/list` [apps/list](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — running heartbeat record returned; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB44] [receipt][PB55] |
| `S-apps/logs` [apps/logs](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/services.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — direct JSON response includes startup/stderr and14 beat lines;200-line bound untested; service via ROS client16a9, exact operation only; installed binary hash unattested [receipt][PB52] [receipt][PB51] |

### Made channels (3 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `B-camera/jpeg` [camera/jpeg](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/channels.rs) | PASS — synthetic native-event-kind frame consumed by corrected exact page; not native camera producer [TUTFIX][TUTFIX] | PASS — Mac 3 reports JPEG stream 4.8Hz and 5759-byte tutorial frame; camera/mic tutorial still fails [SIMMAC3][SIMMAC3] | PASS — corrected stream read6094 JPEG bytes; page hash matches d9c1; installed bridge hash unattested [READ364][READ364] |
| `B-think/slow/events` [think/slow/events](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/channels.rs) | PASS — paired native bridge synthetic task/store-correlated final event [SLOW][SLOW] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — scoped RC3 callback step/final evidence via installed helper following this topic; client-contract inference, not independent raw-wire capture [TUTRC34][TUTRC34] |
| `B-apps/<name>/log` [apps/&lt;name&gt;/log](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/bridge/src/channels.rs) | PASS — d9c1 native private-store app lifecycle/log test; synthetic library, separate real-library publish control [INTHOST][INTHOST] | FAIL (RF expected) — Mac 3 reports not in the sim; caught runner exit 0 is not operation success [M3SIM21][M3SIM21] | PASS — dynamic heartbeat stdout events carry line/stream/ts, bounded2s stream exits0; full cleanup/history contract not implied [receipt][PB53] |

### Integration (8 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `I-bus-json` [Bus JSON topics, rescan, kinds/latest/event and publish/readback](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 5.105s [M3HOST21][M3HOST21] | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3 [M3SIM21][M3SIM21] | FAIL (NR) — per-advertised-topic final census; 118 is an old count [GAP][GAP] |
| `I-mic1` [mic1/audio JSON+PCM forwarding](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | PASS — Mac 3 reports synthetic PCM forwarding only; reported exit 0, 1.747s [M3HOST21][M3HOST21] | PASS — Mac 3 reports simulator-produced silent PCM, not physical mic [M3SIM21][M3SIM21] | FAIL (RF) — 0 samples in limited-live observation window [LIVE][LIVE] |
| `I-mic2` [mic2/audio JSON+PCM forwarding](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | PASS — Mac 3 reports synthetic PCM forwarding only; reported exit 0, 1.955s [M3HOST21][M3HOST21] | PASS — Mac 3 reports simulator-produced silent PCM, not physical mic [M3SIM21][M3SIM21] | PASS — mic2/16000Hz/mono/S16LE640 decoded bytes; exact read-only block; no playback [READ364][READ364] |
| `I-camera-image` [camera/image native producer → JPEG channel; privacy close/regrant](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | FAIL (RF) — failed-first-write cleanup-debt probe at 9c28367 [CAM][CAM] | FAIL (NR) — target-camera lifecycle [GAP][GAP] | FAIL (NR) — target-camera lifecycle [GAP][GAP] |
| `I-product` [Developer On/Off/retry/update/reset and apps storage](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | FAIL (NR) — #9438 lifecycle source is present at 54b9af09; installed readiness/On/Off/update/reset remains unqualified [INTEGRATION][INTEGRATION] | FAIL (NR) — #9438 lifecycle source is present at 54b9af09; installed readiness/On/Off/update/reset remains unqualified [INTEGRATION][INTEGRATION] | FAIL (NR) — #9438 lifecycle source is present at 54b9af09; installed readiness/On/Off/update/reset remains unqualified [INTEGRATION][INTEGRATION] |
| `I-final` [Fresh full integration suite and clean macOS/Linux guide](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | FAIL (NR) — d9c1 host suites plus Tests9ce overlay pass; clean OS and installed/signed release unqualified; newer #9438 source is present but not qualified by that earlier host run [INTEGRATION][INTEGRATION] | FAIL (NR) — d9c1 host suites plus Tests9ce overlay pass; clean OS and installed/signed release unqualified; newer #9438 source is present but not qualified by that earlier host run [INTEGRATION][INTEGRATION] | FAIL (NR) — d9c1 host suites plus Tests9ce overlay pass; clean OS and installed/signed release unqualified; newer #9438 source is present but not qualified by that earlier host run [INTEGRATION][INTEGRATION] |
| `I-showcase` [Build, deploy, start, observe, log, stop, remove showcase programs](https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059) | FAIL (NR) — actual on-lamp showcase lifecycle [GAP][GAP] | FAIL (RF) — Mac 3 reports focus-buddy card points to missing programs/focus-buddy (exit 2); corrected showcase path reaches unsupported deploy; five local demos work with short controls, plan-evening unsupported [SIMMAC3][SIMMAC3] | FAIL (NR) — four custom team apps complete CLI lifecycle; canonical showcase set and independent physical outcomes remain unqualified; reported bridge e4a/client0.1.23, installed bytes unattested [TEAM1203][TEAM1203] |
| `I-native-current` [d709 installed-library/verdict/native-transport and bridge host gates][CURRENT] | PASS — 199 Python tests +32 native bridge tests; fmt/clippy/build/package ownership; exact recorded pairing [CURRENT][CURRENT] | FAIL (NR) — not a simulator execution [CURRENT][CURRENT] | FAIL (NR) — host-only; no device or full conformance run [CURRENT][CURRENT] |

### Runbook (20 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `H-O0` [Fill and freeze handout/version/install/starter details](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O1` [Router, same LAN, mDNS and internet](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O2` [Update assigned lamps and spare; verify running version](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O3` [Enable developer mode with landed procedure](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O4` [Open Mirror, bounded Python and visible gesture](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O5` [Label lamp/card/table and verify identity](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O6` [Cache downloads and rehearse clean laptop](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O7` [Check optional fast/slow services; memory unavailable](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-O8` [Spare swap, stop programs, update address, repeat connection](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-T0` [Python/browser and local-network permissions](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-T1` [0–2 min: join LAN, label and Mirror](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-T2` [2–5 min: venv, start-guide install, starters and LAMP](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-T3` [5–7 min: bounded latest joint-state program](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 0.080s [M3HOST21][M3HOST21] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | PASS — exact bounded latest-joints program exit0/0.25s through tunnel; only program action, not timed team/venue workflow [receipt][PB60] |
| `H-T4` [7–10 min: visible gesture, small edit and explanation](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D1` [No route to host recovery](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D2` [Slow pip download recovery](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D3` [UnknownTopic after publish/rescan](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 2.319s [M3HOST21][M3HOST21] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D4` [Unavailable fast / closed memory diagnosis](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | PASS — Mac 3 reports scoped per-row execution; raw details remain on Mac 3; reported exit 0, 5.159s [M3HOST21][M3HOST21] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D5` [Blank Mirror diagnosis](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | PASS — Mac 3 reports controlled blank-page recovery; permission-prompt branch untested; reported exit 0, 1.378s [M3HOST21][M3HOST21] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |
| `H-D6` [Which lamp identity check](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/HACKATHON.md) | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] | FAIL (NR) — runbook steps not executed; syntax/document read only [GAP][GAP] |


### Reference guide (15 rows)

| ID / frozen source action | Fake bridge | Sim | Real lamp |
|---|---|---|---|
| `RG1` [Body, senses and brains](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L7) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 2.454s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG2` [One bridge, several ways in](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L23) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 2.403s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG3` [Topics tell; services answer requests](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L53) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 0.676s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG4` [Kept values are not event history](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L70) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 0.955s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG5` [A received value is not proof of freshness](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L86) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 0.615s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG6` [Real lamp and simulated lamp](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L102) | FAIL (NR) — Mac 3 reports sim execution outside HOST scope; reported exit —, —s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG7` [Laptop program or lamp app?](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/concepts.md#L125) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 12.446s [M3HOST21][M3HOST21] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] | FAIL (NR) — source/examples read; complete section walkthrough unrecorded [REFDOC][REFDOC] |
| `RG8` [CLI setup: LAMP, lm --help and lampctl alias](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/cli.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 0.424s [M3HOST21][M3HOST21] | FAIL (NR) — documented contract; complete exact-section walkthrough unrecorded [REFCLI][REFCLI] | FAIL (NR) — documented contract; complete exact-section walkthrough unrecorded [REFCLI][REFCLI] |
| `RG9` [CLI output, --json, exits0/1/2/3 and local Ctrl-C limits](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/cli.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 2.187s [M3HOST21][M3HOST21] | FAIL (NR) — documented contract; complete exact-section walkthrough unrecorded [REFCLI][REFCLI] | FAIL (NR) — documented contract; complete exact-section walkthrough unrecorded [REFCLI][REFCLI] |
| `RG10` [Read 143 topic entries (declared/observed/bridge-made union); 66 shared-type sections separate; distinguish synthetic/live examples](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/topics.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 21.290s [M3HOST21][M3HOST21] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] |
| `RG11` [Read 20 service request/response entries](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/services.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 1.589s [M3HOST21][M3HOST21] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] |
| `RG12` [Generate reference: python3.12 dev/reference/gen.py](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/README.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 13.044s [M3HOST21][M3HOST21] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] |
| `RG13` [Check reference: python3.12 dev/reference/gen.py --check](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/README.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 1.328s [M3HOST21][M3HOST21] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] |
| `RG14` [Read-only example capture with explicit lamp URL](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/README.md) | PASS — Mac 3 reports reference-guide check with local synthetic fixtures; raw per-cell details remain on Mac 3; reported exit 0, 9.673s [M3HOST21][M3HOST21] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] | FAIL (NR) — exact reference workflow not executed in this receipt [GAP][GAP] |
| `RG15` [Execute topics.md introductory Python block (lines5–12)](https://github.com/autonomous-ai/lampOS/blob/54b9af09ad5d04fa550a256f2faed28bea0d1968/lampOS/dev/reference/topics.md#L5) | FAIL (RF) — reviewer executed exact frozen94a block with isolated installed836d wheel: import lampos raises ModuleNotFoundError before connect; host-only, no bridge contact [reference failure][REFINTRO] [exact-freeze review][COVHOLD] | FAIL (NR) — exact reference program not run on sim; host import failure does not qualify this environment [reference failure][REFINTRO] | FAIL (NR) — exact reference program not run on real lamp; no connection/physical outcome inferred [reference failure][REFINTRO] |

## Completeness check

| Inventory | Rows |
|---|---:|
| Guide | 33 |
| Tutorials | 28 |
| Recipes | 8 |
| CLI | 17 |
| Library | 63 |
| Services | 20 |
| Made channels | 3 |
| Integration | 8 |
| Runbook | 20 |
| Reference guide | 15 |
| **Total** | **215** |

There are **645 explicit cells**: 415 scoped PASS, 160 FAIL (not-run/unverified), 69 FAIL (reproduced, including expected refusals), and 1 WAIT (named producer dependency). Historical and current receipts are distinguished above; these are not final-stack PASS totals. This is an inventory count, not code-line coverage.

The census was checked against: all eight README section/action groups and its summary table; every `### N.` task in all nine tutorial files; the eight numbered recipe cards matched one-to-one to Python filenames; every CLI `command(...)` declaration including loop-generated start/stop/rm; Python AST definitions and exported move_counts; all20 `Service::ALL`/name mappings, including six apps services; both fixed `MADE_TOPICS` entries and dynamic `Source::AppLog` / `add_made` app-log family; the original tutorial task headings, Python AST and CLI declarations at d9c1. The current 54b9af09 census preserves the unchanged Python/CLI implementation and checks the revised tutorial headings and line anchors separately. The runbook's seven organiser checkboxes plus handout/spare procedure, team preparation/four timed stages, and six troubleshooting rows are also included. Dynamic ordinary bus topics are not incorrectly counted as bridge-made channels. RG15 separately inventories execution of the reference topics introduction; RG10 inventories reading the143-entry declared/observed/bridge-made union, with66 shared-type sections counted separately.

All 28 tutorial task IDs, 8 recipe IDs, 17 command names, public function IDs, 20 service names and 3 made-channel names must be unique. Each row has exactly three status/link cells. The three old committed read-only page SHA256 values matched ccbb, but its page7 receipt is now explicitly superseded. All three newer persona receipt hashes were independently matched to10846, including the changed camera block. The seven concepts sections and CLI setup/output were added; its17 command sections map one-to-one to C rows. The completed persona batch adds only mapped observations, verifies the03/04/06 saved scripts byte-for-byte against364a, and preserves progress/pitch failures. Whitespace, unique rows, linked cells, source anchors and sole-file worktree scope were checked after reconciliation. All first-column code/document source links now use 54b9af09; changed tutorial line anchors were recalculated. READ364 hashes qualify the historical tutorial source; current yaw evidence is separate. The publication owner ran the combined host suites and recorded INTHOST; no complete real-device or signed-release run is inferred.

## Final-stack gate

**Current integration source: `54b9af09ad5d04fa550a256f2faed28bea0d1968`. Earlier combined host gates passed at 94a165c with Tests9ce; unchanged component paths and new tutorial checks are documented above. Hosted matrix, final train/signed release and installed-stack qualification remain pending. #9438 developer lifecycle source is included; its installed behavior remains unqualified.** Record installed manifests/binary hashes, Python provenance, Mirror assets and app runtime imports against this source; then separately record the train/signed release once available. Rerun each relevant row against that same stack, including the omitted browser/physical steps. Do not carry forward older PASS labels as final qualification. Refresh the source census when the assigned integration head changes its surface; preserve this freeze and link a new one. The publication owner handles the remaining live/CI runs and publication.

[PLAN]: https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349276059
[TRAIN]: https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349332396
[HOST]: https://github.com/autonomous-ai/lampOS/pull/9430#issuecomment-7349247574
[MEM]: https://github.com/autonomous-ai/lampOS/pull/9430#issuecomment-7349487676
[LIVE]: https://github.com/autonomous-ai/lampOS/issues/9421#issuecomment-7348229407
[TUT]: https://github.com/autonomous-ai/lampOS/blob/ccbbd88c5519395b5f36ccb41cef6a21d25c7de0/lampOS/dev/tutorials/VERIFICATION.md
[READ]: https://github.com/autonomous-ai/lampOS/blob/ccbbd88c5519395b5f36ccb41cef6a21d25c7de0/lampOS/dev/tutorials/evidence/read-only-20261202.json
[COOK]: https://github.com/autonomous-ai/lampOS/issues/9418#issuecomment-7349238125
[COOK2]: https://github.com/autonomous-ai/lampOS/pull/9429#issuecomment-7349486606
[SIM]: https://github.com/autonomous-ai/lampOS/issues/9435#issuecomment-7349341630
[SIM2]: https://github.com/autonomous-ai/lampOS/pull/9444#issuecomment-7349446483
[CLI]: https://github.com/autonomous-ai/lampOS/issues/9443#issuecomment-7349422009
[PY]: https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7349541122
[PUB]: https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7349269414
[SLOW]: https://github.com/autonomous-ai/lampOS/pull/9433#issuecomment-7349243755
[NATIVE]: https://github.com/autonomous-ai/lampOS/pull/9431#issuecomment-7348951530
[RUNBOOK]: https://github.com/autonomous-ai/lampOS/pull/9441#issuecomment-7349170882
[CAM]: https://github.com/autonomous-ai/lampOS/pull/9426#issuecomment-7349588093
[MIRROR]: https://github.com/autonomous-ai/lampOS/pull/9432#issuecomment-7348506978
[PRODUCT]: https://github.com/autonomous-ai/lampOS/pull/9438#issuecomment-7349223110
[GAP]: #receipt-gaps
[FINAL]: #final-stack-gate
[SIMNEW]: https://github.com/autonomous-ai/lampOS/issues/9435#issuecomment-7349638555
[PERSONA]: #persona-receipt
[FTLINK]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S7-links.txt
[FTNOD]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S2b-nod-joints.txt
[FTMOVE]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S5c-move-joints.txt
[CURRENT]: https://github.com/autonomous-ai/lampOS/pull/9430#issuecomment-7350107982
[CURRENTLOG]: /Volumes/LampSSD/tests/9430-current-integration/tests-complete.log
[TUTHOLD]: https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7349991517
[TUTFIX]: https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7350131608
[TUTNEW]: https://github.com/autonomous-ai/lampOS/blob/10846defd49608a9e50262cc8e848284e17a361c/lampOS/dev/tutorials/VERIFICATION.md
[QUIET]: https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7349797633
[GUIDENEW]: https://github.com/autonomous-ai/lampOS/blob/836d95399ac2023008561cf32dda5871f41decc8/lampOS/dev/README.md
[REFDOC]: https://github.com/autonomous-ai/lampOS/pull/9446
[REFCLI]: https://github.com/autonomous-ai/lampOS/blob/577e1c2d0139fb45fa55a91e2276ee1c71906ce9/lampOS/dev/cli.md
[REFREAD]: https://github.com/autonomous-ai/lampOS/pull/9446#issuecomment-7350053487
[LIVENEW]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T00-readonly-report.json
[LIVEPAGE]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T07c-camera-mic-fixed-page.txt
[LIVEVERIFY]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T00-verify-readonly.txt
[BUGS]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/BUGS.md
[QUIETFIX]: https://github.com/autonomous-ai/lampOS/pull/9427#issuecomment-7350187247
[TUTFINAL]: https://github.com/autonomous-ai/lampOS/blob/364a14510cfb6c505b17c3946212fa6d23726a29/lampOS/dev/tutorials/VERIFICATION.md
[INTEGRATION]: https://github.com/autonomous-ai/lampOS/tree/54b9af09ad5d04fa550a256f2faed28bea0d1968
[READ364]: https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7350310167
[APPS]: https://github.com/autonomous-ai/lampOS/pull/9447

[INTHOST]: https://github.com/autonomous-ai/lampOS/pull/9430#issuecomment-7350538129

[FTREPORT]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/REPORT.md
[RDREPORT]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/REPORT.md
[PB01]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/find-seconds-json.txt
[PB02]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/find-sendto-probe.txt
[PB03]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R3-standing-first-nod.txt
[PB04]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R3-standing-first-nod-joints.txt
[PB05]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S2c-lm-doctor.txt
[PB06]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S3a-lm-mirror.txt
[PB07]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/mirror-read-console.txt
[PB08]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/mirror-publish-console.txt
[PB09]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S3b-lm-ls-services.txt
[PB10]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S3d-lm-hz-joints.txt
[PB11]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/w10-slow-steps.txt
[PB12]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/w09-events-during.txt
[PB13]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R4-standing-lm-move.txt
[PB14]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R4-standing-lm-move-joints.txt
[PB15]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S6d-sim-voice-heard.txt
[PB16]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/INT-links.txt
[PB17]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T01-1-mirror.txt
[PB18]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T01-2-install.txt
[PB19]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T03-services.txt
[PB20]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/T04-publish.txt
[PB21]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R5-standing-tutorial-06.txt
[PB22]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R5-standing-tutorial-06-joints.txt
[PB23]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S6g-sim-tutorial-06.txt
[PB24]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/S6g-sim-t06-joints.txt
[PB25]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R6-standing-new-gesture.txt
[PB26]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/R6-standing-new-gesture-joints.txt
[PB27]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C4-new-gesture.txt
[PB28]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C5-sound-light.txt
[PB29]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C5-light.txt
[PB30]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C8a-record.txt
[PB31]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C8b-replay.txt
[PB32]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C8c-replay-watch.txt
[PB33]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/C8d-mirror-replay.txt
[PB34]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/p16-echo-sees-mirror.txt
[PB35]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/p12-pub.txt
[PB36]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/p11-echo-sees-pub.txt
[PB37]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/s01-actions-tools.txt
[PB38]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/f10-fast-plain.txt
[PB39]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b23-move-yaw.txt
[PB40]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b21-body-watch-yaw.txt
[PB41]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b22-mirror-watch-yaw-console.txt
[PB42]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA02-deploy.txt
[PB43]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA06-logs-follow.txt
[PB44]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA03-apps.txt
[PB45]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA14-start.txt
[PB46]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA15-logs-after-start.txt
[PB47]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA11-stop.txt
[PB48]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA12-apps-stopped.txt
[PB49]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA18-rm.txt
[PB50]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA19-apps-after-rm.txt
[PB51]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA05-logs-default.txt
[PB52]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA10-call-apps-logs.txt
[PB53]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dA07-logs-json.txt
[PB54]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/t03-library-think.txt
[PB55]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/dB19-library.txt
[PB56]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b05-gaze-face.txt
[PB57]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b06-gaze-none.txt
[PB58]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/b01-body-watch.txt
[PB59]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/ros-dev/evidence/s05-memory-refused.txt
[PB60]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/first-timer/evidence/H1-runbook-read-one-value.txt

[REFINTRO]: https://github.com/autonomous-ai/lampOS/pull/9449#issuecomment-7350391757
[COVHOLD]: https://github.com/autonomous-ai/lampOS/pull/9456#issuecomment-7351040656

[YAWREAL]: https://github.com/autonomous-ai/lampOS/pull/9445#issuecomment-7351113106

[YAWVERIFY]: https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/VERIFICATION.md
[YAWSIM]: https://github.com/autonomous-ai/lampOS/blob/bbff0d3b72a8b78216bfc20f65e2d2bdcdbccc0c/lampOS/dev/tutorials/evidence/yaw-sim-20261202.json

[SIMFT10]: https://github.com/autonomous-ai/lampOS/issues/9435#issuecomment-7351143634

[TEAM5]: https://github.com/autonomous-ai/lampOS/pull/9460#issuecomment-7352326965
[TEAMREPORT]: /Users/autonomous/lamp-tools/lamp-sdk/e2e/team/REPORT.md
[INSTALL017]: https://github.com/autonomous-ai/lampOS/blob/60bd72ec3d3bae90f07103e930505b43e9da7380/lampOS/dev/tutorials/evidence/install-readonly-20261202.json

[REAL020]: evidence/20261203-real-020/identity.json

[SIMMAC3]: evidence/20261203-mac3-sim/report.md

[M3HOST21]: evidence/20261203-mac3-batches/host-report.md
[M3SIM21]: evidence/20261203-mac3-batches/sim-report.md

[REAL023]: evidence/20261203-real-023/receipts.json

[TEAM1203]: evidence/20261203-team-lifecycle/summary.json

[RC028]: evidence/20261203-rc028/manifest.json

[LAPTOPRC1]: evidence/20261203-mac3-laptop-rc1/report.md

[TUTRC32]: evidence/20261203-tutorial-rc032/report.md

[MIRRORRC2]: evidence/20261203-mirror-rc2/report.md
[TUTRC34]: evidence/20261203-tutorial-rc034/report.md

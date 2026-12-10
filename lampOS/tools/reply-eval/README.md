# Reply evaluation (#9695)

Offline preparation and scoring for Third's two goals. It does not call a model,
record a room, play speech or connect to a lamp. Node 20 or newer; no packages.

The [rubric](RUBRIC.md) is part of the frozen evidence. The implemented checks
reuse [answer-review accounting](../../docs/voice-eval-answer-review.md): playback
completion is not correctness, and an absent judgment is not a pass. Character
comes from [the shipped instruction](../../deploy/character/lamp.txt), whose exact
run-time hash the holder must record. This tool adds the three-way quality rubric,
blind comparison and separate human result; it does not replace voice-eval's
capture/turn attribution checks.

The current [200-request freeze](data/README.md) and [holder handoff](COLLECTION.md)
are ready for collection planning. No measured baseline is included.

## Prepare and freeze

The corpus is `reply-eval-corpus/1`: 200 requests, two slots of 100, each with 20
facts, 20 context, 20 uncertainty, 20 tools and 20 social requests. Each request
has `id`, `slot`, `category`, `prompt`, `context` (prior spoken user turns),
`expected` (judge-only criteria), `length_rule`, `source_ref`, and `author`.
The top level names `source_policy`, `approval_ref`, `curator`, `sources` (URL,
licence, SHA-256), `lamp_baseline_build: "18217"`, `comparator: null` until access is verified, and two
non-author `judges` (`id`, `kind`, `non_author`, `assignment_ref`). An author cannot
be one of those judges. Public data and authorised authored prompts are labelled
separately; a source field is an attribution, not a consent certificate.

Reproduce public selection from the source files with:

```sh
node lampOS/tools/reply-eval/sample-public.mjs /tmp/nq-open.dev.jsonl /tmp/squad-dev-v2.json /tmp/public-selection
```

The script uses fixed SHA-256 rank sampling and disjoint held-out/development
IDs. It writes provenance, filters and exact source hashes. It preserves source
questions and paragraphs; only the spoken context wrapper and judge criteria
are added. Public-source licences and attributions travel with those outputs.
The independently authored lamp questions complete the set before freezing.

```sh
node lampOS/tools/reply-eval/eval.mjs freeze-requests /tmp/corpus.json lampOS/tools/reply-eval/RUBRIC.md /tmp/requests.json
# After one synthetic access probe pins the effective comparator:
node lampOS/tools/reply-eval/eval.mjs bind-comparator /tmp/requests.json /tmp/comparator.json /tmp/frozen.json
```

A new output is required. Do not edit a frozen manifest: make a new version and
say why. Do not tune against the held-out questions or publish the private answer
key with reviewer packets. Keep replies and panel data outside the repository.

## Collect and prepare blind packets

A holder supplies a collection JSON with the manifest's `sha256` as
`manifest_sha256`, `phase` (`baseline` or `candidate`), and two `lamps`:
`slot`, `id`, `build`, `config_sha256`, `holder_receipt`. The comparator object
must equal the frozen comparator. Baseline lamps must match their manifest's `lamp_baseline_build`. The original
manifest remains `18217`; the [physical run sheet](PHYSICAL-RUN.md) derives a
separate `18263` freeze after the PM's stable change. For a host-only run, set `scope: "host_typed"`
and an explicit `scope_note` naming the typed path and deviations. Its two slot
records describe planned slots, not two physical lamps; reports use
`quality_by_slot` and `preference_by_slot`, leave their `by_lamp` fields null,
and never certify the spoken goal. A request-only
freeze accepts Lamp records with `comparator: null`, so quality collection and
scoring can proceed before comparator access. It rejects comparator records.
When binding the comparator later, retain those exact first-attempt records and
receipts; update the collection manifest reference and add comparator records.

`records` has at most one first attempt per request/system. Each contains
`request_id`, `system` (`lamp` or `comparator`), `status` (`complete`, `miss`,
`cutoff`, `error`), `reply` (exact spoken transcript, empty for silence),
`observed_facts` (neutral observed tool outcomes), `evidence_ref` and
`evidence_sha256`. An absent record becomes `not_run`, never a silent failure or
a fabricated reply. Preserve original artifacts; checksums cannot authenticate
an invented receipt. The holder confirms the transcript matches actual output.

```sh
node lampOS/tools/reply-eval/eval.mjs pack /tmp/frozen.json /tmp/collection.json /tmp/blind-run
```

For quality only, pass `/tmp/requests.json` to `pack`; unrun comparator entries
stay explicit and cannot earn preference credit. The human form never serves a
pair with an unrun attempt: it stays in the 200 as `missing`, earns no win, and
the report keeps `collection_complete: false` and `target_met: false`, so such a
panel is a measurement, never a goal verdict (#9695, 9 Dec). It refuses only a
packet with no pair that is both collected and not withheld, so a packet whose
collected pairs are all withheld no longer opens with empty sessions.

The new directory is private (0700); files are 0600. `private.json` keeps source
identities and the random key. Give judges only `packet.json` and their own
`review-1.json` or `review-2.json`. The packet pools and shuffles 400 anonymous
answers and 200 pairs; Lamp is on each side 50 times per lamp. No judge, build,
lamp, model, source-reference or capture metadata is copied to the packet.
Natural self-identification inside an unchanged answer can still reveal identity;
the judge must flag it. This is not a guarantee of successful blindness.

Each review binds its packet digest and assigned judge. Fill every answer's
three booleans, `identity_known` and reason; each pair's `preferred`
(`left`, `right`, `tie`, `neither`), `identity_known` and reason. Blank template
entries remain unreviewed. Duplicate/unknown IDs, repeated judge identities and
changed packets are refused.

```sh
node lampOS/tools/reply-eval/eval.mjs score /tmp/blind-run/private.json /tmp/review-1.json /tmp/review-2.json /tmp/proxy-score.json
```

Quality and preference keep all planned requests in the denominator. An unbound
or partially unrun comparator makes source identities inferable from status:
quality scores are explicitly provisional/unblinded and cannot certify the goal
until both arms are collected and judged in a fresh pooled packet. The standalone
human report also refuses a goal verdict when any planned arm remains unrun. Agent
votes produce `agent_or_mixed_proxy` and a null human-goal verdict. Wilson
intervals are descriptive over these fixed questions, not evidence of independent
sampling or generalisation. Candidate and baseline runs stay separately labelled.

## Human page

Before opening a real panel, create a private screening ledger bound to the exact
bundle. This command makes **pending** rows, never automatic clearance:

```sh
node lampOS/tools/reply-eval/privacy.mjs template /tmp/blind-run/private.json /tmp/privacy.json
```

For each of the 200 pairs, read both unchanged replies against the public or
synthetic question and context, locally. Mark `disposition: "clear"` with
`reason_code: "public_synthetic"`, or withhold the **whole pair** with reason
`personal` or `ambiguous`. Never redact into a better answer, replace a reply,
call an external model to screen it, or treat a keyword check as clearance.
Record `reviewer`, UTC `reviewed_at`, a different `confirmer`,
`confirmer_non_author: true`, UTC `confirmed_at` and `approval_ref`. The holder or
other non-author confirms the actual export; these fields record an attestation,
not authenticated identities or proof that a person inspected the words.

All 200 decisions and confirmations must be present. Changed bundle/pair hashes,
pending decisions, missing confirmations and reuse of a ratings directory under
a different privacy receipt are refused. The receipt and original private bundle
stay local and unchanged during a session. Do not give the original packet to a
rater; only the screened HTTP session is this export boundary. Separate judge
packet exports still need their own privacy clearance.

Withholding removes both replies and their prompt from the assigned session. It
never moves another pair into their place, reveals a reason, accepts a vote for
the pair, or changes the 200-request denominator. Reports show `withheld_pairs`
and include those pairs in `missing`; they cannot satisfy the existing complete
coverage requirement. Unrun pairs are left out the same way (`unrun_assigned`
in the session), whether or not they are also marked withheld. Receipt hashes bind saved votes as well as the original packet.
This does not authorize mixed-build collection or establish two physical lamps.

Start on loopback for a host check after completing the synthetic fixture's
privacy receipt (never mark real replies clear just to test the page):

```sh
node lampOS/tools/reply-eval/human.mjs serve /tmp/blind-run/private.json /tmp/panel-ratings /tmp/privacy.json
```

For the agreed office session, the operator may bind `0.0.0.0` after the privacy receipt
argument and give the phone the host's LAN address, port 8895. No public hosting,
accounts, names, analytics or third-party scripts. The office panel organiser
assigns seven distinct people links `/?rater=1` through `/?rater=7`, records that
count separately, and never lets an agent submit a human vote. A numbered link
reduces accidental session selection; it is not authentication. Keep each link
with its assigned person.

The form hides its introduction during rating and keeps choices and Save at the
bottom. The header shows the assigned rater and saved count. Human A/B sides are
independently shuffled for each pair/rater, stable on reload, using a keyed digest
of the private bundle. Scores map those displayed choices back before counting
wins or secondary agreement. Random IDs, order and the page timer carry no model
identity or generation timing. Unchanged replies may still identify their source;
raters must flag that.

The form shows up to 30 assigned pairs after withholding and leaving out unrun pairs, saves each choice before advancing, and resumes saved
votes after reload. Duplicate submissions cannot overwrite a vote. The API
serves only anonymous fields and assigned saved votes, never the private key.
Only a same-origin JSON POST can submit. Ratings are written to separate 0600
files bound to the packet. Timing is browser-reported page-open elapsed time, not
proof that the person read every word. Ten minutes is a pilot target, not a
measured result yet. Browser rendering and phone interaction remain unverified
when the computer-use browser host is unavailable. Stop the server after the session.

```sh
node lampOS/tools/reply-eval/human.mjs report /tmp/blind-run/private.json /tmp/panel-ratings /tmp/privacy.json
```

## Host gate and limits

```sh
node --test lampOS/tools/reply-eval/*.test.mjs
node --check lampOS/tools/reply-eval/form.js
```

Fixtures are synthetic. Tests cover failure denominators, judge independence,
blind-field whitelisting, balanced sides, immutable packet binding, missing votes,
per-lamp thresholds, proxy/human separation and form persistence. They establish
neither baseline, actual model access, physical collection, human preference nor
a ten-minute panel completion. Lamp rows remain separate and holder-authorised.

# Updating pai on a lamp

> The updater `lamp-update` keeps its original program name, paths and settings.

Task 45 ([#737](https://github.com/autonomous-ai/physical-ai/issues/737), the
second builder, proposal `second-P5`). Until now a lamp took new lampOS
software only when the first builder copied binaries to it over SSH from
the office Mac (`~/lamp-4ace-v2-deploy-20261012/*_deploy.sh`). This is the
simplest version that works end to end ("wide first, deep later"):

- CI can sign and publish a tested push of `main` as a GitHub
  release. Publication is disabled until the owner supplies the real key
  and explicitly enables the workflow below.
- `lamp-update` (`crates/update`), its own process with its own unit and
  records, learns of a newer build, fetches what changed, checks the
  signature and every SHA-256, installs each part beside the old one,
  switches at a quiet moment, watches each part for a minute, and puts the
  previous build back by itself if a part is not well.

**Apply is off by default on the command line.** Nothing changes on a lamp
until `lamp-update` is installed there, and then nothing is written until
`--apply on` is given: with `--apply off` (the command's default) it reads the
channel and says what it would do, and writes nothing, not even its own
records. A test shows it
(`without_apply_nothing_is_written_and_what_would_change_is_said`: every
file under the lamp's root byte for byte the same, and systemd not asked).
It publishes nothing on the bus at any setting, and with `--apply off` it
does not even subscribe. The product unit already passes `--apply on`.
The separate `LAMP_UPDATE_SELF`, `LAMP_UPDATE_MODELS` and `LAMP_UPDATE_IMAGE`
switches remain off unless set to `on`. Explicit `LAMP_UPDATE_APPLY=off`
also stays off; an absent apply switch can inherit the authenticated
managed-product default described below. The product unit sets
`LAMP_UPDATE_SELF` and `LAMP_UPDATE_APPLY` since 25 Oct, and
`LAMP_UPDATE_MODELS` since 4 Nov (same-voice step 2, below). With
`LAMP_UPDATE_MODELS` not set at all, the models switch file a round
carries, `/etc/lampOS/models.env`, decides it instead ("Models in the
manifest"); image files remain separate. The lamp trials below do not enable them elsewhere.

## Keeping installed files compatible across repository moves

The updater compares complete files, including comments. A source rename can
therefore make a unit look different on the lamp even when systemd would run
the same commands. Some installed comments, skill references and schema IDs
still use historical paths for this reason. Resolve those references against
the source tree of build 21233, commit `0fc31b4f00`.

The PR report compares the proposed merge with two signed builds, stable
and the latest published `main` build on `lampos-lamp-voice`. The PR column
compares it with the merge commit’s first parent. Changes introduced by
this PR appear first, followed by differences already on the base branch.
An asterisk marks a source outside that build’s signed inventory.

From `os/`, run `cargo test --locked -p pai-update --test stable_writes` and
`cargo test --locked -p pai-update --lib the_github_stable_feed_moves`.
The fixtures in `crates/update/tests/fixtures/21233` come from the stable
install tables, the publisher, the script generators for all six combinations
of skills, tasks and the shared agent path, the staged Python files, and a
test migration from the GitHub feed. The published skills bundle and the
83 published unit files were checked against the signed release manifest.

A lamp may already have installed Codex or Claude from 21365. The updater
recognizes each exact 21365 wrapper as a previous version and refreshes it to
the 21233 bytes without reinstalling the package. A locally edited wrapper
still fails the ownership check and is left alone.

The CDN migration drops the retired switch name from its drop-in (#10932).
The skill schema title says PhysicalAI (#10971). The skills bundle includes
the question “what can you do?” in the `faq` skill’s `when:` line (#10682).
The installer and bundle omit five disabled trials (#11243). The 71 files
retained from the previous 84-file bundle are byte-identical. Removing
the five skills without a trigger (#11244) leaves 59 files. Only
`faq/knowledge.md` changes to describe the remaining nudges, and
`welcome-back`'s `SKILL.md` gains its moment sentence (#10683). `light-out`'s
comment change (#11135) left the bundle with it. The published
skills service keeps its historical comment to avoid a unit rewrite.
The test checks the original and installed bundles against separate SHA-256
digests.

The eyes' known files are retired (#10686, #10152): `pai-eyes.service` (the
product's and lamp-4ace's) drops `--known-file`, `pai-cloud.service` drops
`PAI_CLOUD_KNOWN_FILE` and its comment, and `pai-skills.service` (both) loses
`PAI_SKILLS_KNOWN_FILE` (`stable_writes.rs`, `EDITED`). lamp-4ace's is given
`PAI_EYES_WHO_SOCKET` in its place; the product's was too, until the who
socket went (below), and now has neither. An older binary on a newer unit, or a newer
one on an older unit, takes the line it does not know or misses one it does
not need, as updates.md's one-build-apart rule asks.

The app's photo of a person comes to the eyes in parts on the bus's
`eyes/photo` (#10152): the folder pai-cloud and the eyes shared,
`/run/pai-photos`, goes from `pai.conf` and from every unit that named
it (`pai-eyes` drops `--photo-dir` and its comment's words for it,
`pai-cloud` drops `PAI_EYES_PHOTO_DIR`, the folder from `ReadWritePaths=`
and its comment's words for the eyes' `--photo-dir`, `pai-bridge`,
`pai-npu` and `pai-seen` drop it from `InaccessiblePaths=`, and
`pai-bridge`'s comment no longer names the photos). A newer pai-eyes takes an older unit's `--photo-dir`
once and ignores it. An older pai-eyes serves no `eyes/photo`, so a newer
pai-cloud's parts reach nobody and the app is told the eyes did not answer.
A newer pai-eyes answers an older pai-cloud's file ask `photos_off`, told as
the eyes don't take photos; and an older pai-cloud writes into a folder that
is no longer made (its write fails) and is told the photo could not be
handed on.

The eyes' who socket is gone (#10152): every caller asks the eyes on the
bus. `pai-cloud.service` and `pai-skills.service` (the product's) drop
`PAI_EYES_WHO_SOCKET` and its comment, as nothing reads them now; an
older pai-cloud or pai-skills on a newer unit knows nobody. pai-eyes'
`--who-socket` and the voice's `PAI_EYES_WHO_SOCKET` stay for one build:
an older pai-eyes will not start with the recogniser and without the
flag, and a newer one takes it once and ignores it; the voice reads the
variable as its on-switch alone. lamp-4ace's units stay as they are: its
pinned binaries take them.

The product units `pai-eyes.service` and `pai-npu.service` each add `,gaze`
to `PAI_EYES_NPU` and a comment (#10797). The test applies just those edits
to the historical units before comparing them. While the Store lacks the
`gaze/` model, pai-npu retries after 30 seconds and doubles the delay up to
30 minutes. The eyes use the face mesh alone. Returning to 21233 restores
its units without `,gaze`.

The same two units then add `,expression` after `,gaze`, each with its own
comment after the gaze's (#10790). The test applies just those edits too.
While the Store lacks the `expression/` model, pai-npu answers the op
`unavailable` and retries the fetch after 30 seconds, doubling the delay up
to 30 minutes; the eyes ask again every 5 minutes, and their seems read is
Blendshape V2's alone. Returning to 21233 restores its units without
`,expression`.

The same two units then add `,activity` after `,expression`, each with its
own comment after the expression's (#10814). The test applies just those
edits too. While the Store lacks the `activity/` model, pai-npu answers the
op `unavailable` and retries the fetch after 30 seconds, doubling the delay
up to 30 minutes; the eyes ask again every 5 minutes and make no activity
read meanwhile. Returning to 21233 restores its units without `,activity`.

pai-npu's unit takes no `--socket` and pai-control's comment names the
bus's `npu/app` instead of `npu.sock` (#10152: `npu.sock` moved onto the
bus). The test applies just those edits (`stable_writes.rs`, `CHANGED`)
after the edits above.

`pai-cloud.service` runs without setup's account (#11536, #10751: a robot
set up on the network it is already on runs the agents' forwarder alone,
with the voice's key). It loses its `ConditionPathExists` on setup's
account, with a comment saying why, and gets an empty `account` credential
(`SetCredential=account:\n`) that pai-cloud reads as none. Its
`ExecStartPre` stops os-server only when setup's account is there. The test
applies just those three edits (`CHANGED`). Returning to 21233 restores its
unit, which again needs the account.

For a future intentional change, review the exact difference and
its effect on updates and recovery. Keep the historical fixtures unchanged.
A passing comparison alone does not prove a downgrade on a lamp.

## What exists and what we take

The unwired [private before-image bundle](writer-preimages.md) preserves bounded
ordinary captures as immutable, versioned bytes, with fixed-name durable
publication in an existing private directory. This adds no live write, apply
admission, restoration or helper bootstrap. Unknown semantics retain bytes
and refuse; content identity does not authenticate the caller.

The unwired [setting-file observer](writer-file-observation.md), a #3689
prerequisite, provides bounded read-only descriptor observations for a
future independent writer guard. It grants no path authority and performs
no settings write, helper refresh or restoration.

### V1's OTA, in the form of the V1 verdicts

Read for this task: `docs/bootstrap-ota.md` (sections 1, 2, 4 and 5) and
`system/bootstrap/{security.go,rollback.go}` in the parent repository, on
2026-10-14. These rows add to GO-3.4 to GO-3.7 of
[v1-verdicts.md](v1-verdicts.md); the sheets themselves were not re-read.

| Sheet | What it is, in a few words | Verdict | Why | Where it belongs in V2 | State in V2 |
|---|---|---|---|---|---|
| GO-3.5 | The signed feed: an `autonomous-ota/v1` envelope, Ed25519 over the exact payload bytes, the public key given at setup and never read from the feed, a key fingerprint (first 16 hex of its SHA-256) | `rebuild from the idea` | Right, and small. Taken: Ed25519 over the manifest's exact bytes, one envelope so the two are always read together, a local key, the fingerprint. Not taken: the unsigned "legacy" mode and the unsigned top-level copy kept for old workers (`security.go`: "Compatibility feeds keep legacy top-level entries"); here an unsigned build is never one. Added: a sequence that only goes up, which V1's envelope lacks, so an old signed manifest cannot be played back | `lamp-update` | built |
| GO-3.5 | Each cycle downloads a new updater script and runs it after `bash -n` (`updater_refresh.go`) | `ignore` | Code fetched and run is a second, unsigned path. `lamp-update` runs nothing it fetches but the parts' binaries, each named by its SHA-256 in a signed manifest | Nowhere | none |
| GO-3.4 | `min_version` floor beside `version`; `software-update KEY` over SSH ignores the floor | `ignore` | A channel replaces it: the lamp follows the newest build of one branch, and a build is tried by hand from a folder on the lamp (`--channel-url file:///...`), not by a second number | Nowhere | none |
| GO-3.4 | `rollback_versions`: the version a rollback removed is skipped by later polls until another is published | `rebuild from the idea` | Taken as "refused builds": a put-back blocks the build except for the bounded retries below. A switch cut short is put back but tried again, and refused only on its third cut-short in a row (#6266). A refusal because a part was held by a passing local state (`held`) gets one more try after 24 hours or on another boot, and is final after that; a failed start can get one more switch after a healthy restoration. A refusal is said to the app (`update.status`'s `refused`, by a fixed reason: `cut_short`, `held`, `part_unwell`, `other`) and an owner retry cannot renew the startup allowance | `lamp-update`, `state.json` | built |
| GO-3.4 | State written to a temporary file, synced, renamed; a corrupt state kept aside as `state.json.corrupt-<time>` and begun again, its key paths marked as once written (#1263) | `rebuild from the idea` | Taken as it is, for every record, with the folder synced too | `lamp-update`, `records.rs` | built |
| GO-3.4 | `componentInstalled`: a component the device does not have is not updated | `rebuild from the idea` | Taken: only parts with a unit installed on this lamp are updated; a binary the build carries and the lamp does not run is not fetched | `lamp-update` | built |
| GO-3.6 | Five safeguards "learned the hard way" (`bootstrap-ota.md`, "Invariants") | `take the cases` | (1) One run at a time: taken, `flock` on the records' `lock`. (2) A missing installation is a reinstall: taken, a unit whose folder is gone gets the build's binary afresh. (3) Publish with the live tree's mode: taken, folders 0755 and binaries 0755, never a temporary folder's 0700. (4) A virtualenv is not relocatable: nothing here is relocated; files are installed under their final folder's parent and renamed. (5) Failure feedback is temporary: no light at all (the ring is the voice's) | `lamp-update` | built, (5) not needed |
| GO-3.6 | A journal written and flushed before the live tree is replaced; recovery before any new update | `rebuild from the idea` | Taken: the journal and the units as they were are written before any unit changes; at the next round an unfinished switch is put back before any build is looked at (only a wait on lamp-update's own unconfirmed switch and the settings writer's refresh come first) | `lamp-update` | built |
| GO-3.6 | Core binaries: a `--version` probe within 15 s, then a health URL and "the service remains active" | `rebuild from the idea` | The second half is taken: a part must stay up with one process for a minute and not say it is worse in `robot/health`. No `--version` probe: the folder is named by the binary's SHA-256, which says more, and a probe would start a second copy of a part beside the one running | `lamp-update`, `judge.rs` | built |
| GO-3.7 | Ten progress phases; `/security` posture with the key's fingerprint and the last fetch | `later` | The log says each outcome, and the key's fingerprint is printed at start; a page and progress belong with the surround's pages | The surround | partly |
| GO-3.4 | LED feedback while updating (orange breath, green, red) | `rebuild from the idea` | The ring is the voice's, so the voice's ring worker shows it (#7516, `PAI_RING_UPDATE`, on in the product with Auto update, #8769): a slower, deeper breath in the person's own colour while a round brings a build, then one 3 s swell when the build is kept or one 3 s dip when it is not. No orange, green or red, never over a conversation, privacy, sleep or a light someone asked for ([ring-choreography.md](ring-choreography.md), "An update on the ring") | The voice's ring worker (`ring_update.rs`) | built, on |

The safeguard the old updater lacked, by its own record: two runs 30 s
apart lost the live tree, staging and backup. Here a second
`lamp-update` is refused by the lock, the old folder is never touched,
and a new one only gets its name once it is whole.

### What the lamps run now, and what was kept

- Every part is installed as `/opt/pai/<folder>/<sha256>/<binary>`, its
  unit naming that path ([joining.md](joining.md), "Installing"). On
  lamp-4ace the voice is under `/opt/pai/releases/<sha256>/`, beside the
  `pai-turn-end` worker it starts, its model and the ONNX Runtime library
  ([endpoint-detection.md](endpoint-detection.md), "Installation"); the
  controls keep their settings beside their binary
  (`deploy/lamp-4ace/pai-controls.service`). Both are kept as they are:
  a new build goes in a new folder beside the old one, in the same parent.
- The rule for restarting the voice: whoever restarts it first checks that
  the lamp has neither heard nor said anything for 45 seconds
  ([brain-build.md](brain-build.md), "Restarting the voice"). The first
  builder's `quiet_gate.sh` is not in the repository; its rule is taken from
  that page, judged from what the voice says on the bus.
- [The surround](surround.md) has a fuller design: TUF through `tough`,
  whole release sets of voice, body and eyes, and a supervisor that closes
  the voice's admission and proves the body at rest before a switch. It is
  not used here because, end to end, it needs a TUF repository with its four
  roles kept signed, and the supervisor's proofs, neither of which exists.
  It stays the deeper design: once updates work end to end, its pieces can
  replace these one at a time.

## Publishing (built; activation is the owner's)

`.github/workflows/lampos-arm64.yml` has a `publish` job after the successful
`arm64` job. It uses `.github/scripts/lampos-publish.py` and the tested
artifact's own `lamp-update manifest`, `public-key`, `sign` and `check`.
There is no second updater or signing implementation. Publication is **off
by default**: the helper requires repository variable
**`LAMPOS_UPDATE_PUBLISH` to be exactly lowercase `on`**. Only a push to
`autonomous-ai/physical-ai`'s `main` can publish; pull requests and manual
runs cannot. [Actions string comparisons ignore case](https://docs.github.com/en/actions/reference/workflows-and-actions/expressions#operators),
so `ON` can enter the protected publication job path, but
the helper rejects it before executing an artifact binary.

**Where the artifact is built.** With repository variable `LAMPOS_STUDIO` set
to `on`, main's `arm64` job may run on the internal Mac Studio's trusted
runner (`studio-trusted`) instead of GitHub-hosted: one VM, fresh for each
job and deleted after it, with no cache mounted, that takes only `main`.
`.github/scripts/lampos-route.py` chooses, and falls back to GitHub-hosted on
any doubt and on every re-run: any attempt after the first runs the `arm64`
job on GitHub-hosted, whether it is "Re-run all jobs" or "Re-run failed
jobs" (which reuses `route`'s first answer). The Studio builds cold; GitHub-hosted uses the cache (below). `publish` and
`promote-stable` always run on GitHub-hosted, so the signing key never
reaches the Studio. The key staying away does not keep the Studio out of the
release's trust: `publish` signs the bytes the Studio built, and its SHA-256
check covers only their transfer, not the build. So with `on`, the Studio
host, its hypervisor and its VM image are part of what the signature vouches
for, alongside GitHub; the team's devops administers them. The Studio's
pull-request pool is retired: no pull request runs on that host.

**A train's test archive on Mac 3.** With repository variable `LAMPOS_MAC3`
set to `on`, the `arm64` (build) job of a `first/train-*` pull request from
this repository runs on Mac 3, the team's dedicated build machine (runner
labels `self-hosted`, `lampos-mac3`; org group `lampos-mac3`). That is one
Ubuntu 22.04 ARM64 VM with 22 CPUs and exactly one runner. It builds cold every
time: the job removes `os/target` first, so nothing an earlier run built, on any
head, reaches the archive. Cold there took 7 minutes, against 21 to 23 cached on
GitHub-hosted, and a warm folder was no faster. Only that job moves. The release job, the test runners and
signing stay GitHub-hosted, and the test runners take the archive from the
run's artifact as before. A re-run, another branch, a fork's pull request or
the variable unset runs it on GitHub-hosted. The job records its restored cache
as `none`, which is true, so lamp-voice's push may still reuse the train's
tested build. As with the Studio, Mac 3 and its VM are then part of
what the signature vouches for.

### Selecting a published build for the stable feed

The same ARM64 workflow accepts an optional `promote_sequence` manual input.
With it empty, ordinary builds and publication keep their existing behavior.
With it set, the workflow runs the separate Rust CI tool in
`.github/tools/lampos-promote`; it does not rebuild or sign the selected
product binaries. `full` and `promote_sequence` cannot be used together.

Promotion is disabled unless repository variable `LAMPOS_STABLE_PROMOTION`
is exactly `on`. The job uses the existing branch-restricted
`lampos-update-publish` environment and its `LAMPOS_UPDATE_PUBLIC_KEY`
variable: the base64 public half already provisioned to lamps, obtained
through the trusted provisioning path. It never derives trust from a release
asset and never reads the signing secret. Keep the switch off until the
environment protection and public key have been checked. No environment,
variable, key or lamp configuration is provisioned by this implementation.

A signed manifest with `min_updater` at least 17 requires a rename gate PASS
before the first stable write. Until the gate passes, leave the approval unset.
After verifying the gate result, the release administrator records the following
single line in `LAMPOS_RENAME_GATE_PASS` in the `lampos-update-publish` environment.

```text
PASS <comment-url> <sequence> <40-character-commit> <sha256-of-manifest.json>
```

Use the full PASS comment URL on autonomous-ai/physical-ai issue #10966.
Hash the exact signed payload bytes without reformatting JSON. The dispatch
must supply that URL in `rename_gate_pass` alongside `promote_sequence`.
The tool compares the request with the administrator's record and the verified
manifest. It does not fetch comment text. Clear the record to revoke approval.
A failed promotion keeps the dependent CDN mirror from running.

For a pre-17 release an authorized operator can still select just the sequence:

```sh
gh workflow run lampos-arm64.yml --repo autonomous-ai/physical-ai \
  --ref main -f promote_sequence=6819
```

The tool accepts only the public repository's `main` manual workflow
context. It verifies the selected immutable release, its recorded original
ARM64 run and attempt, the successful build/publication jobs and source commit.
It uses `pai_update::manifest` to verify the signature with the trusted
public key, schema and supported manifest fields, then checks the sequence,
commit, immutable payload URL, plain manifest bytes and declared asset hashes
and sizes. An unsupported manifest, updater level or enum value is refused.
A build's signed `models` (every published build carries the product's
pinned models since #5221) are checked, not refused (#3008): each model's
URL must be an asset of a published (not draft) release of this repository,
`https://github.com/autonomous-ai/physical-ai/releases/download/<tag>/<name>`,
the selected build's own release or another such as `models-2026-10-16`,
and that asset must be there with the size and SHA-256 the envelope signs
for what the URL fetches: the model's own, or its archive's when the model
is a member of a pinned `.tgz` (the member is checked by the lamp once
taken out). Each asset is hashed once, 2 GiB of models at most. A model
anywhere else (another host or repository, a `file:///` URL), a missing
release or asset, or a different size or hash refuses the promotion before
any write, naming the model's path. The inventory reaches stable exactly as
signed, inside the copied envelope. Supported settings, image and reset-plan
contents remain signed inline and use the updater's validation. A missing or
ambiguous source, unsuccessful run, changed asset or unknown signing key
cannot update the feed.

**The stable release's notes (#3976).** After a promotion over a previous
stable, the job's next step (`.github/scripts/lampos-stable-notes.py`, never
a gate: `continue-on-error`) fills the `lampos-stable` release body's
`### For developers` part. It gives the source release, the runs, the commit
and the previous stable's, then lists the pull requests merged between the
two commits: each commit's merged pull requests into `main`, with a
train opened into the pull requests its title names. GitHub also names open
or closed pull requests whose branch holds a landed commit; without
`merged_at` they aren't listed (#4211). If the body already starts
`## lampOS build <N>` for this build, written by hand, only that last part
is replaced. Otherwise it is still the previous build's, and the body
becomes a fresh header with the developers part, ready for the notes in
plain words. A build's own release body is never touched: the promote tool
reads its one line as provenance.

The step after it (`lampos-promote`'s `lampos-notes` binary,
`.github/tools/lampos-promote/src/notes.rs`, never a gate either) writes
the `### Built but not on yet` part. It lists each `switches.md` row counted
`until` or `now` whose switch no product file turns on, read from the
units themselves (`Environment=` lines, `ExecStart` flags and the settings'
`.env` files in `deploy/product`), not from the row's "Product unit" cell.
Both are read, and the binary built, at the promoted build's own commit (the
receipt's `commit`, from its signed manifest, checked out beside the job's
checkout), not at `main`'s head when the promotion was dispatched,
which may be past the build: 9276's list read at the head would have left
out `PAI_WINDOW_FROM_START`, turned on in the product after 9276 (31 Oct).
A build from before `a3eba1ae1` (on `main` 29 Oct 21:53, #3976) has
no `lampos-notes`, so promoting one again (a put-back to it, say) leaves
this part unfilled, said only in the step's log; every build from 8678 on
has it, 8674 not (Third on #4792).
Only files `lamp-update install` places are read, matched by name and text: a
file there that install never places is on no lamp. So
`own-keys-voice.conf`, which a test lamp got by hand, is never read:
`PAI_OWN_KEYS` counts as on from the product's own units (#8367).
The one exception is a cell of exactly `on (unset)`: a switch on by its
code's default that no file sets, such as `PAI_FORGET_ASKED`, which is not
listed.
Each switch is listed in plain words: its line in `switches.md`'s "In plain
words" table, what a person would notice with it on, with no switch name. A
switch with no line there falls back to its row's words. Every switch listed
has one, held by `on_this_repository_each_listed_switch_has_a_plain_line`
(the first builder on #3976). The part says how many, then gives the list
folded and grouped by the page's four tables. A second fold, "For
developers", gives each switch's name and its row's words to the end of their
first sentence (140 characters at most). The part goes between the notes in plain words and
`### For developers`, or replaces itself, and it is written only when the
body is already this build's. The same notes are kept on the build's own
release as an asset, `NOTES.md`, which no promotion reads (it checks only
the signed manifest's files). A release that can't take it says so in the
step, and the promotion stands.

The stable feed is
`https://github.com/autonomous-ai/physical-ai/releases/download/lampos-stable/lampos-manifest.json`.
Its envelope is an exact copy of the selected release's signed bytes. The
signed channel stays `lamp-voice`, and `files_url` still names the original
immutable `lampos-lamp-voice-<sequence>` release. Stable is a selection feed,
not a new signature or sequence namespace. A lamp pointed at it still uses
`--channel lamp-voice`. The product unit (`deploy/product/lamp-update.service`)
and the V2 image's default (`robots/lamp/imager/build-orangepi-v2.sh`) follow it
from the first customer lamps on (26 Oct), and since #6256 (F2) through its
CDN mirror, `--channel-url https://cdn.autonomous.ai/lampos/stable/` ("The
stable build on the CDN"), so a lamp in China, which can't reach GitHub,
updates too. After an hour of CDN failures an applying service tries GitHub
for one round at a time. A lamp installed before the move checks the signed
CDN feed and switches through a drop-in ("Moving a lamp to the CDN feed").
A model has two sources (#7709, `install::model_urls`):
`lamp-update install` and `pai-keeper prepare` ask for a model of
`deploy/product/models.json` (a GitHub release URL) at the CDN's
sequence-free copy `lampos/models/<release>/<name>` first, then at GitHub; a
round takes the manifest's URL, which the mirror points at
`lampos/stable/<sequence>/models/...`, then tries the sequence-free CDN
copy with full waits before falling back to the original GitHub repository.
A direct sequence-free CDN URL is fetched only from there. Both
`autonomous-ai/lampOS` and `autonomous-ai/physical-ai` release URLs map to
the same CDN copy when the release tag and file are plain names. The URL the manifest or `models.json` names is always asked as
before, with a whole fetch's waits and asks again: for a lamp in China the
CDN is the only way. Only the sequence-free copy put in front of a GitHub
URL is asked once, given 5 s (`MIRROR_QUICK`) to connect and begin
answering. On a missing file, no answer or a file that does not match its
size and SHA-256 (never taken) the next URL is asked. When GitHub fails
too and the quick CDN try was cut short (out of reach, a timeout, a server
error; not "not there"), the CDN is asked once more with a whole fetch: a
lamp that can't reach GitHub gets its waits there. The journal
says which URL served each model. A lamp in a home gets a build only
once it is promoted here, never each lamp-voice publish, and a lamp the image
makes starts on the promoted build. Until a first promotion the feed is absent
and such a lamp keeps the build it has. This tool does not install anything on
a lamp.

**Harness on the two feeds (#6300, (B)).** Which feed a lamp's updater
follows also decides whether Harness may update itself there. On the
lamp-voice feed (`--channel-url` exactly
`https://github.com/autonomous-ai/lampOS/releases/download/lampos-lamp-voice/` or
`https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/`:
a dev or beta lamp, which takes each lamp-voice publish) the
hold on Harness's updates is lifted, so Harness's own updater runs and
these lamps are the canary for Harness's releases. On the stable feed, every
other feed (a `file:///` folder, a numbered release's folder) and when the line
can't be read, the hold stays exactly as before, pin and all. The feed is read
from lamp-update's own `ExecStart`, which no round switches; the signed
`--channel` is `lamp-voice` on both feeds, so it is not what decides. One
predicate decides it for pai-tasks and lamp-update both
(`crates/msgs/src/harness_hold.rs`; tasks.md, "Dev and beta lamps: the hold
lifted"). Moving the stable pin only after the canary has run a version is
#6300's second part, not built yet.

The verified stable head can only advance. Repeating the same sequence and
identical envelope is a no-op; a lower sequence or different bytes at the
same sequence is refused. A corrective build needs a higher sequence.
Lamps already ahead of the selected build keep their updater's normal
anti-rollback rules; promotion cannot downgrade them.

The tool downloads and checks a staged envelope before moving the previous
canonical asset to a retained backup and renaming the candidate. Stage names
include the promotion run and attempt; no upload uses `--clobber`. The job
serializes stable promotions, rechecks the previous head before replacement,
and attempts restoration after a failed rename or confirmation, including a
lost response after a successful rename. Existing releases without a
canonical envelope require repair; the tool does not guess after a killed
runner. As with ordinary publication, the two renames are not atomic and a
lost runner can leave the feed temporarily absent. The lamp keeps its build;
the retained asset IDs and job receipt support repair. Other writers must
not update this alias outside the serialized job.

Offline Rust tests exercise verification, monotonic selection and failed
promotion/recovery with a disposable key and simulated GitHub responses,
and a model inventory: matching (promoted byte for byte), a missing asset
or release, different bytes or size, and a URL outside this repository's
releases.
The ARM64 workflow runs them; Linux Clippy also checks the standalone tool.
These tests do not establish a real stable promotion or lamp acceptance.

### The stable build on the CDN

After a promotion, the `mirror-cdn` job (`.github/scripts/lampos-mirror.py`)
puts the same build on `https://cdn.autonomous.ai/lampos/stable/`. It is off
until repository variable `LAMPOS_CDN_MIRROR` is exactly `on`, and a failure
in it never fails the promotion. A lamp installed or imaged with the product
unit since #6256 (F2) reads this feed, so when the mirror fails such a lamp
keeps the build it has until a later promotion is mirrored; a lamp installed
before checks the signed mirror after each applying service round and
moves when it is ready ("Moving a lamp to the CDN feed", below).

The job builds `lamp-update` from its own commit and never runs an updater
it downloads. It reads the stable envelope, refuses it unless its files
folder is the build's own release (`lampos-lamp-voice-<sequence>`), and
verifies its signature with the trusted public key using that locally built
`lamp-update check` before anything else is fetched. It then downloads every file, unit
and model the signed manifest names from the build's own releases and checks
each size and SHA-256. It copies them to `lampos/stable/<sequence>/files/`
and `lampos/stable/<sequence>/models/<release>/<name>`, and each model once
more to `lampos/models/<release>/<name>`, a path no sequence names (#7709).
Neither is ever overwritten: an object already there with the same bytes is
left alone, one with other bytes fails the job. It then rewrites `files_url`
and each model's `url` to those copies, signs the manifest again with the
same key (same sequence, commit and channel; nothing else changes) and puts it
at `lampos/stable/lampos-manifest.json` last, with `Cache-Control: no-cache`.
Before it replaces the head it refuses a later sequence already there. Last,
every copied object and the head are read back through the CDN and checked,
and `lamp-update check --channel-url https://cdn.autonomous.ai/lampos/stable/`
verifies the head the way a lamp would.

Every write is to a path that starts with `lampos/`, checked before it is
made; any other destination stops the step. The job runs from `main`
only, never for a pull request or a tag. The `lampos-cdn-probe` workflow,
run by hand on `main`, writes one file under `lampos/_probe/`, reads it
back with `gcloud` and through the CDN, and deletes it.

### Moving a lamp to the CDN feed

An older lamp may still follow
`--channel-url https://github.com/autonomous-ai/lampOS/releases/download/lampos-stable/`.
After each `serve --apply on` round, including an up-to-date or unreachable
round, the updater checks whether to move it. This happens even without
`/etc/lampOS/update.env`. Earlier settings for this move have no effect.

1. It reads lamp-update's own `ExecStart` from the unit and its `.conf`
   drop-ins in name order, the last one winning and an empty `ExecStart=`
   clearing those before. Only when that line's `--channel-url` and the one
   lamp-update runs with are both exactly the GitHub stable feed does it go
   on. The lamp-voice feed (the canary, #6300), a `file:///` folder, the CDN
   feed already, and every other feed are left alone, as is a `once` by hand
   with another feed.
2. It reads the CDN's `lampos-manifest.json`, checks its signature with the
   lamp's key and its channel, and reads GitHub's the same way. A CDN
   envelope it can't read or trust, or one whose build is older than
   GitHub's, keeps the lamp on GitHub. GitHub out of reach does not hold the
   move.
3. It writes the drop-in
   `/etc/systemd/system/lamp-update.service.d/zz-cdn-feed.conf` whole
   (`ExecStart=` and the same line with only the feed changed to
   `https://cdn.autonomous.ai/lampos/stable/`), reads it back, and checks
   that the unit and its drop-ins now leave the CDN feed. The unit file
   itself is not changed.
4. It runs `systemctl daemon-reload`, then starts itself again in its own
   place with the same options but the CDN feed, as a changed
   `update.env` does: no restart through systemd, so `OnFailure=` is not
   involved.

A failed signature or freshness check leaves the feed alone. The updater
never replaces an existing drop-in. If a regular file already occupies
`zz-cdn-feed.conf`, it writes `zzz-lamp-update-cdn.conf` instead. A masked
primary name or an occupied fallback when needed leaves the feed alone.
A failed read-back or reload removes only the new override. After a failed
reload the updater reloads again. If the new
process cannot start, the loaded CDN line applies at the next start.
Removing only the generated drop-in and reloading systemd restores the installed line.
An applying service on GitHub stable will try migration again. When
selecting a custom feed by hand, remove the migration drop-in too.
The GitHub stable feed keeps being promoted until
the fleet has moved. Shown on lamps as well as in `cdn_feed::tests`: on
52e6 by kit-8054 (a round on the GitHub feed moved it, the next round was
on the CDN), and on lamp-06c1, which took three promotes from the CDN by
its own rounds, its lamp-update changing 0074158a872d → 80f8d01ce2b7 →
7eb3e77d47e6 → 7b50d16e4820, with GitHub never read (#7814).

**GitHub after an hour of CDN failures.** Every `serve` that acts and runs
with `--channel-url https://cdn.autonomous.ai/lampos/stable/` (moved there,
or a product unit's own)
(`cdn_feed::falls_back`, the lead's call on #7728), reads the CDN first on
every round (`cdn_feed::round_on`). A round that can't read it (out of reach, or no
build published there) starts a clock: the unix ms of that first failure,
kept in `/var/lib/lampos-update/cdn-down-since`, so a lamp-update started
again (its own switch, a changed `update.env`, a restart) keeps counting. A
file there that is not a number, longer than 32 bytes, or ahead of the
clock counts as no clock, and the next failure starts it again. Once the
CDN has failed for an hour (`FALLBACK_AFTER_MS`), a round that fails on the
CDN is done again, the same round, on the GitHub stable feed: the same key,
channel and switches (`cdn_feed::on_github`), so the same signature,
channel and SHA-256 checks. The journal says `the CDN feed has failed for N
min (...): this round reads <GitHub>, the next one the CDN first`, then
`on <GitHub>: <outcome>`. Nothing sticks: the next round reads the CDN
first again, and the unit and drop-in are not touched. A round that reads
the CDN (any other outcome) removes the file and says `the CDN feed is read
again: GitHub is not read`. A new lamp-update taken from GitHub this way confirms itself on
GitHub too when its dry round on the CDN is not proven and the clock is
past the hour, switch or not. A refused build, a quiet wait or any other outcome on the
CDN is not a CDN failure and never reads GitHub. Shown on a lamp as well
as in `cdn_feed::tests`: on 52e6 by kit-8054, an hour of the CDN blocked
gave one round on GitHub, and with it unblocked the next round read the
CDN again; on lamp-06c1, three promotes taken from the CDN with no
fallback line (#7814).

### Checking an update without GitHub access on the lamp

Before changing the source repository, keep the current signed releases and
their URLs valid. The publisher, promotion tool and mirror must agree on the
repository and validate each source release and asset. For each pinned model,
including notices, serve identical bytes at both
`/lampos/models/<tag>/<file>` and
`/lampos/stable/<sequence>/models/<tag>/<file>` on `cdn.autonomous.ai`.
For an archive serve the original archive. Verify its size and digest and
the extracted member's size and digest. Keep old objects for older installs.
Mirror binaries, units and product skills under the versioned `files/` prefix.
Verify every copy before publishing the signed CDN envelope last. Confirm
a fresh install, an ordinary round and recovery with GitHub unavailable.
Keep GitHub fallback until that path is proven. This covers the updater,
not independent downloads by other software.

Run `cargo test -p pai-update --lib -- --ignored a_release_file_` with
network access to exercise the lamp's HTTPS client on a direct GitHub release
and a historical repository address that redirects to its new owner.

### The build and its identity

- The job checks out that run's `github.sha` and downloads
  `lampos-arm64-<github.sha>` from the same run. No artifact from another
  run, branch or manual input is accepted, and from a pull request only as
  below. The manifest's commit is that SHA and its sequence is
  `github.run_number`.
- **A train's tested build (#6556).** A `first/train-*` pull request's run
  tests every crate with the push's profile. When main's push is that
  pull request's merge and its tree is the tree that run built and tested,
  the `reuse` job (`.github/scripts/lampos-reuse.py`) names the run, whose
  build, release and every test runner passed; the push skips `arm64`,
  `arm64-release` and `arm64-test`
  and `publish` downloads `lampos-arm64-<pull request head>` from that run.
  Every artifact carries `TREE`, its build's `HEAD^{tree}`, and publish
  refuses one whose `TREE` is not `github.sha`'s tree. The train's `arm64`
  and `arm64-release` jobs restore no cache but one main's push saved,
  by its exact key (the newest under its `Cargo.lock`, from
  `actions/caches?ref=refs/heads/main`), with no prefix fallback, or
  build cold; each records the key it restored
  (`lampos-arm64-cache-key-<build|release>-<key>`, `none` when cold), and reuse
  refuses unless both are recorded and every cache entry under each key is
  main's, so nothing an
  earlier head saved in the pull request's own scope reaches a signed build.
  Anything else (not a train's merge, main moved under the train, a run
  not green, an expired artifact, no recorded key, an API error) builds and
  tests on the push as before, and saves the cache only then. The `reuse` job
  outputs `reused=true|false` and says why in its summary; it stays green on a
  refusal. Promotion counts the successful `reuse` job in place of skipped
  ARM64 jobs; what guards the signed bytes is `publish`'s condition: both
  ARM64 jobs green, or a reuse that named a run.
- A run eligible to publish builds on GitHub-hosted from the cache, like a
  pull request: it restores main's newest build and gives unchanged
  source files their cached times back, so cargo rebuilds only the crates
  that changed (the owner's yes on
  [#6021](https://github.com/autonomous-ai/physical-ai/issues/6021), 10 Nov 2026;
  a cold build held every promote about 35 minutes, against about 13
  cached). Only main's own runs save that cache; pull requests restore
  it and never save it.
- The nightly full run is the check on that cache: it builds cold. It skips
  cache restore and the step that restores cached source times. A separate
  step first refuses an existing `os/target`, including a dangling
  symlink, then runs the unchanged source-times helper against the absent
  target. This only records fresh checkout times for the cache saved
  afterward; it cannot reuse a cached binary or timestamp record. The save
  keeps the commit-keyed policy, with the same explicit key when restore
  produced no output. If the cold full run fails where main's cached
  build of the same commit passed, publication goes back to cold until the
  difference is explained; the full run's failure issue says so.
- Artifact packaging uses the current workspace's `cargo metadata` and
  successful build's JSON `compiler-artifact` records, never a glob over
  the restored target cache. Every current `pai-*` binary target, `lamp-update`, and both
  selected examples must have a matching record and a nonempty, executable
  regular file at its expected release path. Missing targets, duplicate or
  conflicting export paths, and incomplete build logs refuse packaging.
  Cargo's `fresh: true` record is an intentional validated cache hit for a
  current target; an unrelated cached executable has no such record and is
  excluded. A future feature-gated binary must be enabled in this build or
  packaging fails rather than using an older executable with its name.
- The example asset `schedule_check` belongs to `pai-schedule`, and
  `replay_cost` explicitly belongs to `pai-expression` (the planner-cost
  tool documented in [expression.md](expression.md)). Both are built into
  `target/lampos-artifact-examples`, with separate successful build records.
  The workspace still builds the controls example also named `replay_cost`;
  its shared output cannot supply the CI artifact. The exporter creates
  a new artifact directory and hashes every copied file, so a retired or
  renamed cached binary cannot acquire a checksum under the current SHA.
  After artifact export/upload and before cache save, the job discards
  only `os/target/lampos-artifact-examples`, under the same condition
  as cache save. The retained CI artifact remains complete, including both
  examples and their checksums. The isolated example target therefore
  rebuilds on later runs; it no longer increases the saved cache's size.
- Before executing the artifact, the helper requires a flat, regular-file
  inventory and a complete `SHA256SUMS`: no missing, extra, duplicate or
  mismatched file. This includes development binaries and CI examples
  that will not be published: an excluded file with a bad checksum still
  refuses the run before any artifact executable can run.
- The helper then strictly reads the same checkout's
  [`deploy/package-binaries.json`](../deploy/package-binaries.json), from
  [#2481](https://github.com/autonomous-ai/physical-ai/pull/2481). It requires
  the four named lists, safe binary names, no duplicate membership and a
  classification for every artifact binary. Malformed JSON, unknown
  groups or a missing classification refuse publication; the `_comment`
  field cannot classify a binary. Listed optional tools absent from the
  artifact need not be published. Only `core`, `optional` and
  `provisioning` binaries are copied into private staging; `development`
  and both CI examples are excluded. The provisioning tools remain
  because the updater carries `pai-body-measure` and `pai-body-mood`
  beside Body when present. This is the packager's existing classification,
  not a second binary list. CI also retains its classification check
  immediately after the workspace build.
- Staging gets a new `SHA256SUMS` covering exactly those retained binaries.
  Every copied binary is checked against its original verified hash before
  `lamp-update`'s private copy is made executable. The original CI artifact,
  its full checksum list and its modes remain unchanged. The existing
  manifest command includes the retained binaries, product skills
  (`--skills skills`, below), and supported units in each
  `deploy/<lamp>/` folder with a `LAMP.md`. Units are named `<lamp>.<unit>`
  and skills `lamp-product-skills`. These come from the same checkout;
  binaries are never rebuilt in the publication job.
- The immutable prerelease is `lampos-lamp-voice-<run number>`, targeted at
  the exact SHA and never marked Latest. It contains those retained
  binaries and their regenerated `SHA256SUMS`, generated units/skills,
  `manifest.json` and `lampos-manifest.json`. Development binaries and
  examples enter neither the manifest nor the release. Every release
  checksum has its target; generated units and skills are covered by the
  signed manifest. All manifest hashes and sizes must match the staged files,
  and every uploaded asset is downloaded and hashed again before the
  channel can change. Missing or extra assets refuse promotion.
- An existing immutable tag or release that isn't this build's refuses the
  run. A re-run over its own release, one a 5xx cut short included, goes on
  from where it stopped ("GitHub's 5xx and a re-run" under
  [Promotion and recovery](#promotion-and-recovery)). Nothing overwrites or
  prunes build releases or tags. Old backups and stages are deleted from the
  channel and stable releases only, after a verified switch ("The channel
  release stays under GitHub's cap", in the same section).

### Publication queue

The `publish` job uses the shared `lampos-publish-lamp-voice` concurrency
group with `cancel-in-progress: false` and `queue: max` (#9925). Only one
publisher runs at a time. Up to 100 publishers can wait without a later
arrival replacing an already waiting job. The default single pending slot
previously let the later-arriving older build 18736 cancel the waiting tip
18737 while 18735 was publishing.

[GitHub processes this queue by arrival at the concurrency group](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency),
not commit order. After validating the candidate and verifying the signed
channel head, the publisher finishes a strictly older candidate with a
successful no-op (#9946). Its JSON says `"skipped": "superseded"`, names the
candidate and channel sequences, and has no `published` field. No remote
release, asset or channel is changed; the job succeeds without claiming a
publication. This does not erase failures from earlier runs. A repeated
sequence still needs the existing exact-build resume proof; conflicting
sequences, invalid artifacts or signatures, and API errors still fail.
Signing, release verification and the shared writer remain unchanged.

This is a bounded queue, not a guarantee against every missing release:
GitHub cancels a new arrival when 100 jobs are already waiting. A tip that
arrives at that limit, a failed build or a failed publish still needs
operator investigation. Existing waiting jobs are not evicted on overflow.
The offline publisher suite models the reported arrival order and all six
orders of those three builds using the real publisher with simulated GitHub
and signing commands. It also keeps the queue-capacity boundary explicit.
It does not measure hosted queue delay or prove a hosted publication.

### Cadence, storage and retention

Once enabled, each successful eligible `main` push attempts a new
release; there is no nightly batching or rollout percentage. The default
900-second poll observes the latest signed channel head, so a lamp can
skip intermediate builds. Applying still depends on its apply switches,
installed parts, quiet period and refusal/rollback checks; publication
does not promise that every lamp installs each merge within 15 minutes.

The Actions artifact expires after **seven days**. Immutable GitHub build
releases and their tags have **no automatic expiry or pruning** here, and
the publisher lists the release history on each attempt, so API work also
grows with retained history. Retained previous envelopes are pruned:
after a verified switch, the channel and stable releases each keep the newest
20 backups and lose the older ones and older sequences' stages, at most 250
a run (#4160, #4164; "The channel release stays under GitHub's cap" under
[Promotion and recovery](#promotion-and-recovery)). An unfinished upload of
this build's own release is deleted and uploaded again by a re-run (#4103);
one anywhere else refuses the run. The earlier proposed 30-build retention
limit for build releases is not implemented.

For a measured size baseline, [ARM64 run 39543873384](https://github.com/autonomous-ai/physical-ai/actions/runs/39543873384)
at `f41a24c185` produced 49 CI files: **300,709,350 bytes** uncompressed,
**111,046,340 bytes** in the downloaded archive. Applying the merged
classification to that inventory retains **30 binaries totaling
214,974,504 bytes** (about 215 MB), omitting 16 development binaries and
two examples. That retained binary total excludes regenerated checksums,
units, skills and signed manifests; it is **not a complete release size**.
At 20–40 publications per day with that binary payload, retained binaries
alone add about **4.3–8.6 GB per day**, or **129–258 GB over 30 days**,
before those generated assets and envelope history. Actual totals must
be measured on the build selected for activation; the public host record
keeps the measured inventory identity.

### Publication authorization, the key and verified channel

The job names the GitHub environment **`lampos-update-publish`**. Before
provisioning the real key, the owner must create and protect that
environment: choose **Selected branches and tags**, add a **Branch** rule
for exactly **`main`**, and allow no tag, wildcard or pull-request-ref
rule. Store the key only as that environment's **`LAMPOS_UPDATE_KEY`**
secret, with no repository or organization secret copy. A repository-wide
secret would be available to other workflows on builder branches. The
owner may also require their approval for each deployment through the
environment's required-reviewer policy. The workflow does not create
these protection rules; GitHub can automatically create an environment
without them when a job references a missing name. Keep publication off
until the owner has verified the environment's configuration. See
[GitHub's environment setup](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

The owner must also supply **`LAMPOS_RELEASE_TOKEN`** in that same protected
environment, with no repository or organization copy. Use an already authorized,
repository-limited GitHub App installation token or fine-grained access token
with **Contents: write** and **Workflows: write**. Keep its lifetime and renewal
under the owner's credential policy. At preparation, the metadata-only audit
found only the signing-key secret in this environment; it did not read any
secret value. This change creates no account, token, key or environment secret.

The built-in Actions `GITHUB_TOKEN` is sometimes refused when it creates the
release: `gh release create` gets HTTP 403, "Resource not accessible by
integration" (#3906). On 27 Oct it refused 7 of 9 publishes between 19:15 and
22:30 UTC, then none for 19; on 28 Oct it refused two more (`8a1cfa93a` and
`83c334356`). What triggers it is not established. Refused and published
commits differed from `main` in the same workflow files and came from the same
pusher, and commits already superseded on main published fine. A token
with Workflows: write is not held to the built-in token's workflow rule
([release API](https://docs.github.com/en/rest/releases/releases#create-a-release),
[workflow scope](https://github.blog/changelog/2023-11-02-github-actions-enforcing-workflow-scope-when-creating-a-release/)),
which the built-in token can never be given. Keep `--target` equal to the
tested artifact's exact SHA. Retargeting to a newer commit would break
provenance and is not an authorization fix.

The publication step maps the protected release credential to `GH_TOKEN`;
the job's built-in token has only Contents: read. If `GH_TOKEN` is absent,
empty or whitespace, the helper refuses before any child command, artifact
preparation or signing with
`LAMPOS_RELEASE_TOKEN is absent from the protected publication environment`.
An ambient built-in token cannot substitute for it.

The owner makes the real Ed25519 PKCS#8 key outside the repository, puts
its base64 form in **`LAMPOS_UPDATE_KEY`**, and provisions its public
half (`lamp-update public-key --key-file FILE`) to lamps as
`/etc/lampOS/update/key.pub`. Keep **`LAMPOS_UPDATE_PUBLISH` as a repository
variable**: the build and publication gates must decide before the
environment starts. This PR provisions no environment, secret or variable.

Within this workflow, only the gated publication step references these
two environment secrets. The helper writes the signing key outside the upload
folder in a 0600 temporary file, removes it in `finally` after signing, and
excludes it from child-process environments and command arguments. It also
removes `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN` and
`GITHUB_ENTERPRISE_TOKEN` from its base child context. Only a `gh` child receives
the original publication `GH_TOKEN`; Git and the artifact's updater receive no
GitHub authorization tokens. The parent context stays unchanged, and diagnostic
redaction still uses the original secret values. Each child command has a
600-second timeout. Command timeouts and handled `SIGINT`/`SIGTERM`
unwind through the same cleanup, but cancellation can interrupt cleanup
before it finishes. `SIGKILL` or a lost runner cannot execute it, so the
ephemeral runner's disposal remains the final boundary. No real key is
created or included here.

Signing and verification use the existing `lampos-update/1` envelope:
Ed25519 over the exact manifest bytes, schema 1. The helper verifies both
its candidate and the existing head with the artifact's `lamp-update
check --apply off`, using a local file channel, the derived public key and
a disposable root. It seeds only that scratch root with the decoded
sequence: the updater checks the signature, schema and channel **before**
its installed-sequence equality shortcut. The helper requires the exact
`up to date: build N` result and an unchanged root, including file bytes,
modes, directories and symlink targets. No lamp, bus, unit or
manifest-named download is involved in this verification.

The channel release is `lampos-lamp-voice`. Its canonical asset remains
`lampos-manifest.json`, polled by lamps every 15 minutes at
`https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/lampos-manifest.json`.
A public release download needs no lamp token. The signed `files_url`
points to the immutable build release, so an envelope cannot pick up a
later build's binary.

A successful release/tag listing must establish the channel's state;
authentication, network, malformed API responses and unverifiable heads
all refuse publication. A missing channel requires the separate explicit
repository variable **`LAMPOS_UPDATE_BOOTSTRAP=on`**. Set it only for the
first channel, then turn it off. An existing tag without a release or a
release without its canonical envelope requires owner repair, even with
bootstrap enabled. Before activation, the owner must also check that the
workflow run-number namespace is greater than sequences already installed
on the intended lamps, including local trial sequences; this job cannot
infer device state. Renaming/replacing the workflow or resetting its
sequence namespace requires the same review.

For an existing verified head, the candidate sequence must be strictly
greater. The helper rechecks the head after the immutable upload and again
before promotion. A shared concurrency group prevents two instances of
this job from promoting together; the sequence guard is still necessary
because [Actions concurrency ordering](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
is not build order. Other publishers must remain disabled; GitHub offers
no compare-and-swap operation across release assets.

When a `gh` command fails, the helper immediately logs its fixed command label
and exit code with only the first stderr line, stripped of terminal escapes and
nonprintable characters and limited to 320 diagnostic characters. It redacts
configured secret values and recognized credential patterns, including JWT/JWE
forms with empty components, before truncation; this bounded summary is not a complete error transcript or a guarantee that
every unknown secret format is recognized. It does not echo command arguments
or stdout, and other command failures retain their generic message. The log
survives promotion recovery wrapping the error; it adds no publication retry.

### Promotion and recovery

The helper uploads the candidate envelope under the unique name
`lampos-manifest-staged-<run number>.json` on the channel release, then
downloads and hashes it. Preparation, immutable-build upload and staging
failures leave an existing canonical head untouched. It never uses
[`gh release upload --clobber`](https://cli.github.com/manual/gh_release_upload),
which can remove the old asset before a failed replacement upload.

After staging succeeds, [release-asset rename](https://docs.github.com/en/rest/releases/assets#update-a-release-asset)
retains the previous canonical asset as
`lampos-manifest-previous-<run number>-<asset ID>.json`, then renames the
candidate to `lampos-manifest.json` and downloads/verifies the new head.
**The two renames are not atomic.** A lamp may briefly find no canonical
envelope and leave its build unchanged. A promotion or confirmation
failure attempts to put the retained previous asset back, including when
an API response was lost after a rename actually happened. If restoration
also fails, the job fails with the release and retained asset IDs for
owner repair. An interrupted or externally changed channel can therefore
remain without a canonical envelope; the helper does not claim an atomic
replacement or guaranteed recovery from a lost runner. The old bytes are
retained.

**The channel release stays under GitHub's cap.** GitHub allows [at most
1000 assets on one release](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases),
and every promotion leaves a `lampos-manifest-previous-*` backup on
`lampos-lamp-voice`: 214 by 28 Oct, about 37 a day, so it would have been
full around 18 Nov. Once a switch is verified, the helper deletes the
backups beyond the newest 20 (`KEEP_BACKUPS`; this switch's own, and any of
a later sequence, are always kept) and the stages left by older sequences,
oldest first and 250 at most a run (`MOST_PRUNED`). It never deletes the
head, deletes nothing after a failed or put-back switch, and a cleanup that
fails is said in the log, leaving the build published and the rest for the
next run. The promote tool does the same on the stable feed's release
(`lampos-stable`) after a verified promotion
(`lampos-promote::KEEP_BACKUPS`, `MOST_PRUNED`), at its slower pace of a few
promotes a day.

**GitHub's 5xx and a re-run (#4103).** On 28 Oct GitHub answered 504 three
times in this job and in a promotion, each after the release was already
made, and a re-run was refused ("immutable release already exists"), so
that build could never be promoted. Now:

- **A read is asked again.** A `gh api` GET or an asset download that
  GitHub answers 500, 502, 503 or 504 is asked again after 5, 15 and 30 s,
  then refused. In the publisher, a read whose connection ended before the
  whole answer came is asked again the same way (`TransportError`: an HTTP/2
  stream reset with CANCEL, INTERNAL_ERROR or REFUSED_STREAM, a GOAWAY, or a
  connection reset by peer). On 9 Dec, 18797's publish was refused when its
  release was read back after being made. A change cut off that way is not
  repeated, and the run does not read past it. It is refused, and a re-run
  goes on from what GitHub made. A 4xx, or any other failure, is never asked
  again. `lampos-promote` reads GitHub the same way, 5xx and cut-off reads
  both (`github.rs`, `retried`, `cut_off`).
- **A shifted release list is read from the beginning (#9710).** A release
  created while GitHub's list is paged can repeat a tag with the same release
  ID across pages. The publisher discards that inventory and reads all pages
  again after 1 s, then 2 s: three complete listings at most, with the GET
  failure retries above still applying to each. It never accepts a list by
  merely removing duplicates. A tag with two different release IDs, malformed
  entries, or repeats on the third listing still refuse. Only reads repeat;
  signing, upload and channel checks keep their existing rules.
- **A change is never repeated blind.** A 5xx on `gh release create` or on
  the stage's `gh release upload` can come after GitHub made the change, so
  the helper reads what is there and goes on only if it is there. The
  renames are not retried; their failure is put back as above.
- **A re-run goes on from where it stopped.** Re-running the failed job
  keeps the run's number, so the sequence is the same, and the job signs
  the same bytes again (Ed25519 is deterministic). If this sequence's release
  exists, it must carry this commit and every asset it has byte for byte,
  or the re-run is refused as before. One cut short inside `gh release
  create` (a 5xx between its uploads, in this run or an earlier one) gets
  only its missing assets, once the ones it has are checked, and then every
  asset is checked again. An upload GitHub left unfinished (an asset whose
  state isn't `uploaded`) still holds its name: if the name is one of this
  build's, it is deleted and uploaded with the rest. Anywhere else, an
  unfinished asset still refuses the run. A matching release is used as is, and its
  notes are changed to name this attempt (`attempt N`), since the promote
  tool reads the run's success from that attempt. A stage left by a failed
  switch is used again only if it holds these bytes. If the channel's head
  is already this build's envelope, the job finishes without touching it.
  A verified newer head finishes as superseded without writing remotely or
  updating the old release's attempt notes; it does not make an earlier failed
  release eligible for stable promotion.

`min_updater` remains a signed level, not the build sequence:
`manifest::UPDATER` is 17 (2 reads models, 3 settings, 4 image, 5 reset plans,
6 product service units, 7 a part's templates, sockets and timers, 8 a
product unit the lamp lacks added, 9 the switch in the build's own order,
which every product build asks for: `ORDER_UPDATER`, #4582, 10 the Skills
Store's switch file among the settings: `STORE_ENV_UPDATER`, 11 the models
switch file among the settings: `MODELS_ENV_UPDATER`, 12 lamp-update's own
switch file among the settings: `UPDATE_ENV_UPDATER`, #6607, 13 the factory's acceleration drop-in admitted and moved aside, which every product build asks for since: `ACCELERATION_UPDATER`, #7946; 14 adds the developer Bridge unit and lifecycle: `DEVELOPER_KIT_UPDATER`, #9438; 15 the HAT v2 kit's privacy drop-in admitted and kept, which every product build asks for since: `HATV2_DEV_PRIVACY_UPDATER`, #9865. Level 16 distinguishes missing parts from skill errors). With its product deploy tree, this workflow now
carries ordinary service templates, allowlisted settings and the reset plan
by default. Models and image inputs remain separate; publication does not
enable their lamp switches. The manifest CLI can specify `--min-updater N`;
it refuses a level above the carried updater or a build without `lamp-update`.

### Verification and ownership

The workflow runs `.github/scripts/lampos-publish-test.py` with all
external commands simulated, and `.github/scripts/lampos-publish-cli-test.py`
against the just-built updater with a disposable test key, local files
and simulated GitHub. These cover checksums, upload inventory/readback,
sequence races, refusal paths, both promotion renames and failed
restoration, a 5xx on each read and after each change, and a re-run over
its own release, over a switched channel and over a release that differs;
the CLI rehearsal checks the actual publisher/verification
contract. They do not publish or use the real secret.

`.github/scripts/lampos-publish-artifact-test.py` also checks the artifact
inventory and checksum coverage. Its real offline Cargo regression builds
a binary, renames its current target while keeping the retired executable
in the cache, and proves the old file is excluded. It also checks current
`fresh: true` cache hits and the selected example's separate build output.

The [21 October host record](verification/update-release-host-20261021.json)
records the simulated failure tests, real updater CLI tests, and the
artifact provenance checks passing, plus the exact-checkout updater,
workflow lint and syntax checks. It preserves
commands and log hashes; native ARM64 results qualify their published head
separately.

This delivers #1812's host workflow and documentation scope under the
[lead's direction](https://github.com/autonomous-ai/physical-ai/issues/1812#issuecomment-6305700703).
The owner decides when to provision the real key, resolve the sequence
namespace and bootstrap choice, and activate publication. Migrate owns the
wider update path afterward; the separate Tests/Migrate whole-lamp row
remains theirs. Local test-key part updates and updater-only self-recovery
shown below do not prove real-key internet delivery or an attended body
switch. Those lamp acceptance runs and restoration remain coordinated
with the lamp's owner after activation. No such run was performed by this
workflow change.

## On the lamp

A change to `/etc/asound.conf` restarts the voice service belonging to the installed target. The same identity is used to skip a restart if the file was left unchanged. Body retry messages name the actual unit on either generation. Before switching, the updater runs the matching skills executable in each build folder (`lamp-skills` or `pai-skills`). A missing candidate executable blocks the switch.

The updater watches both `lamp-` and `pai-` services under the same health part names. It checks the installed target before querying voice or starting newly enabled services. A completed setup can keep serving the phone only when its completion marker, unit and loaded systemd properties match the installed generation. Unknown overrides retain the ordinary restart and health checks. Systemd may report both setup names in either order only when the old name links directly to the new one. The updater also checks drop-ins under both names and prefixes.

### One round

`lamp-update once` is one round; `lamp-update serve` one every 15 minutes
(`--every-s`), reading the bus in between. With `--apply on`, `serve` also
reads the app's Check for update (`update/check`, #4153,
`crates/update/src/app_check.rs`) between rounds, looking once a second: a
check starts the next round at once instead of after the wait. It is the
same round, with the same lock and quiet moment; a check that came while a
round ran is dropped, never kept for after it, and at most one a minute
starts a round. With nobody saying one, the wait is as before
([cloud.md](cloud.md), "Check for update"). pai-cloud is the one that
says it, but the bus keeps no list of who may say a topic, so any part on
the lamp's bus can start a round this way: still at most one a minute, and
each under the quiet rule. A round
(`crates/update/src/round.rs`):

1. **A switch cut short is put back.** If the journal of a switch is there
   (the program stopped, or the lamp lost power, after the units were
   written), every unit it names that differs from how it was is written
   back, and those recorded as running are restarted in the saved old
   units' startup order. Already-restored units and units that were inactive
   gain no restart. Completed product Setup is also left alone when its
   restored unit passes the lifecycle check in step 8; the journal still
   truthfully records whether it was active before the switch. The graph is
   checked before any restoration write: a
   cycle or unsupported ordering syntax leaves the journal and the existing
   recovery prefix in place for another attempt. A cut-short says nothing
   of the build (#6266: lamp-29e7 was held off two good builds this way),
   so outside a spent startup retry a completed put-back does **not** refuse it: the next round tries the
   same build again. `state.json` counts the cut-shorts in a row as
   `cut_short` (`{"sequence", "commit", "times"}`, absent when there are
   none, and absent from a state written before, which still loads); the
   third in a row of the same build refuses it (`the switch was cut short
   (...), 3 times in a row`), so a build that itself reboots the lamp
   mid-switch is still stopped. One below three is said: `build N is not
   refused: cut short T of 3 times in a row; the next round tries it
   again`. A different build starts the count again at one, and a finished
   switch (or a round that takes the build with nothing to switch) clears
   it. A put-back that leaves the journal (not all files back) counts
   nothing. Every other put-back (a part not well, a failed watch, a
   settings or skills step, a local override that leaves a part not well)
   refuses the build at once, as before. When such a put-back cannot put
   every file back and leaves the journal, its reason is written into the
   journal as `refusing`, and the recovery at the next start refuses the
   build for that reason, not as a cut-short. That mark is written before
   any file is put back, so a power cut during the put-back (or before
   `state.json` is written) still refuses the build at the next start; a
   cut-short's put-back writes none, so it is still tried again.
2. **The channel.** `lampos-manifest.json` is read from `--channel-url`.
   No network: `nothing changed: the channel cannot be reached: ...`, status
   3. Nothing published: `nothing changed: the channel has published no
   build`.
   The name lookup is given the connect time, 10 s, on a thread of its own
   (the system's lookup has no timeout): a resolver that never answers is
   "the channel cannot be reached", not a round held for good (#830). One
   lookup runs at a time: while one that ran over has not ended, a round
   starts none and says "an earlier name lookup has not ended".
   **A busy channel is asked again.** Every file a round reads, the
   manifest and each part's files alike, is asked for again after 2, 5 and
   10 s when the channel answered 5xx or gave no answer and nothing of the
   file had come yet, each wait only if it ends within the file's own
   900 s (`fetch::AGAIN_AFTER`, `again_while_busy`). On 9 Nov from 12:30
   GitHub's release downloads answered 504 to about six tries in ten, and
   since a round needs every file, lamp-74ff refused five rounds in a row,
   each on another file (the lead's proposal on #1711). A missing file
   (404), any other answer, or a file cut short half way refuses as before:
   its bytes are already written, and its SHA-256 check throws them away.
3. **The build.** The envelope's key fingerprint must be the lamp's and
   its signature must match the manifest's bytes. Then, before anything
   else of the manifest is read, its `min_updater`: one above this
   updater's `UPDATER` refuses the whole build with nothing fetched or
   written, as `refused, nothing switched: build N needs updater M or
   newer, and this is updater U; ...` (in `log.jsonl` as `refused`). This
   happens in a round, in `check` and in `install` alike. Nothing is held
   against the build, so the next round asks again. With
   `LAMP_UPDATE_SELF=on`, a refused build that carries a `lamp-update`
   still gives the lamp that one, and only that one (below, "An updater too
   old for a build"). Because this comes
   before the schema check, a later schema's manifest that sets
   `min_updater` is refused for its updater, not for its schema. An
   updater from before the field refuses any manifest that carries it as
   an unknown field, also before anything changes, only less clearly.
   The manifest must be schema 1
   of the channel followed, every name plain (for example `pai-voice` or `lamp-update`, never a path),
   every hash 64 hex, every size within 256 MiB, and no field unknown. Its
   sequence must be greater than the one the lamp runs (equal: up to date;
   less: refused). A refusal blocks the sequence unless a retry is due.

   **One more switch after a failed start.** A previously active unit must
   fail to start (systemd reports failure or automatic restart before the
   unit was seen running). A stop error, missing systemd answer, later
   health failure, skill refusal, interrupted switch or legacy refusal
   text cannot grant this retry. Both starts in pai-body's existing
   restart procedure belong to the same attempt.

   The updater keeps the refusal. It records the startup failure in the
   journal and arms a retry only after restoring the files and passing
   the previous build's watch. The next ordinary apply round must match
   the signed channel, sequence and commit and the previous installed
   build. Before fetching and again before switching, the restored units
   must be running and unheld. Fresh lamp health and the failed part must
   both report OK. Ordinary checks still apply. No timer starts.

   Under the lock, the updater saves `spent_through` in `state.json`
   before writing the second switch journal. A cut between writes spends
   the attempt. A second failure, even a cut or a hold, cannot start a
   third switch. If a hold expires or the owner releases a refusal first,
   a startup failure on that next switch counts as attempt 2, including
   when recovery finishes the put-back. Owner checks and eviction cannot
   reopen spent sequences. Success removes the refusal. The optional
   `update/status.retry` reports the sequence, original cause
   `part_unwell` and attempts (1 or 2) through completion, until a
   newer install or startup record supersedes it.

4. **What changes.** A part is a unit in `/etc/systemd/system` named
   `pai-<name>.service`, a file and not a link, whose `ExecStart=` starts
   `/opt/pai/<folder>/<64 hex>/pai-<name>` (a part that names its
   build, as on lamp-4ace and lamp-52e6), or
   `/opt/pai/<folder>/current/pai-<name>` with `current` a link to a
   build's folder (a product part, [install.md](install.md): its build is
   where the link points). A lamp being moved to the product units has both
   for a while, and one round switches each its own way.
   lamp-update's own unit is never one. For each part whose binary the build
   carries:
   - **its unit**: a pinned part uses the build's copy from this lamp's
     own folder (`deploy/<lamp>/<unit>`, the lamp being `--lamp`, or its host
     name), else the lamp's own. Its new build folder is written everywhere
     that unit names the old folder (so the controls' `--config` follows too).
     A linked part prefers a host template through `current`, otherwise the
     product template. When a product candidate is carried, a legacy pinned
     host template is skipped with a journal line naming only the unit, host
     and installed `current` path. Without one, the existing host validation
     still applies. The chosen linked unit must name the same part folder and
     binary. What moves is its link, with any compatible unit change carried
     by the build.
   - **its folder's files**: every file beside its binary now goes to the
     new folder: the build's version of any binary the build carries (the
     voice's `pai-turn-end`), the old file otherwise (a model, a library,
     settings), hard-linked, or copied on another disk. A folder holding
     anything but files is refused. A folder that is gone is installed
     afresh with the binary alone.
   - **its folder's name**: the binary's SHA-256, as now. If a folder of
     that name exists and holds other versions of the binaries beside it
     (the voice unchanged, its worker changed), the name is instead the
     SHA-256 of the list of the build's binaries in it, one
     `<sha256>  <name>` line each, sorted, as `SHA256SUMS` writes them.
   - A part whose folder and unit (comments and blank lines aside) are the
     same is left alone.

   **Restart order** comes from `[Unit]` `After=` and `Before=` in the
   candidate unit files (`unit/restart_order.rs`), with all managed installed
   services in the graph, including unchanged and inactive ones. This keeps
   a dependency path through an unchanged service without restarting it.
   Prerequisites come first; where several services can go next, name order
   breaks the tie. The old installed graph is also checked here, for
   rollback. A cycle in either graph refuses the build before installing
   or switching files. Ordering names must be literal: quoted names, escapes
   and specifiers are refused. Repeated directives accumulate; an empty one
   does not clear earlier edges, and continued lines are joined.
   `Wants=`, `Requires=` and `PartOf=` do not themselves establish order.
   This orders restart calls, not service readiness or health (step 9).

   **A reset under way, or the lamp just booted (#6266, `reset_hold.rs`):**
   no switch while pai-setup's reset journal (`/var/lib/pai-setup/reset.json`)
   is there **and the setup marker (`/var/lib/pai-setup/done`) is not**, or the
   journal is under 60 s old: setup writes the journal first, removes it only when
   the wipe is done, and removes the marker right after writing it, so in a real
   reset the two sit together for milliseconds. A journal beside the marker that
   is not new is no reset (a failed unlink of the marker, which `reset` reports
   and leaves the lamp running, or a restore; `pai-setup serve`, which would
   remove it, never runs on a lamp whose marker is there): the round says so and
   goes on, so it can never hold a lamp for good. A journal dated ahead (a clock
   that jumped) has no age and is not new. The round also does not switch in the
   first 180 s after the boot (`/proc/uptime`; one that can't be read holds
   nothing; and not for the first update after setup, #6284, which is wanted
   right after the boot's setup and would be lost, so only the journal holds it),
   when setup's recovery of a cut reset may still be running.
   The round ends `not switched: …` (status 4, `not-quiet`), nothing is refused,
   and the next round looks again. Looked at before the fetch and again after
   the quiet wait, before anything is written.

   **Choosing the setup walk.** With `pai.target` installed, the updater
   reads `pai-voice.service` directly even if the old name remains an alias.
   Before the switch it reads `lamp-voice.service`, `LAMP_ONBOARDING` and
   `LAMP_ONBOARDING_FILE`, defaulting to
   `/var/lib/lampOS/voice/onboarding/progress.json`. It ignores progress
   from the other layout. When onboarding is on and setup is done, missing
   progress defers agent installs but permits an owed first update. Once
   any step is recorded, that exception ends. An incomplete walk then
   holds the round before fetch or during the quiet wait, subject to the
   normal limit. A complete walk permits agent scheduling again.

   **The setup walk under way (#3689, `walk.rs`):** a build with changes
   is not fetched while the person is being walked through onboarding.
   Under way means setup is done (`/var/lib/pai-setup/done`) and the
   voice's onboarding file has no outcome for one of
   `pai_msgs::ONBOARDING_STEPS`, the voice's nine step ids, the same since
   the 7071 image. The file is the one the installed `pai-voice.service`
   names in `PAI_ONBOARDING_FILE`, else
   `/var/lib/pai/voice/onboarding/progress.json`. A `later` step has an
   outcome, so a walk left for later is over. No file counts as under way
   when that unit sets `PAI_ONBOARDING=on`, as the product's does: the
   7071 voice writes the file only at the first step's end, so the walk's
   hello and its wait for the person to sit have none (Tests' and Third's
   P2 on #4455). Without it, no file is no walk (onboarding off). A file
   that can't be read, or isn't the walk's, is no walk. The round then ends
   `not switched: the setup walk is under way: held, round N of 8` (status
   4), and the next round looks again. The walk is looked at again at each
   second of the switch's quiet wait (step 7), so a round begun before the
   walk's file (its first step, or before setup's `done`) is held there
   the same way, with its new folders installed beside and nothing
   switched (Tests' P2 on #4455). At most 8 rounds on a lamp, 2 hours
   at `serve`'s 900 s: the count is kept in `walk-held` in the records and
   never reset, so a walk left half done never holds updates for long, and
   a redo weeks later is held only for what is left of the 8. The app's
   Check for update starts a round at once (#4153), so each one during a
   walk spends a held round too. Counting rounds needs no clock, which a new lamp may
   set only after its setup. A count that can't be read or kept holds
   nothing. Only the voice's unit file itself is read, not its drop-ins
   (`pai-voice.service.d/`, `/run/systemd/system`), so two kinds of lamp are held
   once, for up to the 8 rounds: one whose drop-in turns onboarding off,
   and a set-up lamp whose voice walks but never wrote its file (an office
   lamp that skipped its walk), on its first round with this build (Tests'
   P3 on #4455). **Why:** the first customer lamps ship reset, and their first
   update comes within the hour of their setup, while their first voice
   leads the walk. The quiet gate (step 7) keeps a switch off a sentence,
   but a walk waiting silently for the person reads as resting. A climb
   (lamp-update's own switch) is not held: it restarts only lamp-update. With
   `PAI_FIRST_UPDATE=on`, no round is held while the first update after
   setup is owed (`/var/lib/pai-setup/first-update`, below): the walk
   has not begun, and the round says `the setup walk has not begun: the
   first update after setup is owed, so the round is not held`.
5. **Room.** The disk `/opt/pai` is on must hold every file of every
   new folder, counted whole as if nothing could be linked, plus
   `--keep-free-mb` (256). Otherwise refused, before anything is written:
   `the disk has N MB free; the new build needs M MB beside the old one,
   and 256 MB are kept free`.
6. **Install beside.** Each new folder is filled as
   `.<name>.lamp-update` in the same parent, each fetched file hashed as it
   is written and compared with the manifest, synced; only when every
   folder is whole is each renamed to its name. A file that does not match
   (or does not come) removes every folder being filled: nothing is
   installed. The folders made are recorded. With `--apply off` the round
   stops before this step, and prints the plan with each unit's changed
   lines.
   **The skills still load** (the first builder on #1722), judged on the
   folder as the round will leave it. With the build's product skills to
   write (below, "The product's skills"), the lamp's skills folder is
   copied to `skills-staged/` in the records and the writes are made there
   only; without, the folder itself is judged. When the skills part changes
   folder or product skills are written, the build's `pai-skills list --refusals --dir
   DIR` on that folder (the unit's `--dir`, else `/var/lib/pai/skills`)
   and the running one's on the lamp's folder are read, each killed after
   30 s, and the staged copy is removed. If the binary rejects the flag
   (status 2), the updater retries plain `list`. Only a typed `missing_part`
   for a known part permits a newly skipped skill. When no blockers remain,
   the round names the skills and parts and proceeds. A mixed refusal names
   only the blockers. Plain text such as `needs air` carries no exemption.
   Any other skill that loads now and that the
   build would not load (a skill of the person's, or a file of the lamp's
   own, from before #1698's `[permissions]`, under a pai-skills with its
   checks) refuses the build before the quiet moment, nothing written or
   switched: `build N's pai-skills would not load these skills of DIR,
   which load now: mine (voice/heard is not in [permissions] topics); ...`.
   Every round tries again, and switches once they load. A skill both
   refuse holds nothing back. A running pai-skills older than `list`
   (status 2: `list` and the checks came together) loaded every folder; a
   build's that cannot list the folder fails the round, nothing switched.
   Not run with `--apply off`.
7. **The quiet moment.** Before anything is switched: the voice says on
   the bus that it is resting (`voice/state`, said once a second, at most
   3 s old), nothing was heard or said (`voice/heard`, `voice/said`) and the
   voice was in no other state for 45 s, and the program has watched that
   long. Listening means it hears someone, so only resting is quiet. A
   lamp asleep or muted for privacy says no state, only its mute
   (`voice/mute`, once a second, at most 3 s old, #3770): muted, with the
   reason `sleep` or none, is quiet at once, since its microphones are
   closed and no turn can be cut (not while a fresh `voice/state` says a
   turn). The round plays no sound and shows nothing on the ring, so a
   sleeping lamp is switched silently; the voice comes back asleep from its
   saved mute record, and the watch (step 9) reads `robot/health`, where
   it says it is well with its microphones off, not `voice/state`. The
   bus, not that record, is read: while an awake voice runs, its record
   holds the restart guard's mute. A mute restored
   by that guard after a fault reads on the bus as a mute with no reason
   and counts too: its microphones are closed as well. Without
   `PAI_HEAD_TOUCH=on` and `--controls-mute` the voice says no
   `voice/mute`, and a muted voice there still cannot be judged. The
   privacy slide closed is quiet at once too (the first builder on #4710):
   its mute isn't `voice/mute`'s, and a voice it muted says no state, so a
   lamp left on privacy took no update. The round reads the voice's newest
   lease (`voice/privacy`, renewed every 10 ms) without subscribing, as
   pai-control does; a valid one at most 3 s old with `physical_muted`
   true is quiet, under the same "not while a fresh `voice/state` says a
   turn" (`quiet.rs`, `world.rs`'s `BusEars::slide`). A
   voice that says nothing on the bus cannot be judged and is not switched;
   a voice whose unit is not running hears nobody and is no reason to wait.
   The wait says "waiting for a quiet moment: <why>" once, after its first
   one-second look at the bus, so the reason is what the voice said and
   not the empty gate's "says nothing" (each round's gate starts empty).
   No quiet moment within `--quiet-wait-s` (3600): the new folders stay
   installed beside, nothing is switched, status 4, and the next round tries
   again.
8. **Switch.** The units as they are, each moved link with the build it
   names, and the journal are written. The journal includes the validated
   old startup order of every changed unit, including inactive units,
   preserving dependency paths through unchanged units. Then the new units (a product part's
   only if the build changed it), `systemctl daemon-reload`, and each
   product part's `current` replaced whole: a new link made beside as
   `.current.lamp-update`, renamed over it, the folder synced. Quiet is asked once more: if
   someone spoke meanwhile, the old units go back and nothing is restarted.
   Then the build's product skills are written (planned again first, as the
   lamp may have changed a file while the round waited; each file's bytes
   before are in the journal, written with it). Each changed unit that was
   running is then restarted in the candidate graph's startup order, except
   the voice: when a running part before it restarts too, the voice is
   stopped first and started again at its own place in that order, after
   the parts it reads (see "The voice stopped first" below). A
   unit that was not running is switched without being started.

   **Completed product Setup:** `pai-setup.service` may still be serving
   the phone for its ten-minute grace period, or may have ended while the
   update fetched its files. Restarting it after `/var/lib/pai-setup/done`
   exists stops that process, but the unit's condition prevents a new start.
   Leave it alone: its files and link update for the next setup, without a
   restart or a new watch. This exception requires the exact product unit
   declarations both before and after, the normal installed unit directory,
   a regular completion marker and no unknown unit fragment or drop-in.
   Only install's exact unit-local exit-note hook is allowed. A fresh bounded
   `systemctl show` query must also report the loaded canonical identity,
   exactly that one name, the canonical installed fragment and no drop-ins
   except that hook. Aliases (including loaded aliases no longer on disk),
   custom search paths, failed queries and incomplete metadata retain normal
   restart/watch. The manager is queried only after filesystem recognition,
   after reload, independently on both forward and recovery paths. Reads are
   nonblocking, refuse nonregular or symlink override inputs, and cap each
   file at 16 KiB and each drop-in directory at 128 entries. The ordinary
   merged-`/usr` library alias is checked through its destination. Missing
   completion, a custom unit, a condition reset or uncertain overrides
   retain the normal restart and watch. Completion is checked again after
   inspecting overrides and querying the manager, at selection time; this does not lock out a
   simultaneous reset. The earlier activity snapshot remains unchanged.

   **The voice stopped first (#3689, the first builder's yes on 30 Oct):**
   when the voice is running and a running part before it in startup order
   restarts too (pai-controls, Memory, Ears, ...), the round reads queued
   speech and checks the 45 s quiet gate once more, then stops the voice
   with a plain `systemctl stop`, while pai-controls is still up, and the
   journal says `the voice is stopped before the parts it reads restart`
   (between `switching to build N` and its end). That is a
   clean stop with nothing in flight, so no build's voice arms its restart
   guard (#960), not even one from before `1c88f2dbd` (#4280). Then the
   other parts restart in startup order, and the voice is started at its own
   place in it, after its prerequisites (its `After=`), as the new voice. The
   parts ordered after it (Body, Expression, Skills) restart after it, as at
   boot. On lamp-9adf's 8899 → 8999 round (30 Oct): voice stopped at
   23:39:26.81, cloud and setup-reset restarted, voice started at 27.17,
   then Body, Expression and Skills from 27.29. If no quiet moment arrives within `--quiet-wait-s`, the
   changes are put back and nothing has been restarted. The voice is marked
   restarted at its stop, so a part that fails later puts it back, and the
   old voice is started again. A sentence begun while a prerequisite
   restarts reaches no voice and doesn't hold the switch: the lamp isn't
   listening for those few seconds, inside a moment already judged quiet.
   A round with no other running part before the voice restarts the voice
   as before, with the quiet gate at its own boundary. It applies only when
   the voice itself changes: a round that leaves the voice as it is
   restarts the parts it reads under it, which a voice with #4280 survives.
   The 7071 lamps' first update always changes the voice (Fourth's P3 on
   #4431). A cut just after the voice's stop leaves it stopped, and the next
   start's recovery puts the old unit back and starts the old voice
   (`a_switch_cut_after_the_voice_was_stopped_first_starts_the_old_voice_again`).

   **Why:** the order before this restarted pai-controls first. The old
   voice's run then closed on an unreadable privacy switch, its own stop
   came about 0.5 s later, and a voice from before train 347
   (`1c88f2dbd`) kept its restart guard's mute: the lamp came back muted
   until a head tap (lamp-06c1, 8474's round, 29 Oct). The voice's own
   release ([controls.md](controls.md), "A switch unreadable, then the
   stop") runs in the voice being stopped, so it can't help a lamp updating
   from a build without it. The ten customer lamps are on the 7071 image:
   their first home update climbs to the new updater first, so this
   updater's order is what runs their round (Tests' 7071 → 8670 run and
   trace on #3689, 29–30 Oct). Old voice and restarted new servers still
   need compatibility in both directions; restart order does not make the
   round atomic.
   **pai-body's one retry (#7067).** A part whose restart systemd refuses
   puts the build back. pai-body alone gets one more try first: its start
   refuses a joint already under load beyond its start limit, and the
   refused start lets go of the joints. So when pai-body's restart is
   refused, the switch says `pai-body's restart was refused (…); tried once
   more after 3 s, its let-go`, waits 3 s (`round::BODY_LET_GO`), clears
   its start count (`systemctl reset-failed pai-body.service`), and
   restarts it once more. pai-body allows 3 starts in 600 s
   (`StartLimitBurst=3`, `Restart=on-failure` after 15 s): without the
   reset, the refused start, the retry and a put-back's restart would leave
   systemd's own restart at `start-limit-hit`, and the old build's body
   down. With it, the retry spends no more of the count than a refused
   restart did before. If that stands, the journal says `pai-body's
   restart tried once more: it stands` and the switch goes on to the watch.
   If it is refused again, it says `pai-body's restart tried once more:
   refused again (…)` and the build is put back as before. Any other part's
   refused restart puts the build back at once, with no retry.

   **Why:** on lamp-fc4b (13050, 14 Nov 16:00) the new lamp-body refused its
   first start because `wrist_pitch` already carried load 208 against its
   start limit of 170. Its second start, 2 s later, stood, but by then
   lamp-update had put 13039 back and refused 13050. The same switch to
   13059 at 16:47, with the wrist not loaded, stood at the first start. A
   customer lamp resting against something would miss an update the same
   way.

9. **Watch.** Every second for `--watch-s` (60): each restarted unit must
   not fail, stop, be in `auto-restart`, be started again by systemd
   (`NRestarts`) or change process (`MainPID`). At the end it must be
   running, and if it was in `robot/health` before the switch it must be
   there again, not stale, and not in error unless it was before. A part
   that never reported is judged by systemd alone. A state query that fails
   (`systemctl show`, at most 5 s) is not known yet and is asked again until
   the watch's end; only one still failing then puts the build back
   ("systemd cannot be asked"). A unit made to end by itself
   (`judge::ENDS_BY_DESIGN`: `pai-waking.service`, the waking face, which
   ends once the voice takes the ring) that is inactive with `Result=success`
   is well, not stopped; one that failed, crashed or is started again by
   systemd is still not well. Before this, an awake lamp put the build back:
   lamp-9adf, 1 Nov, 9276 and 9424, "lamp-waking.service stopped".
   A unit whose restart its own `Condition…=` skipped (`ConditionResult=no`,
   inactive with `Result=success`) is not this lamp's now, as at boot, and is
   well too, when the build left that unit's `Condition…=` lines as the build
   before had them: putting the build back can't make a condition hold that
   neither build owns. One the new build added or changed is its own doing,
   and still puts it back, as does a skip of a unit the build added. This holds
   on every lamp, with no switch, as `ENDS_BY_DESIGN` does. Before this, lamp-52e6 on 6 Nov put 10441 back for
   "pai-tasks.service stopped" (its Harness gone under it), and so would
   every later build. `pai-setup.service` keeps its own rules
   (`setup_lifecycle`): a completed setup restarted and skipped by its marker
   is still not well. But setup's own unit that ran and **ended by itself
   inside the watch because setup finished** (inactive, `Result=success`,
   not skipped by its condition, and `/var/lib/pai-setup/done` there at
   that look, `setup_lifecycle::done`, read by the round at each look and
   told to `judge::Watch::setup_done`) is setup done, not a part stopped:
   the build is kept. Ended without the marker, failed (`exit-code`),
   crashed or started again is still not well. Before this, a customer lamp
   on 12 Nov had 12587, switched by a first update while setup still ran,
   put back and refused for good as "pai-setup.service stopped" (#6820).
   A part **held** (#6113): pai-body after a failed unplug fold stays up
   and still, ready to systemd, its `StatusText` `held, nothing moves: <why>`
   (#5777, [unplug.md](unplug.md)), so systemd alone would call it well. The
   round reads `StatusText` before the switch and at the watch's end
   (`judge::UnitState::held`). Held before and after: not this build's doing,
   and a put-back fixes nothing, so the build is **kept**, its own health not
   asked, and the round ends `held` (`build N kept; held: …` in the journal).
   Held only after the switch: not well, put back as any part is
   (`… held, nothing moves: …, and was not before the switch`). A body that
   says no status (a build before #5777) is judged as before.
10. **Back.** A part not well: the journal's validated old startup order is
    used without rereading the installed dependency graph. Later changes or
    read failures in that graph cannot veto the saved restart order. Every
    changed unit is then written back as it was, reloaded, every moved link named
    its old build again (replaced whole, as at the switch), each product
    skill's file the switch wrote put back as it was (or removed, with any
    folder made for it if still empty; a file the lamp changed since it was
    written is left, and said), and those restarted are restarted again in
    that saved order. Already-restored and inactive members gain no restart.
    After successful file/link restoration, the same completed-product-Setup
    check avoids a spurious restart, including recovery from an older
    interrupted-switch journal. A reset that removes completion restores
    the ordinary restart rule.
    The saved order must name all journal units exactly once, before any
    already-restored prefix is excluded. A present malformed order keeps
    the journal and every restoration prefix intact and starts no new round.
    Older journals without the field reconstruct the old graph from saved
    declarations and unchanged installed units; an unreadable or cyclic
    graph retains the journal before any restoration write. Their journal
    is not rewritten to add an order, preserving later fields it may hold.
    Unless the voice is what failed, queued speech is read at its own
    restart boundary and the between-turn wait runs there (resting, nothing
    heard or said for 5 s; at once if its state cannot be seen). If that
    bounded wait expires, the voice is put back anyway and this is said.
    They are watched again, the outcome says how the previous build is,
    and the build is refused subject to the bounded retries in steps 1–3.
    If installed units cannot be read during cleanup, all build folders
    and their `made` records are kept, with one journal line; unreadable
    inventory is never treated as proof that a live build is unused.
    **What a part not well said of itself goes into the outcome** (#1505):
    the unit that failed on the new build (read before it is put back), and
    the first unit found not well on the old one (the watch stops there),
    each gets how often systemd started it again since this round restarted
    it (`NRestarts`, which a restart asked for flushes) and its own last
    journal line since that restart: `journalctl -u <unit> --since @<the
    restart> -o json`, only entries of the unit's own processes
    (`_SYSTEMD_UNIT`, so not systemd's, systemd-coredump's or journald's
    lines about it), not its main process from before the restart (the old
    build's last words as it stopped), control characters gone, at most 200
    characters. The query uses a 5 s budget (`JOURNAL_WITHIN`) and a 1 MiB
    response cap. It supplies no line if the command fails, the budget
    expires, or the response is invalid UTF-8 or exceeds the cap.
    "build 812 put back:
    pai-tasks.service ended and systemd is starting it again (systemd
    started it again once; its last line: "tasks: storage: Tasks storage is
    unavailable; …")". **Only in the outcome as printed**, to `lamp-update`'s
    own journal (`Outcome::told`): the refusal in `state.json` and the line
    in `log.jsonl` (`Outcome::kept`) hold the reason alone, since a part's
    line can carry what a person said and those files outlive the journal.
    Asked only of a unit found not well, never when systemd itself could not
    be asked; a round that switches asks nothing.
11. **After.** Switched or put back, the folders this program made that no
    unit or link names now, nor any unit or link as it was before the last
    switch, are removed: the lamp keeps its build and the one before. The
    folder `lamp-update.service` starts this program from (install's
    `update/current`) is kept too, since no round switches it (#1680), and
    so is the folder the running binary is in, when it is under
    `/opt/lampOS/update/`: a round started by hand has no unit of its own to
    name it, and after phase 1 of its own switch `update/current` names
    another while it still runs. A folder it did not make (every one installed by hand) is never removed.

### The product's skills

A round places the build's product skill folders from the channel, on by
default (#2014's P2, the first builder's 01:29 and 02:07 on #2014): the
updater a lamp runs is the one install left, and its baked skills
(`install::SETTINGS`) are that install's, so without this a lamp with
folders from before #1698 would refuse every build with #1698's
pai-skills, for good. `crates/update/src/product_skills.rs`:

- **Carried:** `lamp-update manifest --skills skills` writes
  `lamp-product-skills` beside the binaries: JSON (`lampos-skills/1`) of
  every file of each `install::PRODUCT_SKILLS` folder but its `tests/` and
  hidden files, each as text, the bundle at most 1 MiB and 256 files
  (`product_skills::MOST_BYTES`, `MOST_FILES`). Install and the bundle use
  each included skill’s own enabled `skill.toml`. It is listed in the manifest's
  `files` with its SHA-256 and size, as a binary is, so it is signed with
  the manifest. No field is added to the manifest: it denies unknown
  fields, so a new one would make every older updater refuse every build.
  An older updater fetches only its parts' binaries and passes this file
  over. A test holds the bundle of the repository, file for file, to what
  `install::SETTINGS` writes.
- **For which lamp:** one with a pai-skills unit whose `--dir` is
  `/var/lib/pai/skills`, install's folder, from a build that carries the
  file. A pai-skills reading a folder of the lamp's own (lamp-4ace's
  `/var/lib/pai-skills`) is given nothing. The file is fetched in step 3's
  checks (a SHA-256 that doesn't match refuses the build), also with
  `--apply off`, which lists each file it would write or keep.
- **File by file**, from three: the build's before (its SHA-256 in
  `state.json`'s `settings`, the record install keeps, or one install was
  about to write), the build's now, and the lamp's now. Recorded only: one
  already the build's now. Written: every other. A core skill's files are
  the build's, not the person's (the first builder on #1722, 21 Oct), so one
  the lamp changed, or removed after it was recorded, is put back, and said
  (`put back PATH: changed on this lamp; a core skill's files are the
  build's`, or `removed on this lamp`); a put-back of the build puts the
  lamp's text back. Install writes over a changed core skill's file the
  same way and says `put back PATH: changed on this lamp`. **A core skill
  someone turned on stays on** (the first builder on #2585): an update
  changes what the build ships, not what was chosen on the lamp. For a
  `skill.toml` the build ships off, a lamp file that turns it on and is
  not the build's before puts its name in
  `/var/lib/pai-skills-state/on`, beside `off` (one name a line,
  written whole beside and renamed, 0644, read never through a link). One
  the lamp turned off again takes it out. A file a build wrote on (a build
  before shipped the skill on, then this one ships it off, as
  older builds with `PRODUCT_SKILLS_OFF` did) is the build's, not a choice: it goes off
  unless `on` names it (the app's turn-on, `skills.on`, which writes the
  name in `on` even when the file is already on, so an app off then on is
  kept).
  Every skill `on` names is then
  written turned on: install's off line taken out and a top-level
  `enabled = false` made `true`. A lamp with no `on` has none, as before;
  an updater from before never reads it. A name the build no longer
  carries leaves `on`, said once: `NAME is no longer a core skill of this
  build: its turn-on in /var/lib/pai-skills-state/on is dropped`.
  `--apply off` writes no `on`. `lamp-update.service` has
  `-/var/lib/lampos-skills-state` in `ReadWritePaths` for it; a round that
  can't write it says so and keeps the skill on for that round. What #1913
  keeps is the person's otherwise: the skills they turned off
  (`/var/lib/pai-skills-state/off`) and a skill's state there
  (`daily.json`), never read or written by a round; and a folder the build's
  bundle doesn't name (a skill the person installed), never read or written
  but by the guard's copy. A skill the build no longer carries is left as
  it is.
- **When:** judged staged before the quiet moment (step 6), written at the
  switch after the units and links and before any restart (step 8), put
  back with the units (step 10), and recorded in `settings` only once the
  switch is well. A switch cut short puts them back at the next start from
  the journal. A build that changes no part here but its product skills
  writes them without a quiet moment or a restart (pai-skills reloads its
  folder by itself), putting back what it wrote if a file fails, and is the
  lamp's build.
- **The sandbox:** `lamp-update.service` has `-/var/lib/lampOS/skills` in
  `ReadWritePaths`. A round with files to write first makes and removes
  `.lamp-update-probe` there; one that can't (a unit from before) fails,
  nothing switched and the build not refused, so the next round tries
  again: `/var/lib/lampOS/skills cannot be written (...): lamp-update.service
  needs it in ReadWritePaths; nothing is switched`.

Tests (`crates/update/tests/round.rs`):
`a_round_puts_a_core_skills_files_back_and_keeps_the_persons_own`,
`the_guard_still_refuses_a_persons_skill_the_new_lamp_skills_will_not_load`,
`a_build_put_back_puts_the_product_skills_back`,
`product_skills_written_by_a_switch_cut_short_are_put_back_at_the_next_start`,
`a_build_of_only_new_product_skills_places_them_and_restarts_nothing`,
`product_skills_go_only_into_installs_folder_and_only_when_it_can_be_written`;
and `product_skills::tests`, `publish::tests`.

### The commands

```text
lamp-update check|once|serve --channel-url URL [--channel NAME] [--key-file PATH] [--lamp NAME]
                             [--apply on|off] [--every-s N] [--quiet-wait-s N] [--watch-s N]
                             [--keep-free-mb N] [--root DIR] [--bus-root DIR]
lamp-update migration-check|migrate --channel-url URL --release-sha256 HEX
lamp-update migrate --check [--root DIR]
lamp-update migrate-back --release-sha256 HEX
lamp-update migration-health
lamp-update install --channel-url URL [--channel NAME] [--key-file PATH] [--setup on|off] [--robot PATH]
lamp-update harness-off
lamp-update harness-on
lamp-update harness-install
lamp-update agents-preinstall
lamp-update back
lamp-update apply
lamp-update writer-probe
lamp-update writer-refresh
lamp-update sdk-refresh
lamp-update retire-rename
lamp-update check-units --cat FILE [--product DIR] [--image DIR [--variant NAME]]
lamp-update manifest --binaries DIR --deploy DIR --skills DIR --channel NAME --sequence N --commit SHA --files-url URL
                     [--min-updater N] [--models FILE] [--settings on|off] [--image DIR | --journal-image DIR]
lamp-update sign --key-file PRIVATE --manifest FILE --out FILE
lamp-update public-key --key-file PRIVATE
lamp-update --help
```

`writer-probe` prints one line, `lamp-update writer-probe 1 <sha256>`, the
SHA-256 of the file it runs from, and changes nothing. A copy of lamp-update
is run so before it is put at a fixed path (below, "A fixed copy, checked").

`harness-on` puts Harness on the lamp with Harness's own installer and sets
it at boot (#1676), `harness-off` undoes install's Harness at boot, and only that, and
`check-units` says whether a lamp runs exactly the product's units: both
in `docs/install.md` (step 9, and "Checking a lamp runs the product's
units").

`agents-preinstall` runs only while an image is built, in the image's own
root after `install --setup on`: it puts Harness, Hermes and OpenClaw on the
image as a round would (#7274, `docs/install.md`, Phase 4b).

`install` puts lampOS on a blank lamp from the newest build: every product
part through its `current` link, the product units, users and zone, the
product settings and every product skill (`/var/lib/pai/skills/`),
enabled and not started ([install.md](install.md)). A round writes
the units a build carries for this lamp by name. On a product-installed
lamp it also carries the product's own units (#3466, updater level 6, which
an older updater climbs to first): the new text of each `pai-<name>.service`
already installed and started through its `current` link, so a switch in a
product unit comes over the air. At updater level 7 it carries a part's
templates, sockets and timers too, where the lamp has them (below, "A
part's templates, sockets and timers"). At level 8 it adds the product units
`install` puts on a lamp that the lamp lacks, a part new to it among them,
enabled as `install` enables them (below, "A part added over the air"). It
never carries the updater's own unit or the fixed helper units, and never
makes a user or a group. Those still come only with `lamp-update install`
run again (#3689). A round writes the product's settings and tmpfiles the build
carries (below, "Settings and tmpfiles") with `LAMP_UPDATE_APPLY=on` on any
install, or with no apply choice at all on a managed, self-updating product
install. With an apply choice of off or an invalid one, or with no choice on
an unmanaged install, they come only from `lamp-update install`. Product
skills don't depend on the apply switch: a round places the build's
`lamp-product-skills` bundle (above) whenever the installed `pai-skills`
part's unit uses the product folder `/var/lib/pai/skills/` and the signed
build carries the bundle, within its size bound.

On a product-installed lamp, a legacy hash-pinned host template no longer
blocks the linked product template (#3796). It is authenticated and skipped
when a product candidate is carried, with a journal line naming only the unit,
host and installed link path. A host template through `current` still wins,
subject to the same folder/binary validation. Pinned installations retain
their host-specific handling. A by-hand `once` uses the lamp's host name unless
`--lamp` is given; no host-name override is needed to ignore legacy pinned
entries on linked parts. `check` never writes, whatever `--apply` says. `once`
and `check` end with
0 (up to date, switched, or only saying), 1 (refused, put back, failed), 3
(the channel cannot be reached), 4 (no quiet moment, or another lamp-update
or setup's helper held the lock, #4524); a wrong option with 2.
`serve` prints a round's outcome only when it differs from the last. The
defaults: channel `lamp-voice`, key `/etc/lampOS/update/key.pub`, lamp the
host name, bus `LAMP_BUS_ROOT` or `/run/lampos-bus`.

The unit is [`deploy/units/lamp-update.service`](../deploy/units/lamp-update.service),
and on a product lamp [`deploy/product/lamp-update.service`](../deploy/product/lamp-update.service):
the updater runs as root with `Nice=10`, idle I/O and `ProtectSystem=strict`.
It stays outside the product target. The installed 7071 product unit keeps
its original grants for `/opt/lampOS`, `/etc/systemd/system`, the old skills
and skills state folders, the old bus and its own records. No ordinary round
replaces that unit. The settings writer and `lamp-update-apply.service`
still handle writes outside the updater's sandbox.

The offline rename job holds the update lock independently of the updater.
It checks that each new writable directory exists without symlinks and
publishes `lamp-update.service.d/90-pai-product.conf` last in the unit
transaction. This adds only `/opt/pai`, `/var/lib/pai/skills` and
`/var/lib/pai-skills-state`. The optional path prefixes let the updater
start for recovery even if product storage is missing. Reversal withdraws
the drop-in first. Before releasing the barrier in either direction, the job
reloads systemd and restarts the updater to replace its mount namespace.
A failed restart keeps the barrier up. The base unit and recovery units
retain their installed bytes. The sandbox tests in `own_unit_line_tests`
check the original and effective grants.

The feed changes through a drop-in beside this unit that moves a lamp on the
GitHub stable feed to the CDN feed, its `ExecStart` otherwise the same and
the unit file untouched ("Moving a lamp to the CDN feed", above).

When planning a newer product build, the round names an installed regular
`lamp-update.service` as "not carried by rounds; its installed unit is kept"
(#5061). This reports the policy only: the product manifest omits that unit,
so no candidate-byte comparison is claimed. It also names any carried unit
with different text that the plan leaves unchanged because only comments,
blank lines or trailing whitespace differ. A unit written along with a
binary or setting change is not reported as retained. Both notices use the
already loaded unit texts and plan, plus one local metadata check for the
updater's unit: no new network or systemd calls, no unit contents in the
journal, and no repetition when the installed build is already up to date.

### Its records

In `/var/lib/lampos-update/` (`records.rs`), each written whole:
`state.json` (the build the lamp runs and the one before, up to 32 builds
refused with why, the folders made, the SHA-256 of each product setting as
`install` last wrote it and of each it is about to write, and whether
systemd is still owed an install's `enable`), `journal.json` (only while a switch is
under way; for a product part it holds the link and the build it named, so
a switch cut short is put back by the link too, and each product skill's
file the switch writes as it was before), `skills-staged/` (only while a
round judges the skills folder as it would leave it), `previous/` (the units
before the last switch, and for each product part `<unit>.link`, one line:
the link and the build it named; the way back by hand), `log.jsonl` (what a round that
switched, held, put a build back, climbed or failed said, in one line with
`lines` before its end (#6266: the journal is RAM on the product lamp, about the
last 40 minutes and empty after a reboot; at most 200 lines of 400 characters,
and none for a round that did nothing, was refused again or was not quiet; a failed
round whose lines are, word for word and in order, the lines of the last kept entry of the same event keeps none again (the compare is exact: one line that differs, a new file or build number included, keeps them all again), its end still written); the end of
every round that held the lock, marked `"round": true` with its build, a
self-switch's `self-confirmed` and `self-put-back` too; and three lines that
end no round: `journal-set-aside` for a `journal.json` it couldn't read,
`self-unread` for a `self.json` it couldn't read this time, and
`self-set-aside` for one it set aside; past 1 MiB begun again with one old
file kept) and `lock`. Every line it says also goes to its
journal (`journalctl -u lamp-update`).

The records stay root's alone. What a part may know of them is said on the
bus instead: a round that acts says `update/status` (#2194,
`pai_update::status`) as each phase begins (`checking`, `fetching`,
`switching`, `watching`, and `restoring` for a rollback's put-back) and
`idle` with its outcome's name and build when it ends, with the build
`state.json` says the lamp runs and no reason text. For a round that refused,
failed, rolled back, was unreachable or found no quiet moment, the end also
says where it stopped by a fixed name (`reason`: the last phase it said, or
`models` for `WaitsForModels`). A refusal, failure or rollback also keeps
the verified sequence when known and a [fixed cause](cloud.md#update-counts)
in the synced end. Restart restores these and the phase. A self-update
that failed to confirm uses the sequence saved in `self.json` when available.
A failed signature check never supplies a target from the untrusted file.
An end says when its round began
(`started_at_unix_ms`, its `checking`), for #1683's update alerts. A round
that ends before its first phase, such as one whose lock is taken
(`round.rs`, the lock before `checking`), says neither. One whose lock is
taken by another holder (another lamp-update, or setup's helper restarting
a part under it, #4490) ends `not-quiet`, not `failed`: nothing was tried,
so no update alert says a failure, and the next round tries again. A lock
that can't be taken for any other reason is still `failed`. A new updater's confirmation of its own switch is a round's
end too, `self-confirmed` with the build its dry round found, so it is the
last result the new updater says when it starts telling. A round's end is logged
in `log.jsonl` with `"round": true` and its build, synced with its folder
(the root mount's `commit=600` would otherwise lose it to a power cut within
10 minutes; the log's other lines are not synced), and read back when
lamp-update starts, so the last result outlives a restart and its own
switch. It is said again every minute and lasts three, so a lamp-update that
died mid-round reads stale.
pai-cloud answers the app's `update.status` from it ([cloud.md](cloud.md)).
A bus that cannot be used is said once, and the round goes on. The other
way, the only thing a part may ask of lamp-update is a round sooner
(`update/check`, #4153, above); a bus or topic that cannot be subscribed to
is said once, and `serve` waits as before.

### Manual rollback within the renamed layout

Use the commands below only when **both builds use the same renamed
layout**. Check the saved units and link destinations in
`/var/lib/lampos-update/previous/` first. The example assumes that
`pai-voice.service` and `pai-body.service` were running before the switch.
Restart only the previously running units, using their saved names.

**Stop here if the rollback crosses the rename.** A backup containing
`lamp-voice.service` and `lamp-body.service` belongs to the old layout.
Do not copy those units into a running renamed installation or restart
`pai-voice` and `pai-body` against the old data. That rollback requires
the updater's migration recovery procedure, including restoration of the
original data and verification for each person. Replacing service files
and links alone cannot restore it.

```sh
sudo systemctl stop lamp-update
sudo cp /var/lib/lampos-update/previous/*.service /etc/systemd/system/
sudo systemctl daemon-reload
# each product part: point its link back, replaced whole
cat /var/lib/lampos-update/previous/*.link | while read -r link build; do
  sudo ln -sfn "$build" "$link.back" && sudo mv -T "$link.back" "$link"
done
sudo systemctl restart pai-voice pai-body   # only if both were running
```

Going back across #1798 on a lamp whose pins the factory step wrote: a
Controls from before it wants `controls.json` to name exactly the pins'
head pads, and install's `controls.json` now names four. Name the pins' own
pads in it (`"head_pads": ["head-1", "head-2"]` for two) before restarting
`pai-controls`, or it won't start, and on the privacy route the lamp then
hears nothing (install.md).

### Reading a round from the journal

Each line is `lamp-update: <text>` in `journalctl -u lamp-update`. A round
ends with one line, its outcome as `round::Outcome` writes it. The same end
has a name in `log.jsonl` (`outcome`) and on `update/status` (`last`), from
`Outcome::kind`; **that name is never in the journal**, so a run sheet greps
the text below, not `self-switched` or `self-confirmed` (#4561's P2). `serve`
says an end only when its text differs from the last one it said in the same
run, so a lamp up to date for hours says `up to date: build N` once per run of
`serve` (again after a restart, a self-switch or a climb). A `once` or `check`
by hand prints its end on standard output with no `lamp-update: ` before it;
only a self-switch or a climb goes to the journal's form, before its `exec`.

| The journal line begins | Its name | Means |
|---|---|---|
| `up to date: build N` | `up-to-date` | nothing to do |
| `nothing changed: …` | `unreachable`, `nothing-published` | the channel couldn't be read, or has no build |
| `refused, nothing switched: …` | `refused` | the build isn't taken. `…: build N needs updater M or newer, and this is updater K; …` (`TooOld::why`) means **no climb**: `LAMP_UPDATE_SELF` off, the build not newer, its updater put back before, or its updater not this channel's (each ends `…; waiting for a newer updater`); or the build carries none (`…; it carries no lamp-update, so waiting for a build that does`) |
| `not switched: …` | `not-quiet` | tried again next round: `no quiet moment in S s: …`, `the setup walk is under way: held, round R of 8`, `a reset of the lamp may be under way …`, `the lamp booted N s ago: no switch in its first 180 s …`, or `another lamp-update is at work` |
| `switched to build N; every part is well` | `switched` | the parts switched and the watch passed |
| `switched to build N and kept; held: <unit> held, nothing moves: <why>` | `held` | the parts switched and the watch passed, one unit held as it was before the switch (#6113, step 9): the build is kept, the hold needs a person (unplug.md); the cloud alert tells it as `done` |
| `build N runs; lamp-update switches from its build A to B, which must confirm itself` | `self-switched` | a new updater, after the parts switched and their watch passed (or with none to change). That round writes this end instead of `switched to build N; every part is well`. It does so whenever the build carries a lamp-update other than the running one, as 8999 → 9063 did (lamp-9adf, 30 Oct): lamp-update's own code was unchanged, but it embeds the product's units, and `pai-voice.service` changed. Builds are reproducible, so between builds whose lamp-update is the same (9101 to 9118) the end is `switched …`. A promote spans many builds, so it mostly ends this way: 9 of the 10 stable promotes since 8327 changed lamp-update, and 8545 kept 8525's |
| `build N needs updater M; lamp-update switches from its build A to B, which the build carries, and takes nothing else of it until that one has confirmed itself` | `self-switched` | a **climb**: only the updater the build carries is taken |
| `build N put back: …; the previous build is well`, or `…; the previous build is not well either: …` | `rolled-back` | the parts were put back (the watch, or a start that failed). The second ending, the old build failing its own check too, is the one to post at once; grep `build N put back:` for both |
| `failed: …` | `failed` | an error, said with why |

Inside a round: `installed <folder> beside <folder>` for each new folder
(a self-switch's or a climb's updater too, before its own line),
`switching to build N`, `waiting for a quiet moment: …` (once per wait),
`the voice is stopped before the parts it reads restart` (see "The voice
stopped first"), `lamp-update switches to its build B; it must confirm
itself within M min` before a self-switch's end, and `putting build N back: …`
before a `put back` end.
After a self-switch or a climb, the new updater says
`confirmed: lamp-update runs its new build` once its dry round passes
(`self-confirmed` in `log.jsonl`), or `not confirmed yet: …` and
`not confirmed: …`, each when its text changes, looking again every 30 s
(`main.rs`). A climb's parts switch follows the confirm in the same `serve`
run. A new updater that never confirms is put back by `lamp-update-back`,
in its own unit's journal (`journalctl -u lamp-update-back`, lines
`lamp-update-back: …`), not `-u lamp-update`. Tests
(`crates/update/tests/journal_lines.rs`, #4606): each end's words and name
above, `TooOld::why`'s two endings, `walk::held` and the lock's words; the
confirm line is `self_cli_exec`'s (Linux).

### Every line a round says

Between its first line and its end, a round says what it did and what it
left, each as `lamp-update: <text>` in `journalctl -u lamp-update`. Here they
are by the step that says them, with `…` for what changes (`round.rs`'s
`Round::say`). A line added to the round without a row here fails
`journal_lines`'s `every_line_a_round_says_has_a_row_in_updates_md`.

| The journal line | Said when |
|---|---|
| **The settings writer** (`refresh_writer`, before a build is looked at, in a round that applies) | |
| `the settings writer is now build …` (with `, but its folder could not be synced` when its folder couldn't be) | `lamp-update-writer.service` refreshed `lamp-update-back` to this lamp-update's build |
| `the settings writer is not refreshed: …` | the refresh couldn't be asked or didn't run: the writer the lamp has stays |
| `lamp-update-writer.service ran, and the settings writer is not build …` | the unit ran, but the writer it left isn't this build's |
| `the settings writer refreshed has proved itself (its back ended well): the copy before is removed` | a refreshed writer's first `back` ended well |
| `the settings writer refreshed is put back (its back failed): the copy before is the writer again` | a refreshed writer's first `back` failed |
| `the settings writer refreshed is put back (its first apply failed): the copy before is the writer again, and this lamp-update may be asked to be it again` | a refreshed writer's first `apply` failed: the build is refused, the writer is not (#5539) |
| `lamp-update: <why>; asking again in N s` | the channel answered 5xx or gave no answer before any of a file came: it is asked for again after 2, 5 and then 10 s, within the file's own time; the round goes on if a later try brings it |
| `the settings writer could not be put back or proved (…): …` | either of those two asked of the unit, and it failed |
| `the settings writer's back failed in a run that began before it was refreshed: the next back judges it` | the failed `back` may be the copy before's, so nothing is put back for it |
| **The journal** (`acting`, at the round's start) | |
| `the journal could not be read (…): kept as …, and the units are taken as they are` | a `journal.json` it can't parse is set aside, and the round goes on (#1505) |
| `putting build N back: the switch was cut short (lamp-update stopped, or the lamp lost power)` | a journal left by a switch that didn't finish: that build is put back |
| `build N is not refused: cut short T of 3 times in a row; the next round tries it again` | that put-back finished, below the third cut-short in a row of build N: the next round takes it again (#6266) |
| `the journal cannot be marked with why build N is put back: …` | a put-back for a fault of the build left the journal, and its reason couldn't be written into it: the next start would take it for a cut-short |
| **What the build brings** | |
| `build N keeps its startup refusal and attempt limit` | an owner check asked to retry a refused build whose attempt limit still applies. The check cannot erase the refusal or grant another switch. |
| `refused, nothing switched: build N has spent its startup retry` | the sequence is at or below the saved retry limit, even though its individual refusal is no longer in the list. A newer build can still be considered. |
| `refused, nothing switched: build N waits for healthy restored parts` | the restored services or their health no longer pass the check just before switching. The retry is still available. |
| `failed: cannot record the second attempt: …` | saving the attempt history failed before the switch journal was written. No switch began. |
| `build … was put back while a part was held by a passing local state; after … it is tried once more` | a build refused as `held` (a kept unplug request, #6266) after 24 hours or on another boot than it was refused on: its refusal is dropped and the round goes on; one more try, a refusal of it again is final |
| `/var/lib/pai-setup/reset.json is beside the setup marker and is not new: a failed unlink or a restore left it, not a reset, so it holds nothing` | a reset journal over 60 s old with the setup marker there (#6266): said, and the round goes on |
| `lamp-update.service is not carried by rounds; its installed unit is kept` | a new product build is planned and the installed updater unit is a regular file; policy only, since the manifest has no candidate text for it |
| `… is kept: only comments, blank lines or trailing whitespace differ` | a carried unit has such text differences and the plan leaves it unchanged; never for a unit being rewritten with a binary or setting change |
| `installed … beside …` | each new folder, a self-switch's or a climb's updater too |
| `fetched … into …` | a model the build pins, fetched into the model store |
| `kept …: it is not the pinned model` | a model file at a path of its own that isn't the pinned one: the lamp's, kept |
| `… pointed at its pin … again (it named …)` | an up-to-date round or a put-back found a model link naming another store entry than the build the lamp runs pins, and pointed it at the pin (#9317) |
| `… left at …: its pin … is not whole in the store` | the same, with the pinned entry missing or not its SHA-256: the link is left, nothing fetched, the round goes on |
| `… is not added: it runs as …, which this lamp lacks; lamp-update install makes them` | a product unit the lamp lacks runs as a user or group it doesn't have, which only `install` makes |
| `… is not added: this lamp-update does not know how install enables it; a later round adds it` | the build carries a product unit this lamp-update does not list, and it is not an ordinary service (a socket, a timer, a path, a template), so a round of an updater that lists it adds it |
| `… is not added: it does not start a part through its current link`, or `…: [Install] … is not written by a round, so it is not added`, or `…: "<target>" is not a unit a round enables it by, so it is not added` | the build carries a product service this lamp-update does not list, and its text starts no part through `current` or asks for a link a round does not write; it is left and the build is taken |
| `skipping pinned … for …: the installed part uses …current` | a unit pinned for this lamp is passed over, because its part runs through its `current` link |
| **Settings and the image** (`settings_of`) | |
| `build N's settings are not written (…): LAMP_UPDATE_APPLY=on is not set` | the build has settings, and the switch for writing them is off |
| `build N's image files are not written: LAMP_UPDATE_IMAGE=on is not set` | the build has image files, and their switch is off |
| `the image's files are not written: they cannot be read: …` | the image's files in the build can't be read |
| `the image's files are not written: /etc/autonomous/hardware-profile names no variant` | the lamp's hardware profile says no variant |
| `the image's files are not written: /etc/autonomous/hardware-profile cannot be read: …` | the hardware profile can't be read |
| `kept …: …; the build's is not written` | a setting the lamp changed itself is kept, with why |
| `the image's files were not written (…): this lamp's lamp-update-back is older than them, so install again` | `lamp-update-apply` didn't record them: an older `back` passes them over |
| `/etc/pai/setup/reset-plan.json was not written: this lamp's lamp-update-back is older than it, so install again` | the same for the reset plan (#806) |
| the second route's settings | `install`'s own lines, as it says them ("The second route's services in a round") |
| **The product skills** | |
| `build N skips skills for parts this lamp lacks: …` | the build's `pai-skills` would stop loading a skill that loads now, and only because the lamp lacks a part the skill needs (`needs`): the build is taken all the same, and the line names each such skill with its part. Any other reason, or a part this build does not know, still refuses the build (`refused, nothing switched: … would not load these skills …`) |
| `put back …: …; a core skill's files are the build's` | a core skill's file the lamp changed, put back once it's written |
| `placed N files of the product skills` | the build's skills written: in the switch, or alone when the build changes no part (`place_alone`). N counts the files written or put back this round (`product_skills::backs`), not the bundle's: one already the build's is only recorded, and a switch that writes none says nothing (9063 to 9276, 31 Oct: 4, `pose`'s two and `welcome-back`'s two) |
| **The switch** (`switch`) | |
| `waiting for a quiet moment: …` | once per wait, with why it isn't quiet yet |
| `the owner asked to update now: the switch waits for no quiet moment` | the owner's Update now (#7517) started this round, or took over its wait for quiet |
| `Update now: the voice gave way; switching` | an Update now round's moment for the voice ended in its 3 s of quiet: the switch goes on |
| `Update now: no quiet in 10 s (…); switching anyway` | an Update now round's 10 s for the voice passed without 3 s of quiet: the switch goes on anyway |
| `Auto update is on: the switch waits for no quiet moment` | the owner's Auto update (#8769, "Auto update" below) takes this round's switch: it gives way as Update now does, then `Auto update: the voice gave way; switching` or `Auto update: no quiet in 10 s (…); switching anyway` |
| `not switched: Auto update is off: the new build waits for the owner's Update now` | the owner turned Auto update off (#8769): the round ends `not-quiet` and only Update now switches |
| `adding <unit>` | the updater is about to publish the staged path or slice and any missing enablement links. A local entry can still prevent publication |
| `switching to build N` | the parts' switch begins |
| `… is moved aside to …, the build's pai-body taking the servo's own acceleration cap (#7946)` | a switch that changes pai-body, after its journal is saved: the factory's acceleration drop-in (`head_touch::acceleration_only`) is copied into the records' `aside/` folder, never deleted, and taken from its place |
| `… is put back where it was (#7946)` | a build put back, or a round cut short: that drop-in written back where it was, before the reload, for the old pai-body |
| `/etc/systemd/system/lamp-hatv2-reset.service is moved aside to …, the build's Controls reading BT_3, the reset, itself (#9865)` | a switch that restarts a pai-controls whose executable reads `button_chip` (its bytes name the field, `hatv2_buttons::reads_button_chip`: every Controls from #11342 on, none before; its unit changes, or it reads pins the round writes) on a HAT v2 lamp whose pins, the file its unit names with `--pins` as the round plans to leave it, name BT_3 in `button_chip`: the kit's reset stand-in (its own unit, word for word) is stopped, copied into the records' `aside/` folder, never deleted, and taken from its place |
| `gave HAT v2's buttons (button_chip: BT_2 the primary, BT_3 the reset) to /etc/lampOS/controls/controls-pins-hatv2.json, the kit's pins Controls starts from; as it was, it is kept in … (#9865)` | the same switch on a lamp with the kit's dev drop-in, before the stand-in moves: the kit's pins, which the drop-in copies over Controls' before each start, gain the section |
| `… is put back where it was (#9865)`, `lamp-hatv2-reset.service is started again (#9865)` | a build put back, or a round cut short: the kit's pins and the stand-in's unit written back before the reload, then, once the units are back, the stand-in's start count reset and the stand-in started |
| `/etc/systemd/system/lamp-hatv2-reset.service is put back where it was: the pins Controls reads, PATH, don't have it read BT_3 as written (#9865)`, `lamp-hatv2-reset.service is started again (#9865)` | the same switch, once the settings are written, when the pins Controls will read don't name BT_3 after all (a settings writer older than this lamp-update gives no `button_chip`): what it moved aside for HAT v2 is written back, systemd reloaded and the stand-in started, before Controls is restarted; the switch goes on |
| `/etc/systemd/system/lamp-hatv2-reset.service is put back from …/aside/lamp-hatv2-reset.service: the build's Controls doesn't read button_chip, so BT_3, the reset, is the stand-in's again (#9865)`, `lamp-hatv2-reset.service is started: it reads BT_3, the reset (#9865)` | a later switch that restarts Controls on a build whose executable cannot read `button_chip` (any before #11342: a promote put back, stable 21233 again), on a lamp whose stand-in an earlier round moved aside (nothing at its path, the kit's own unit in `aside/`): after the journal (`Journal::stand_in_back`) the unit is written back before the reload, and once Controls is restarted, its start count reset, the stand-in is started, before the parts are watched |
| `/etc/systemd/system/lamp-hatv2-reset.service is taken away again: the build put back reads BT_3 itself; kept in … (#9865)` | that switch put back, or cut short: the stand-in it wrote back is stopped and its unit taken from its place before the reload, so the Controls put back, which reads BT_3, has its line; the copy stays in `aside/` |
| `wrote …: the exit note install writes, which its unit was without` | a switch on a managed updater, before the reload: one of Cloud's fixed services, on the lamp or written by the round, had no `UNIT.d/exit-note.conf`, so `install`'s note is written (0644); one there is kept (#7135, "A part added over the air") |
| `… is not written: …; the round goes on` | that exit note could not be written (its folder is a file, say); it is skipped, not listed as written, and the switch goes on (#7166) |
| `the voice is stopped before the parts it reads restart` | see "The voice stopped first" |
| `pai-body's restart was refused (…); tried once more after 3 s, its let-go` | pai-body's restart in the switch was refused; it is tried once more after 3 s (#7067, "pai-body's one retry") |
| `pai-body's start count is not reset: …` | before its one retry, pai-body's start count (`systemctl reset-failed`) could not be reset; the retry is still made, and may then meet systemd's start limit (#7067) |
| `pai-body's restart tried once more: it stands` | that one retry stood; the switch goes on to the watch |
| `pai-body's restart tried once more: refused again (…)` | the retry was refused too; the build is put back |
| `setup is complete; its phone grace period is not restarted` | a completed setup's unit changed, and isn't restarted |
| `the first update after setup: setup is done; its phone grace period is not restarted` | the first update after setup, before the walk: setup is done and its new unit still skips once done, so it isn't restarted though its unit differs from this build's (#6284) |
| `started pai-setup-recover.service` | the switch's watch passed and the build is kept; recovery is enabled (#4863, "A part added over the air") |
| `pai-setup-recover.service could not be started (…); it starts at the next boot` | that start failed: said only, the round stays switched |
| `started <unit>, added by build N` | the watch passed and the build is kept; a long-running part of `pai.target` the switch added, enabled and inactive, was started with `--no-block` ("A part added over the air") |
| `started <unit>, ended before build N, which changed it` | the watch passed and the build is kept; a long-running part of `pai.target` the lamp had, that the switch changed and that had ended cleanly (inactive, last run a success), was started with `--no-block` (#6699, "A part added over the air") |
| `started pai-control.service, ended cleanly, and pai-control is always kept up` | a kept switch or an up-to-date round: pai-control was enabled and had ended cleanly; started with `--no-block`, changed by the build or not (#6699) |
| `<unit> could not be started (…); it starts at the next boot` | that start failed: said only, the round stays switched |
| `the parts build N added or changed start with pai.target, which is not running` | the lamp is not set up (or stopped): the added parts, and the changed ones that had ended, are left for the target |
| `the parts build N added or changed are not started: systemd cannot say how they are (…); they start at the next boot` | their states could not be read: none is started |
| `build N kept; held: <unit> held, nothing moves: …` | the watch passed with a unit held as before the switch (#6113, step 9): the round ends `held` |
| **Putting a build back** | |
| `putting build N back: …` | before a `put back` end, with why |
| `the settings need no putting back: lamp-update-apply.service wrote nothing for build N` | the build's settings were never written, so none are put back |
| `setup is complete; restoring its files needs no restart` | the same for a completed setup, putting back |
| `the voice is put back all the same: …` | no quiet moment came before the old voice's restart |
| **lamp-update's own build** (`climb`, `own`, `own_switch`) | |
| `lamp-update's own build is not switched: …` | a self-switch or climb couldn't be set up: the parts' outcome stands |
| `lamp-update's own switch waits: the settings writer was refreshed and has not proved itself yet` | a writer not yet proved is a switch's only way back, so the switch waits for it |
| `lamp-update's build … was put back after a reboot came in its minutes: it is tried once more, and a second put-back is final` | #2810 |
| `lamp-update switches to its build …; it must confirm itself within 10 min` | before a self-switch's or a climb's end |
| **The folders kept** (`prune`, after the end) | |
| `build folders are kept because the installed units cannot be read: …` | nothing is removed |
| `removed …, which no unit names` | a build folder it made that no unit names now |
| `removed …, which no kept build names` | a model file no kept build names |
| `… cannot be removed: …` | either of those two, failing: it's tried again next round |
| `the state cannot be written: …` | the state after removing them |

### The second route's services in a round

A round places `/etc/pai/voice/second.json` when the build's voice unit
names it (`PAI_VOICE_SECOND_CONFIG`), before any unit is written
(`Round::place_second`; #1940, the reviewer's P1 and the first builder at
00:11, 20 Oct). It places it as install does, with install's own writer
and records: 0600, from the round's own `install::SECOND`. A missing file,
or one still install's and not the build's, is written; a lamp's own is
kept. A round that cannot place it writes no unit and keeps the old one
(`Outcome::Failed`), so the running voice goes on.

A round runs the updater a lamp already has (below), so a lamp whose
updater predates this step gets the voice's new unit without the file. The
voice covers that one transition itself: as it starts, with
`PAI_VOICE_ROUTE=second` at the product's path and no file there, it
places the same bytes (`second_config::place_product_if_missing`), and a
later install takes them as its own.

### The first update after setup (#6284, `PAI_FIRST_UPDATE`)

On by this build's default on a product lamp (`first_update::PRODUCT_DEFAULT`,
read as Hermes's switch is: lamp-update run from the product's unit, with
`--apply on`): lamp-update's own unit is never carried by a round
(`own_unit_line_tests`), so a switch in it would never reach a lamp in a
home. `PAI_FIRST_UPDATE=off` turns it off; another lamp needs `on`. The
product units of setup and the voice set `PAI_FIRST_UPDATE=on`, after runs
on lamp-e82d on 11 Nov.

1. With its done marker, setup writes `/var/lib/pai-setup/first-update`,
   `{"at_unix_ms": <ms>}` (`pai_msgs::FIRST_UPDATE_FILE`). It is owed for
   20 minutes from `at_unix_ms` (`pai_msgs::FirstUpdate::owed`), and the
   voice holds the walk's beginning while it is there.
2. A `serve` with `--apply on` looks for the file at each second of its
   wait between rounds (`first_update.rs`, the same looks as the app's
   Check for update), and once as each round begins. Owed, a round starts
   at once instead of after `--every-s` (900): `the first update after
   setup is owed: a round now, round N of 3`. One such round per file and
   process: a round never follows it back to back.
3. That round is a round like any other: the lock, the signature checks,
   the watch and the put-back all stay. Two things differ while the file is
   owed: the setup walk's hold (step 4) is skipped, and the update is
   forced: no quiet moment (step 7) is waited for, and someone heard as the
   switch begins does not stop it (`Run::forced`; the product's call on
   #6284, 12 Nov: the walk has not begun, and the lamp has said only its
   update line). On lamp-e82d, the 45 s rule held a first update 3 min
   while the owner talked to the lamp (11 Nov), and a 5 s wait ended
   `not-quiet` on office noise ("heard 0 words"), so the walk ran on the
   old build (12 Nov).
   Forced and not held only while the walk has not begun
   (`first_update::before_walk`: no step kept in its progress file). A
   first update still owed once the walk has begun, after a self-switch or
   a walk begun at the switch's wait, is held and waits for its quiet
   moment as any round, so the lamp is never switched mid-walk (V2's P2 on
   #6299).
   It runs inside setup's phone grace period, so setup is still active: a
   setup done whose new unit still skips once setup is done
   (`ConditionPathExists=!/var/lib/pai-setup/done`) is not restarted,
   forward or in a put-back, even when its unit differs between the lamp's
   build and the newest (`setup_lifecycle::first_update_leaves`; the
   ordinary exception needs this build's exact unit): `the first update
   after setup: setup is done; its phone grace period is not restarted`.
   On lamp-e82d on 12 Nov the restart stopped setup, its condition skipped
   the start, and 12226 was put back as `pai-setup.service stopped`.
4. Any end of that round is kept in the records first, as every round of the
   file spent (`first-update-rounds`, `<at_unix_ms> 3`), so the file is owed
   no more whether or not it can be removed; then the file is removed: up to date, switched, refused,
   failed, put back, not quiet, unreachable. The journal says `the first
   update after setup: its round ended <kind>, its file removed`, with the
   round's kind from "Reading a round from the journal". A failed or put
   back build is tried again by the 15-minute rounds, as before.
5. Not after `self-switched` or `climbs` (lamp-update switching itself):
   the new lamp-update starts with a round of its own, finds the file
   still owed and takes it then (`… kept for the new lamp-update's round`).
   At most 3 rounds per file, counted in `first-update-rounds` in the
   records (`<at_unix_ms> <rounds>`); the third removes the file whatever
   its end, and a file found with its 3 spent is removed
   (`… every round of it spent, its file removed`).
6. A file past its 20 minutes is removed at the next look (`… past its 20
   minutes, its file removed`). One that can't be read is left as it is;
   no reader counts it as owed. A file that can't be removed is said once.
7. A lamp in a home runs lamp-update in the 7071 image's sandbox
   (`ProtectSystem=strict`, no `/var/lib/pai-setup` among its
   `ReadWritePaths`, and no round widens it), where its own removal fails
   (`Read-only file system`, lamp-dbda and lamp-e82d, #8874; a permission
   refused is taken the same way). The file is
   then removed by one transient unit of its own, as sysstat's kept files are
   (`systemd-run --wait --collect --quiet --property=ProtectSystem=strict
   --property=ReadWritePaths=/var/lib/pai-setup
   --property=NoNewPrivileges=yes /bin/rm -f -- /var/lib/pai-setup/first-update`),
   and the journal says `… its file removed` as above. A unit that fails is
   run once per file in each lamp-update run and said once (`… but its file
   cannot be removed: Read-only file system (os error 30); nor by a unit of
   its own: <why>`). Nothing waits on it: lamp-update owes the file no more
   by its records (step 4), and the voice begins the walk on the round's end
   as `update/status` says it ([onboarding.md](onboarding.md), "Held for the
   first update").
8. Before setup is done (no `/var/lib/pai-setup/done`, with the switch
   on), a round that couldn't reach the channel is not kept as the last
   round's end: `update/status` stays as it was, so the app never shows
   "Couldn't check" for the round a new lamp runs at boot on its setup
   hotspot, with no internet (seen on #6284). It is a plain line in the
   records' log, not a round's end read back at a restart, and the next
   round is asked in 30 s (`BEFORE_SETUP_AGAIN`), not after `--every-s`:
   `setup is not done: the channel is out of reach, not told, asked again
   in 30 s`. Rounds are never stopped before setup: a lamp online without
   the marker updates as before, and every other end is kept as before.
   Such a round can switch while setup still runs (`first_update::before_setup`),
   restarting setup's unit, and setup can then finish inside the watch: its
   marker written and its unit ended with exit 0 is setup done and keeps
   the build ("One round", step 9, #6820); a setup that fails there still puts it
   back.

### Update now (#7517, `LAMP_UPDATE_NOW`)

With `LAMP_UPDATE_NOW=on` for `lamp-update` (on in the product: its
environment, else the carried `/etc/lampOS/update.env`, as its own switches
are read, "The update switch file"; off unless set either way),
`serve` takes the owner's Update now: an `update/check` with `now`,
vouched for by `pai-cloud`'s mark (`/var/lib/pai-cloud/update-now`, at
most 5 s old, each once; `crate::update_now`). Between rounds it starts
one, not held to the check's minute. During a round it is heard at each
look of the quiet wait (step 7), where a plain check is dropped as before.

A round Update now asked for, or took over, keeps every rule but the quiet
moment: once, before its switch, it gives the voice
`update_now::GIVE_WAY_QUIET` (3 s) of quiet, at most `GIVE_WAY_MOST` (10 s),
watched afresh, so a voice talking with someone can say it is updating and
end its turn; then it switches, quiet or not, and is not asked quiet again
at the voice's own boundary. A lamp asleep or muted is quiet at once. The
setup walk still holds it (pai-cloud refuses Update now during the walk),
and so do the reset journal and the first 180 s after a boot.
`update/status`'s `round` says `waiting` (`quiet`, `give_way`) and `asked`
(`now`). Journal lines: `the owner asked to update now: the switch waits
for no quiet moment`, `Update now: the voice gave way; switching` or
`Update now: no quiet in 10 s (…); switching anyway`, and `an Update now is
taken as a plain check: …`. The app's side is [cloud.md](cloud.md), "Update
now".

### Auto update (#8769, `LAMP_UPDATE_AUTO`)

The product owner's rule through the lead (26 Nov): the owner's **Auto
update** switch, on by default. With `LAMP_UPDATE_AUTO` on (unset: on on a
product lamp, `auto::PRODUCT_DEFAULT`, as `PAI_FIRST_UPDATE` is, since
lamp-update's own unit is never carried by a round; `off` turns it off),
each round reads the owner's mark, `/etc/lampOS/setup/auto-update-off`
(`pai_msgs::AUTO_UPDATE_OFF`), before its switch:

- **No mark (on, the default, and after a reset):** the round waits for no
  quiet moment and for no one to stop speaking. It gives the voice its
  moment as Update now does (`update_now::GIVE_WAY_QUIET` 3 s, at most
  `GIVE_WAY_MOST` 10 s), then switches, quiet or not, and is not asked
  quiet again at the voice's own boundary. `update/status`'s `round` says
  `asked` `auto`. With pai-voice's `PAI_UPDATE_AUTO_SAY=on` (off by
  default, the product owner, 27 Nov: the team ships builds often, and a lamp
  telling each one bothers its owner; off, nothing is said, day or night,
  not even to someone who speaks during the round, and the first update after
  setup still says its line as before), by day the
  voice says "I'm updating now. I'll be back in a minute." once even with
  nobody near, and the ring breathes while the
  build comes and swells once it is kept (`PAI_RING_UPDATE`, on with this).
  Once the round has brought its build in (`last.outcome` `switched`, or
  `self-switched` with `running` at that build; a climb, which took only the
  updater, is not), by day the new build's voice says "I'm back. The update
  is done." once, in the owner's language, and the ring is back to normal.
  A done line not said within 5 minutes, or by the quiet hours, is dropped.
  In the lamp's quiet hours (the owner's setting from the app, off by
  default, `pai_local_time::quiet_hours`) nothing is said before or after and the
  ring shows nothing; only someone who speaks during the round (a turn
  under way, or speech since the voice saw the round) is told it is
  updating, and a line heard during the give-way is answered with the same
  words, day or night.
- **The mark there (off):** the round fetches and checks as before but does
  not switch: it ends `not-quiet` with "Auto update is off: the new build
  waits for the owner's Update now", and its end's `sequence` is the build
  that waits, which pai-cloud gives as `update.status`'s `available`. The
  owner's Update now (above) switches as before. The first switch to the
  new names waits the same way, and the owner's Update now starts it
  ([renamed-build.md](renamed-build.md), "First switch on an installed lamp").

The first update after setup, the setup walk's hold, a reset's hold and
the first 180 s after a boot, and the watch with its put-back are as
before, on or off. The mark is written and removed by setup's change helper
for the app's `update.auto` (cloud.md), and pai-cloud says it as
`update.status`'s `auto`. Journal lines: `Auto update is on: the switch
waits for no quiet moment`, `Auto update: the voice gave way; switching`,
`Auto update: no quiet in 10 s (…); switching anyway`. Tests:
`crates/update/tests/round/auto_update.rs`.

### lamp-update's own build on a product lamp

With `LAMP_UPDATE_SELF` off, a round never switches lamp-update itself
(`lamp-update.service` is never a part), on either kind of lamp. On a
product lamp its unit also runs through `/opt/lampOS/update/current/`. It
moves to its own newer build only when `lamp-update install` is run again,
which installs every product
part's newest build beside the old and moves each link, its own among them,
without restarting anything; the new updater runs from its next start.
Replacing the link under a running updater is safe on Linux: the program
already running stays mapped.

### lamp-update switching itself (`LAMP_UPDATE_SELF`, on for the product)

With `LAMP_UPDATE_SELF=on` in `lamp-update.service`'s environment, a round
also moves lamp-update to its build's own binary (`own.rs`, #1680). Off, or
absent, a round is exactly as above: no `self.json` is ever written, so the
confirmation and lamp-update-back find nothing to do. The product unit sets
it since 25 Oct, before the first customer lamps: without it a customer's
updater could change only by running install again on the lamp, so no later
build could carry it units or settings.

1. **Phase 1.** Once a round's parts run build N (the round switched to it,
   or found it up to date), and N's `lamp-update` is not the one
   `update/current` names, nor one refused before, the round installs it
   beside in `update/<sha256>/` (checked like any part's, with room for it
   and `--keep-free-mb` to spare), writes `self.json`, then moves
   `update/current`. The outcome is `SelfSwitched`, and `serve` (or `once`)
   `exec`s the new binary in its own place, with the same options: the same
   process, so systemd restarts nothing and the records' lock, opened
   close-on-exec, is let go. An `exec` that fails puts the link back at once.
2. **Phase 2.** The new binary, before its first round, confirms itself only
   once a dry round (nothing applied) has fetched the channel's manifest and
   checked its signature, and it has read `state.json` under the lock; then
   `self.json` goes. A binary that cannot reach the channel or refuses the
   manifest waits and tries again every 30 s, and doesn't confirm.
   Phase 1's `exec` replaces only the process whose round moved the link: a
   `lamp-update once` run by hand beside `serve` (lamp-52e6, 13 Nov, #6898)
   switched and confirmed while `serve` went on in the old build, whose
   rounds then saw `update/current` already on the new binary and never
   switched again, until a restart. So `serve` itself checks, at its start
   (after the confirmation above) and after each round, that
   `/proc/self/exe` is `update/current`'s binary (`own::reexec`, both
   resolved; a binary whose build folder was cleaned away since it started
   is read as the link's own text, `… (deleted)`, so it is another build's
   too). Only a build's own binary goes: one run from anywhere but
   `/opt/lampOS/update/<sha256>/lamp-update`, such as a test binary a
   drop-in's `ExecStart` names, serves on as it is, saying once `this
   program (<path>) is no build's under /opt/lampOS/update/: it serves on,
   not /opt/lampOS/update/current's`. The product unit runs
   `/opt/lampOS/update/current/lamp-update`, so a lamp always runs a
   build's. When it is another build's and no `self.json` waits, it
   `exec`s that binary in its own place, with the same options and
   `LAMP_UPDATE_REEXECED=<sha256>`, saying `this program is not
   /opt/lampOS/update/current's build B: it starts that one in its place`.
   The records' lock is not held there and is close-on-exec, as in phase 1.
   A binary started so that still is not `update/current`'s never goes
   again for that build (`… still runs another build than … after starting
   it in its place: it serves on`). An `exec` that fails is said, and this
   build serves on. It goes with `--apply off` too: it only follows a link
   another lamp-update already switched and confirmed, and applies nothing
   itself.
3. **Back.** `lamp-update-back` is a copy of the installed build's
   `lamp-update` at `/usr/local/lib/lampos/lamp-update-back`. It is outside
   `lamp-update.service`'s `ReadWritePaths`, so no round writes it itself.
   `install` writes it, and so does the writer's one-shot unit, which a round
   starts to refresh it from a confirmed lamp-update ("The settings writer
   refreshed", #4178). An `install` that changes its bytes clears the
   refresh's `.prev`, request and record (#5539, same section).
   `lamp-update-back.service` runs it as
   `lamp-update-back back`. It is started by `lamp-update.service`'s
   `OnFailure=` and every 2 min by `lamp-update-back.timer`. When
   `self.json` is there and lamp-update is not `active`/`running`, or 10 min
   (`own::DEADLINE`) have passed since the link moved, it points
   `update/current` at the old build again, adds the new binary's SHA-256 to
   `self-refused` (never switched to again), removes `self.json`, logs a
   round's end, `self-put-back`, and runs `systemctl reset-failed` and
   `restart --no-block lamp-update`. Otherwise it ends, having changed
   nothing. So the old updater's `update/status` says `self-put-back` as the
   last result when it starts again (#1683's update alerts). The line comes
   after `self.json` is removed, so a cut between the two leaves the
   put-back done with no line, and `update/status` says the end before it.
   Logging first would log it twice when `back` runs again. The window is a
   few calls either way. An unreadable `self.json` it puts back logs the
   same. A helper copied from a build
   before this says it only in its journal, until a confirmed lamp-update
   refreshes it. The unit has
   `ConditionPathExists=/usr/local/lib/lampos/lamp-update-back`: on a lamp
   not installed since #1680 (a round adds only the product units of
   `install`'s list, never this helper, and never changes
   `lamp-update.service`), the timer
   and `OnFailure=` find the condition unmet and systemd skips the start,
   which is not a failure. pai-health reads parts' reports on the bus, not
   systemd's unit states, so a skipped or failed lamp-update-back is no part
   in error either way.

**Recovery must be ready before handover** (#2700). With the self-update
switch on, an actual candidate is taken only when the fixed fallback is a
regular executable file, its service is loaded and unmasked, and its timer
is loaded, persistently enabled, active and waiting or running, with
`lamp-update-back.service` as its target. A timer enabled only at runtime
does not qualify: it would lose its enablement on reboot. A service reported
as `transient`, `linked-runtime`, `enabled-runtime` or `generated` is also
refused; these states do not establish a recovery service for the next boot.
The usual timer-started service is `static` and may be inactive. `install` enables
the timer but does not start it; before a self-update it must also have
started, normally during boot.

The check runs after unchanged or previously refused candidates are skipped
and before the updater is downloaded, `self.json` is written or its link
moves. It never installs recovery or starts/enables a unit. If recovery
cannot be established, a journal line says why and only self-update waits:
the parts' completed result is kept. A later round can retry the same
candidate when recovery is ready. The updater-first `min_updater` path uses
the same check and keeps its existing refusal until it can climb. With the
switch off there is no recovery query. The check observes the selected
systemd properties at handover; it does not verify the service fragment's
storage location, certify arbitrary unit overrides or protect against an
administrator changing recovery afterward. The `systemctl show` query uses
`output_within` with the existing 5 s `JOURNAL_WITHIN` query budget and a
1 MiB stdout limit. A failed, timed-out, invalid UTF-8 or oversized query
defers self-update just as unavailable recovery
does. It does not enable or start the recovery timer. With the switch on in
`pai-cloud`'s environment as well, a health report says lamp-update waits
while the timer is not armed (`waits`, `cloud.md`, "Health and crash
reports").

The same output reader serves effective Setup identity, pre-restart MainPID
and last-journal-line queries. It returns the complete UTF-8 response or none,
never a truncated response read as successful state. Output is read
nonblocking; the leader remains unreaped while a descendant holds stdout or
a failed exit needs group cleanup. An unsuccessful group is stopped before
the leader is reaped, including descendants that closed their output. If
ownership can no longer be proved because another reaper consumed the child,
the query fails without signalling that identity. Successful completion does
not claim cleanup of detached descendants or descendants closing output.
The budget does not establish a hard bound on kernel spawn/reap or filesystem
I/O, cancel systemd jobs, or change stop/restart allowances. The separate
`Systemctl::states` read keeps its existing behavior in this change.

**Restarting after a partial self-switch** (#2810). The host fixtures in
`tests/round/self_cuts.rs` stop at five logical persisted prefixes: the
candidate is synced and recorded, `self.json` is saved before the link
moves, `current` names the new updater, confirmation has removed
`self.json`, and put-back is interrupted before or after restoring the old
link. Round and confirmation calls construct a fresh `World`; recovery
reads the files left by the prior operation. Distinct old and new shell
fixtures arrive through the signed install/build path; the tests execute
the selected updater and the unchanged fixed fallback, check the
pending/refused records, and finish the next round. They also keep parts
updates working with self-update off.
The cuts use existing journal callbacks and occupied atomic-file names;
they do not add a production hook or wait for a real timer. A separate
put-back subcase reconstructs the prefix after the new build's refusal is
persisted but before `self.json` is removed: it lets the real put-back
finish, then restores only the exact pending bytes captured beforehand.
Retry must clear that record without duplicating the refusal or changing
the selected old updater. This subcase does not interrupt execution at that
prefix. These are logical filesystem-prefix checks, not physical power-loss
or fsync durability proof, and the stubs do not exercise the daemon's `exec`
handover.

The builtin-only stubs have a test-harness startup watchdog of five seconds
from spawn's return to the first observed stdout byte. That byte starts one
absolute two-second deadline for both successful exit and stdout EOF; later
bytes do not renew it. This changes the fixture's old two-second-after-spawn
boundary, not a product startup or recovery deadline. A single owner polls
nonblocking stdout and child status at up to five-millisecond intervals; it
does not wait for a complete line or block reading after the leader exits.
The exact old/new payload (including its final newline), successful status,
file bytes/mode, links and recovery records are still checked. Output beyond
the former 128-byte capture bound fails explicitly; observed bytes, including
invalid UTF-8, remain in failure diagnostics.

Timeouts report the check number, caller, selected path, expected script hash,
PID, startup/finish phase, captured bytes, EOF/status and poll timing. A final
status read is diagnostic only and cannot clear a timeout. The caller retains
the direct child and its original kill/reap cleanup, whose results are logged
on failure. These byte-checked scripts create no descendants; they retain the
outer runner's inherited process group. The collector starts no thread and
cannot leave a reader join waiting on an open pipe. Separate controls own
held descriptors explicitly and exercise delayed first output, partial/full
output followed by a hang, held EOF, wrong or missing output, nonzero status
and read errors. This harness change does not establish the cause of, or
qualify, either historical failed Mac run (#1569/#3012). Runtime updater code
and recovery assertions are unchanged.

**Unclean process death at the write boundaries** (#2810). The separate
Linux `self-process-cuts` test uses the same signed install/round fixture in
a single-threaded driver. Its parent traces an owned child, stops immediately
after a successful directory `fsync`, checks the exact pending/link/refusal
prefix while the child is stopped, sends SIGKILL and requires signal 9 when
reaping it. There is no Rust unwinding or reconstructed pending file at a
cut. Seven stops cover the synced candidate (before its `made` record),
pending before link replacement, the new link, confirmation cleanup, the
restored old link, the refusal before pending cleanup, and put-back cleanup.
Another process then recovers from the same files and completes the next
round. The selected, retained old/new and fixed fallback executables are
checked separately. No runtime hook, quiet-window change or retry shortcut is
added. The record lock must be released by process death itself.

Run `cargo test -p pai-update --test self-process-cuts -- --nocapture` on
Linux 5.3 or newer, little-endian ARM64 or x86-64, with ptrace permitted for
owned children (Podman needs its tracing capability/seccomp allowance).
The custom driver exposes one libtest-compatible named case to nextest and
runs before creating any threads; the Mac reports it ignored. Each traced
operation/recovery is bounded by 120 seconds, cleanup by five seconds. A
missing cut, unexpected signal, timeout or failed executable is a failure.
This checks the real library in killed processes with executable fixtures,
not installed-daemon exec, real systemd recovery, lost kernel caches or
physical flash durability. The attended unplug remains separate evidence.

**The real CLI exec and confirmation** (#2810). The Linux `self-cli-exec`
checker runs the built updater executable against a private signed local
channel. Distinct trailers outside its ELF segments give old/new identities
of the same implementation. The parent observes the old exec and then its
same-PID candidate exec, verifies executable hashes, start identity, argv,
environment and the real persisted pending/current/state prefix, then detaches.
The candidate's actual main must confirm exactly once; its next ordinary
round must remain at the installed sequence. A self-switch-off control exits
successfully at that same sequence but must be rejected for missing candidate
exec. One named nextest case contains both paths; Mac reports it ignored.
Run `cargo test -p pai-update --test self-cli-exec -- --nocapture` on Linux
ARM64 or x86-64 with owned-child ptrace permitted. Child waits are bounded
by 30 seconds within a 120-second case budget, and failure cleanup by five
seconds. Systemctl is an exact fixture, not a real service. This does not
test distinct release versions, fixed-path fallback, timer expiry, production
quiet/health timing, cold boot or physical power loss.

**Two published updater versions recovering each other's work** (#2809).
The manual `release_pair` integration target uses the actual ARM64
`lamp-update` executables from releases 6408 and 6449, with pinned SHA-256
digests. It runs both directions: `release_6408_recovers_a_cut_written_by_release_6449`
and `release_6449_recovers_a_cut_written_by_release_6408`. The writing CLI
creates the journal and helper request itself. A controlled command boundary
stops it after settings and candidate units have changed; the fixture kills
that writer, then asks the opposite-version CLI to recover. Apply and Back
also cross the helper-version boundary. The fixture checks exact restored
files, modes, links and recorded hashes; it does not author the recovery
journal or call the current recovery library in place of the old executable.

These two cases are explicitly manual/ignored in an ordinary crate run:
their immutable external release artifacts and cached ARM64 container image
must already be present. They do not download a binary or pull an image.
Run them explicitly with the release files:

```sh
PAI_COMPAT_6408=/path/to/release-6408/lamp-update \
PAI_COMPAT_6449=/path/to/release-6449/lamp-update \
cargo +1.96.0 test -p pai-update --test release_pair -- --ignored --nocapture --test-threads=1
```

Execution uses a disposable network-disabled container, without host mounts,
and a strict fake systemctl boundary. Fixture/result directories are retained
for inspection. This is distinct-version executable/process recovery evidence,
not a production systemd sandbox, release-signature acceptance, attended motion,
cold boot, lost kernel caches or flash durability. A named case only counts
as passed when its explicit run and cleanup succeed; the ordinary CI skip is
not release-pair qualification.

**Published reminder and task readers** (#2809). Schedule, Tasks and Voice
have separate ignored `release_pair` targets using the published 6408 and
6498 executables. A dedicated ARM64 PR job runs those explicit cases and
retains their exits, protocol exchanges and stopped-state snapshots. Schedule's
payload is byte-identical in the pair; Tasks and Voice have distinct hashes.
The fixtures distinguish reminder continuity, task restart fencing and delivery
ledger recovery from real speech, external task completion and physical reboot
acceptance. See the [pair's artifacts, scope and commands](verification/reminder-task-release-pair-20261024/README.md).

**Published Actions output-cap state** (#2809). The separate Actions
`release_pair` target runs 6408 → 6498 → 6408 and the reverse using the
actual pinned executables. It checks active restrictions, cancellation
tombstones, exact no-op/refusal persistence and a fresh replacement after
cancellation over private sockets and bus paths. Both published Actions
binaries are byte-identical. No mixer or output owner participates, so
durable acceptance and bus publication remain explicitly unconfirmed output.
The two cases are ignored in ordinary tests and require explicit native
execution; see the [cap-state verification record](verification/caps-state-release-pair-20261024/README.md)
for qualification status, retained evidence and limits.

**Published Settings store readers** (#2809). The explicit Settings
`release_pair` target uses actual pinned 6408/6498 servers for private desired
values, guarded mutations and retry receipts in both directions and back.
The ordinary current-CLI driver is separate from the released-artifact cases.
Unknown stored fields and unknown tagged values remain refused; this test-only
slice adds no forward-field policy or setting consumer. The
[scope and artifact contract](verification/settings-release-pair-20261024/README.md)
separates software store qualification from hardware, updater and power-loss
acceptance; a pass requires the dedicated official native run.

**Published Surround candidate readers** (#2809). The separate Surround
`release_pair` target stages three synthetic provider candidates through actual
Unix HTTP endpoints across 6408 → 6498 → 6408 and the reverse. The selected
published payloads are byte-identical. It checks manifest/payload hashes,
generated operation IDs and journal admission history, no automatic replay on
reopen, and the existing collection of an unselected superseded generation.
Unknown operations, authentication enum values and provider fields remain refused;
synthetic unknown candidate fields and manifest schema 2 refuse startup without
changing those bytes. This adds no runtime compatibility policy. The dedicated
ARM64 workflow uses a fresh network-none container with private tmpfs state;
ordinary tests use the current CLI. See the
[fixture scope and retained-evidence contract](../crates/surround/tests/release_pair/README.md).
No configuration is selected or applied, and no provider, device, updater or
physical power-loss acceptance is claimed.

**A good build cut off from the channel is put back.** The confirmation
needs the channel: a new lamp-update that cannot reach it for the 10 min of
the deadline, a network down or a router restarting, is put back and its
binary added to `self-refused`, though nothing was wrong with it. This is
on purpose (the first builder's rule on #1680: if the channel can't be
reached, wait for it and don't confirm; the deadline then puts the old one
back): an updater that has not shown it can fetch and check a signed
manifest is not trusted to be the one that updates the lamp. The parts'
own rounds go on with the old lamp-update. What recovers it is the next
release whose `lamp-update` binary differs (a new SHA-256 is not refused):
the lamp switches to that one as to any other. A later build with a
byte-for-byte identical `lamp-update` stays refused, so a lamp seen with
`self-refused` after an outage is waiting for a release that changes
lamp-update, not broken.

**A build put back across a reboot is tried once more** (#2810). When a
switch begins, the round notes the build and this boot's kernel id
(`/proc/sys/kernel/random/boot_id`) in `self-began`. When `lamp-update-back`
puts a build back, it notes the build and the boot it does so on in
`self-put-back`. A power cut or a reboot
in the switch's 10 minutes reads to `lamp-update-back` the same as a build
that can't run. On a lamp with no clock of its own, the clock's jump at the
next boot can also pass the deadline before the confirming round runs.
- **Tried once more:** a refused build whose switch began on one boot and
  was put back on another. An ordinary reboot later doesn't count: only the
  boot of the put-back does. The round moves it from `self-refused` to `self-retried`
  (retried first, so a cut between the two leaves it refused for good), and
  says so.
- **Final:** a build put back on the boot it began on (it failed, or hung
  past the deadline) stays refused, as before. So does one put back a second
  time, one whose boot is not known, or one put back by a
  `lamp-update-back` that notes no boot (7071's, until the settings writer
  is refreshed).
- **Not covered:** a stop by hand without a reboot.
- **Old updaters:** the rule is read by the lamp-update that runs. A lamp
  whose own updater is older (7071's) never retries, and still waits for a
  release that changes lamp-update.

**An updater too old for a build** (#1680). When a signed build's
`min_updater` is above this updater's `UPDATER`, the build names a
`lamp-update` (read leniently, before the schema check), and the build is
of the channel followed, newer than the one the lamp runs, and its updater
hasn't been refused before, phase 1 runs for that binary alone. No part's
file, unit or link is fetched or changed. The outcome is `Climbs` ("build N
needs updater M; lamp-update switches from its build ... to ..., which the
build carries, and takes nothing else of it until that one has confirmed
itself", `self-switched` in `log.jsonl`). `check` says `lamp-update first`.
The new binary confirms itself as in phase 2, and a dry round that finds
an updater it would take this way counts as proof that it can still
update. Then it reads the same build again and takes the rest. So a lamp
climbs one updater a round, however old it is. Without a carried
`lamp-update`, or with the switch off, the build is refused whole and
nothing is written.

**One lock.** There is no lamp-update timer: `serve` runs its rounds in one
process. Every round, `install`, the confirmation and lamp-update-back take
the same lock (`flock` on `/var/lib/lampos-update/lock`, not waiting). While
`self.json` waits, every round is refused before it reads the channel, so an
updater restarted in phase 2, or the old binary run by hand, never starts a
second round.

**`self.json` is a contract for good.** The lamp-update-back on a lamp is as
old as its install, and it must read what any later lamp-update writes. The
file is `{"version": 1, "old": "<64 hex>", "new": "<64 hex>", "at_unix_ms": N}`.
These four keep their meaning in every version. A later version may add
fields, and back reads any version and ignores fields it does not know. Back
does three things only: the link, the refusal and the restart. The deadline
is on the wall clock: on a lamp without a battery clock, a switch made
before NTP set the time may be put back early, or late, once it is set.

**A `self.json` that can't be read** (#1505) is a switch that failed, never
one confirmed. The builds are taken as known only when `update/current`
moved after the file was written (so it names the new build) and
`/opt/lampOS/update/` holds exactly one other build with a `lamp-update` in
it (the old one). Then the link goes back, the new build goes into
`self-refused`, and the file is renamed `self.json.corrupt-<ms>`: by the new
updater in its confirm step, which then execs the old one, or by
lamp-update-back on its usual gate, the deadline counted from the file's
mtime. Otherwise nothing is guessed: the file is renamed the same way with a
`self-set-aside` line in `log.jsonl`, the link is left, and rounds go on;
`serve` does so only after the dry round a confirmation needs. A round by
hand is refused while the file waits. Only a lamp-update-back installed from
this build on does its part.

### Models in the manifest (`LAMP_UPDATE_MODELS`, on in the product)

Since 4 November the product's `deploy/product/lamp-update.service` sets
`LAMP_UPDATE_MODELS=on` (same-voice step 2, [same-voice.md](same-voice.md)),
so a round fetches the models `deploy/product/models.json` pins that the lamp
lacks: the same-voice check's CAM++ beside the voice. No round switches the
updater's own unit (`round::OWN_UNIT`, above), so that line reaches a lamp
only from an image or a `lamp-update install` made from then on. A lamp
already in a home gets the switch from a file a round carries instead, the
models switch file `/etc/lampOS/models.env` (`manifest::MODELS_ENV`, "The
models switch file", below), one of the build's signed, hash-pinned
settings, `LAMP_UPDATE_MODELS=on` (the first builder on #4710, option (b):
never a drop-in a round writes for the updater). The development unit
(`deploy/units/lamp-update.service`) doesn't set it.

Which one decides (`round::Round::models_on`, `Config::models_file`):

1. `LAMP_UPDATE_MODELS` set in lamp-update's environment, to anything,
   wins: `on` is on, and `off` or any other value is off, whatever the file
   says. So `Environment=LAMP_UPDATE_MODELS=off` in a drop-in holds a
   development or test lamp's models off.
2. Not set there at all: the file, as this round leaves it. When the build
   carries it and the round writes it (the lamp writes the build's settings,
   and its copy is still the build's before, or there is none), the
   build's text decides, so the build that first carries it takes its
   models in the same round. Otherwise the lamp's file decides: a copy
   changed on the lamp is kept, as every setting is, and read.
3. A missing file, a link, one over 4 KiB, not UTF-8, with a line that is
   neither blank, a `#` comment nor `NAME=value`, a quoted value, or whose
   last `LAMP_UPDATE_MODELS=` isn't exactly `on`, is off
   (`models::file_on`).

A lamp put back to a lamp-update older than updater 11 doesn't know the
file: it reads only its environment, as before, and leaves the file where
it is, which it never reads (#1680's rule: what an older program doesn't
know, it passes over). With the product unit of an image before 4
November that is off, so a build with another model waits for the switch,
as below, until the newer updater is climbed to again. The settings writer
is not the one to judge it: an older `lamp-update-back` refuses the path,
so a build carrying it waits for the writer's refresh first (above).

A build can carry the models its parts read (`models.rs`, #1680): a
`models` list in the signed manifest, each entry in
`deploy/product/models.json`'s form (`path`, `url`, `bytes`, `sha256`, and
an optional `archive` for a file inside a pinned `.tgz`).
`lamp-update manifest --models deploy/product/models.json` writes it and
raises `min_updater` to 2 (`manifest::MODELS_UPDATER`), so an updater from
before the field climbs first. The current `UPDATER` is 17; a build with the product's units raises the floor to 16 (`manifest::SKILL_PARTS_UPDATER`, so older updaters take the new skill check first), past the HAT v2 privacy drop-in (15, `manifest::HATV2_DEV_PRIVACY_UPDATER`, #9865), the factory's acceleration drop-in (13, `manifest::ACCELERATION_UPDATER`, #7946), the switch in the build's own order (9), their service units (6), a part's templates, sockets and timers (7) and the units it adds (8): see "Every lamp switches in its build's order". A manifest
without models doesn't write the field and is byte for byte what it was.
Product model and voice notice destinations in `deploy/product/models.json`
are under `/opt/pai/`. Their download URLs, sizes, archive members and digests
are unchanged.

The publish (`.github/scripts/lampos-publish.py`) passes `--models` with
the product's `deploy/product/models.json`, so every published build
carries its pinned models; a lamp fetches them only where
`LAMP_UPDATE_MODELS=on`. With the switch off, a lamp refuses a build
whose pinned file it has, as install placed it, with another SHA-256
(`WaitsForModels`, "Off, or absent" below), so the switch must be on in
the product's updater, and on the lamps, before the publish carries
models (#5193 and #5203 first, then #5221).
A model's path must be under `/opt/pai/`, neither the store nor in it, nor in a
build's folder (a part with a 64-hex name) nor a `current` link itself, in
plain parts.

With the switch on (`LAMP_UPDATE_MODELS=on` in `lamp-update.service`'s environment, or the models switch file's, above):

- **Two kinds of path.** A path with a `current` part
  (`/opt/pai/voice/current/smart-turn-v3.2-gpu.onnx`) belongs in that
  part's folder beside its binary. It is one of the new folder's files, so
  the part's link (or its unit) switches it. A folder whose binary is the
  same but whose model changed gets a new folder, named by its list, model
  lines included. Any other path (`/opt/pai/eyes/models/...`, the name's
  `/opt/pai/name/models/`) becomes a relative link into the store,
  `/opt/pai/models/<sha256>`. No part or unit changes for that: the eyes
  and the name open the same paths as before.
- **Only what changed is fetched.** A model whose file is already there
  with its SHA-256 (in the old folder, or at its path) isn't fetched, and a
  file install placed stays a file. A store entry already there and whole
  isn't fetched again. A file at the path that isn't install's pin (no
  record of it in `state.json`) is the lamp's own: it is kept, and said.
- **Room first.** Step 5 counts each new store entry (with its archive) on
  top of the new folders, before anything is fetched: `... needs M MB beside
  the old one (K MB of it models) ...`, refused and kept in `log.jsonl`.
- **Checked, all or none.** At step 6 each store entry is fetched under a
  temporary name and checked by size and SHA-256 before it gets its name. A
  mismatch removes what this round fetched and refuses the build, with
  nothing switched. A channel out of reach mid-fetch is `unreachable`, as
  for a build's file, and tried again next round.
- **Switched with the parts.** At the quiet moment, after the units and
  links, each changed path is pointed at its store entry, replaced whole. A
  file install placed is first kept in the store by its bytes. The journal
  holds each path as it was: put back in reverse after the parts' links on
  a failed switch, and at the next start after a cut. A file comes back as
  a file. Every path is tried even when one fails; then the parts are still
  restarted on the old build, but the journal is kept, nothing is pruned,
  and the next start tries again. A part whose unit names the path, or its
  folder as a folder, is restarted and watched with it, even when its own
  binary didn't change, and after a cut too when a path it reads isn't as
  it was.
- **Links follow the build the lamp runs** (#9317). An up-to-date round
  and every put-back install nothing, so a link moved since the last switch
  (a model tried by hand) would stay. An up-to-date round points each model
  path linked into the store at the pin of the build's `models`; a put-back,
  once the journal's paths are back, at the pin `state.json`'s `models`
  records for the build the lamp runs again. Only from the store, its entry
  checked by SHA-256 first, never fetched: a pin not whole there leaves the
  link, said, and nothing fails. A file, a missing path and a part's own
  model are not looked at. A part restarted by the put-back reads the pin;
  any other part reads it at its next start.
- **Prune.** A store entry stays while the build the lamp runs or the one
  before it names it (`state.json`'s `models` and `models_before`), or a
  model path under `/opt/pai/` links to it now, so a `state.json` set
  aside as unreadable leaves no link pointing at nothing. The others go,
  and an empty store goes too.

Off, or absent: a build whose models are the lamp's is taken as today, its
models ignored. A file at a model's path that install didn't place is the
lamp's own, kept and said, as with the switch on. A build with any other
model whose file on the lamp has another SHA-256 is refused
(`... and LAMP_UPDATE_MODELS=on is not set (in lamp-update's environment,
or in /etc/lampOS/models.env)`, `refused` in `log.jsonl`),
with nothing fetched or written, since its parts may need that model: the
rest isn't taken without it, which is what `min_updater` 2 is for. The
build waits for the switch. A new lamp-update's dry round counts only what
it is switched to apply, so on a lamp that switches itself it confirms on
such a build (`Outcome::WaitsForModels`), stays, and no later round climbs
again.

What the release lists today (`models-2026-10-16`, unpacked): the voice's
57.5 MB (turn-end model 32.4, ONNX Runtime 25.1, from a 10.3 MB `.tgz`),
the eyes' 38.9 MB (0.2 and 38.7) and the name's 3.0 MB (1.1, 1.3 and 0.6):
99.5 MB in all. `models-2026-11-04` adds the same-voice check's CAM++
beside the voice, 29.6 MB, for 129.1 MB. With two builds kept, only a model that changed costs a
second copy. If every model changed at once, that would be 129.1 MB beside
the old ones, plus the archive while it is unpacked, plus
`--keep-free-mb`.

### Product service units and settings over the air

The publisher also carries the ordinary binary-backed services in
`deploy/product/`, under the reserved manifest lamp name `product`.
Their assets are `product.<unit>`, with the same signed SHA-256 and size
checks as lamp-specific units. A product carrier needs updater level 6;
an older updater first takes the carried updater through the existing
self-update and confirmation path. Manifests without product entries keep
their previous representation and behavior.

A generic entry applies only to an already installed service started
through its `current` link, with the same part folder and binary. An exact
`deploy/<lamp>/` entry through `current` takes precedence regardless of manifest
order. On a linked installation, a valid legacy hash-pinned host entry is skipped
when a product candidate is carried, before that precedence is decided; the
product entry can then apply. Without a product candidate, the previous host
validation remains. The skip line contains the unit, host and installed link path, never unit text, arguments
or environment values. Malformed or mismatched linked entries still reach the
existing refusal checks. Pinned installations keep their lamp-specific unit
handling. Without an eligible carried entry, the installed unit remains. A product
entry of level 6 never adds or enables a missing part (level 8 does, below,
"A part added over the air") and never rewrites local drop-ins. Unit text, binary links and settings use the existing quiet
switch, journal, health check and fallback; a failure restores the exact
previous unit and link before restarting the old part.

The carrier covers ordinary part services, and from level 7 their
templates, sockets and timers (next). It does not replace the updater's own
service, the fixed fallback/helper units, targets or slices. In particular, the install-time fallback
understands the updater's old link contract, not a backup of its service
text; changing that contract requires a separately compatible fallback.
Those exclusions are not claims of a complete systemd effective graph.

`lamp-update manifest` now includes product settings and the reset plan
by default when its deploy tree contains `product/`, as the release
publisher's tree does. `--settings off` explicitly omits them; a deploy
tree without a product folder keeps the old default. No key, credential,
zone or lamp calibration is added to the settings allowlist (the Skills
Store's public key goes in the skills folder it already takes; below).

Fresh product installs explicitly set `LAMP_UPDATE_APPLY=on`. An existing
product updater without that variable may apply a signed level-6 product
carrier's settings only when self-update is enabled and its regular base
service starts `update/current/lamp-update`. Explicit `off`, an unknown
value, an unmanaged updater or an older non-product manifest keeps the
old off behavior. This lets the existing settings helper operate after an
updater climb without rewriting the updater's own service. Its signed
settings request and fallback records keep their existing format.

These changes add no work to Voice's input path. The existing quiet checks
still gate actuator restarts; local fixtures use their fake clock and do
not establish device timing, systemd sandbox behavior or power-cut safety
on a shipped lamp.

### A part's templates, sockets and timers (#3689)

At updater level 7 (`manifest::COMPANIONS_UPDATER`) the publisher also
carries, under `product`, each `pai-<x>@.service`, `pai-<x>.socket` and
`pai-<x>.timer` in `deploy/product/` that belongs to a part
(`crate::companion`). A template belongs to the part its `ExecStart=` starts
through that part's `current` link. A socket that accepts each connection
belongs to its template's part. A timer belongs to the part of the service
it starts. The keeper's template and socket start `/usr/local/bin/pai-keeper`,
and `lamp-update-back.timer` starts the fixed settings writer, so neither is
carried. A socket that hands one listener to a running service is not
carried either: systemd refuses to start such a socket again while its
service runs. A lamp's own folder carries services only. A unit's file in
the channel is a release asset named `<lamp>.<unit>`, and an asset's name
can't hold `@`. So a manifest names a template `pai-<x>.template.service`
(`manifest::manifest_name`), and a round gives it back its `@` on the lamp
(`Unit::on_lamp`). No part's service has a `.` in its name, so the two forms
never meet, and a manifest that names a unit with an `@` is refused. Such a
build has `min_updater` 7 at least (8 from "A part added over the air"), so
an updater of level 6 (7071's, after its climb) climbs again first, and the
manifest's other readers, `lamp-update-apply` among them, never read these
names.

A round takes one only where the lamp already has that file, a regular one,
belonging to a part installed here through its `current` link. The build's
must start the same unit, of the same part. One that would start another
part or another unit is refused before anything is written. One the lamp
lacks is not carried as a change: at level 8 it is added instead (next).
Each that changes is written with its part's switch, in the same journal and
under the same quiet checks. A template is reloaded and never restarted: an
instance a socket starts after the reload runs it, and one already running
finishes on the old text. A socket that was listening, or a timer that was
waiting, is restarted with the switch in startup order and watched as a
part is. A build put back, or a switch cut short and recovered at the next
start, writes each back as it was, with the rest.

Not shown: a real systemd restarting a socket while an instance of its
template runs, and a carried template on a 7071 lamp. The tests use the
round's fake systemd.

### Every lamp switches in its build's order (second-P1)

Every product build asks for updater level 9 (`manifest::ORDER_UPDATER`):
a round stops the voice first and starts it again after the parts it reads
(#4431, step 8). An
updater of level 8 or lower reads such a build as too new for it, takes
only the lamp-update it carries, and that one confirms itself and, in the
same `serve`, runs the switch in its own order: on lamp-9adf a confirmed
self ran its next round 2 s later. Without it, a lamp's own older updater
ran the switch, restarting pai-controls before the voice, and a lamp on a
build from 28 Oct 17:16 to 29 Oct 09:59 (8237 to 8498: updater 8, from
before the voice's own guard release `1c88f2dbd`) came back muted until a
head tap. The ten customer lamps shipped on the stable of the day they
were set up at the factory (the lead, #1711, 30 Oct), which may be one of
those. The cost is the climb itself, about 20 s, on each lamp's next
update; the self-switch every build already makes moves from after the
parts to before them. A lamp that put a carried lamp-update back for good
(`own::refused_for_good`) now takes nothing from a build carrying that same
lamp-update, where before its own updater still switched the parts; that ends
at the next build whose lamp-update differs (Tests' P3 on #4582). A
development lamp on `deploy/units/lamp-update.service`, pinned with no
`LAMP_UPDATE_SELF`, refuses every product build from here ("needs updater 9
or newer") until it is installed again. The test:
`an_updater_of_level_eight_climbs_before_it_switches_any_part`.

### A part added over the air (#3689)

From updater level 8 (`manifest::ADDS_UPDATER`) a round adds a product unit
the lamp lacks (`crate::added`). Every build with the product's units asks
for at least level 8 (9 since second-P1, above), so an updater of level 7 climbs first. It adds only:

- **On a lamp installed as the product:** a managed updater (its own unit
  starts `update/current/lamp-update`), and every part started through its
  `current` link. A lamp of its own pinned units, as lamp-4ace is, is never
  given the product's.
- **What `install` puts on a lamp** (`install::PRODUCT`) and the build
  carries under `product` (or, since #9847, an ordinary service the build
  carries that the updater does not list, below). So the keeper's helper,
  which `install` leaves out until its lamp check, is not added either.
  The own keys' helper is added since #8367: its socket gets its
  `pai.target` link and is started with the round ("The other
  exception" below).
  A unit the lamp has as a link (a masked one) or anything but nothing is
  left as it is. Only `/etc/systemd/system` is looked in: a unit of the same
  name in `/lib/systemd/system` or `/run/systemd/system` would be shadowed by
  the added copy, and lampOS ships none there.
- **A unit whose users the lamp has:** its `User=`, `Group=` and
  `SupplementaryGroups=` (root needs none), read from `/etc/passwd` and
  `/etc/group` only. A user of another source (userdb, NSS) or a numeric
  one reads as missing, which fails safe. A round can't write
  `/etc/passwd`, so one that runs as a user or a group the lamp lacks is not
  added, and that is said. `lamp-update install` makes them.

**Missing paths and slices (#11395).** On a managed lamp already using
`pai.target`, the running updater supplies missing product paths and slices
from its embedded install table only if its size and SHA-256 match the
signed release. If the old updater already recorded that build, the new
updater can finish these additions on the next authorized round for the
same sequence and commit. It keeps the previous build and its unit backups.
A path needs its target, follows the install enablement list and starts
after the watch if the product is active. Existing files, masks and valid
links stay in place. The round rechecks vacancies after waiting for quiet.
The journal names a private directory for each addition. Each new file
or symlink is published with an exclusive hard link to the staged inode.
Until the journal clears, recovery can distinguish the same inode from a
local file with identical bytes or a link with the same target. Recovery
never stops a slice, which may already contain running services.

**A unit newer than the updater that runs the round.** A round runs under
the updater the lamp already has, whose `install::PRODUCT` is as old as that
updater. A product service the build carries that this list lacks (a unit new in
that build) used to be skipped, and landed one build late, at the next
build's round, because a round is keyed on the build number and the lamp then
said `up to date`. Now the build's signed list
decides: a service carried under `product` that the running updater does not
list is added in the same round, written, linked into its part and enabled
into `pai.target` as a listed one is, and started once the watch has
passed. It is held to the same rules: a managed updater, a lamp of the
product's units, a unit the lamp lacks, the users it runs as, and a part the
build's files carry. Beyond them, because no other check of this updater has
seen the unit, its text must start a part through its `current` link and ask
only for links a round writes; one that does not is said
(a line ending "… is not added") and left, and the build is still taken.
Only an ordinary service is added this way: a socket, a timer, a path or a
template has its own line in how `install` enables it, which an older
updater cannot know, so it waits for a round of an updater that lists it (said:
`<unit> is not added: this lamp-update does not know how install enables
it`). A unit `install` leaves out until its lamp check (the keeper's
restart helper) is never added, listed or not, and a unit the updater lists
is added as before. The exit note of such a unit is written by the next
round that switches on an updater that lists it. This helps only from the
round after the lamp runs an updater with this rule: a round under an older
one still skips a unit it does not list.

A round that switches on a managed updater also writes the exit note
`install` writes (`UNIT.d/exit-note.conf`, 0644, [install.md](install.md))
for each of Cloud's fixed services whose unit is on the lamp or written by
the round and which has none, says `wrote …` for each, and reloads systemd
with the units; a note already there is the lamp's and never rewritten,
and a build put back removes the notes it wrote (#7135: before this, a unit a round added, such as `pai-tasks.service`, had
none). A note that cannot be written is said (`… is not written: …; the
round goes on`) and skipped, and the update goes on.

A service of a part already installed here is added beside it, through the
same link. A unit of lamp-update's own that starts through `update/current`
(the region's, `pai-region.service`, #6386) is added beside the folder
lamp-update's own unit starts from, and that link is left as it is: no round
moves it. Before this, such a unit was refused (`update/current is there,
and no unit of this lamp starts through it`), so a lamp that took the
region's build through a round refused every later build. That unit's `lamp-update region`, from `update/current` at every boot, is
also how install's sysstat drop-ins (#7254, [install.md](install.md),
"sysstat's collection off") reach a lamp in a home: a round never writes
install's side files itself. sysstat's kept files are the exception: a
round removes them too ("sysstat's kept files at a round", below). A part new to the
lamp is installed afresh in the folder of its
binary's SHA-256, as a switch installs a build, and its `current` link is
made to name it. A part's template, socket or timer is added when its part
is here or added with it. Each is enabled only if `install` enables it
(`install::enabled`), and then as `systemctl enable` would: the links its
`[Install]` asks for (`WantedBy=` in `<target>.wants/`, `RequiredBy=` in
`<target>.requires/`) are written beside it before the reload. The target may be a
target, a service, a socket, a timer, a path or a device: the body's port one-shot
(`pai-body-port.service`, #8594), lamp-update's own as the region's is, is
wanted by the servo port's `dev-ttyACM0.device`, so it runs each time the port
appears and starts pai-body again if it had given up. One already
there (an old enable) is left as it is, and stays on the way back too. An
`[Install]` with anything else (`Alias=`, `Also=`), or a template's, is
refused. As `install` leaves it, an added unit is enabled for the lamp's
next start and not started inside the switch's watch. Some product units end at once when they
have nothing to do (the waking face before setup, the
Wi-Fi restore, recovery). Started and watched, one of those would read as
stopped, and every build would be put back. The waking face would also
start mid-day. One exception is recovery (`pai-setup-recover.service`,
#4863): once a switching round's watch has passed and the build is kept,
outside the watch, the round starts it once when it is enabled. A start that fails is
said and the round stays switched; nothing it does can put a build back. Each of
its starts, the round's too, first returns a radio left a hotspot to the
station (setup.md, "When the saved network is
gone"); a round still starts it only with the switch on.

The other exception is a long-running part of the lamp
(`crate::added::to_start`, `Round::start_added`). Without it, a part a round
added stayed dead until the lamp's next reboot. A tester's lamp showed it
with `pai-services`: the app showed an account linked, and the link went
nowhere. So, at the same moment as recovery's start (the watch passed, the
build kept, outside the watch), the round starts each unit it added that is:

- a service, not a template, whose `Type=` is not `oneshot`, or a socket
  (#8367: the own keys' helper's, so the app's keys reach it before the next
  boot);
- enabled into `pai.target` (its `[Install]` says `WantedBy=pai.target`
  and the link `pai.target.wants/<unit>` is there);
- inactive, while `pai.target` itself is active.

`pai-services.service` goes first, then the others in the switch's order.
Each is started once with `systemctl start --no-block`, which returns once
systemd has the job, and each start writes one journal line. A running part
is never restarted. A failed part, a timer, a timed service, and a unit
wanted only by another target (the waking face, the Wi-Fi restore,
recovery, the eyes' camera socket by `sockets.target`) are left for the next start, as `install` leaves them. A lamp whose
`pai.target` is not running (not set up) starts none: the target starts
them. A start that fails is said, and the round stays switched.

The same start covers a part the lamp already had (#6699). A part has to be
one the switch changed (its unit or its binary), meet the same three
conditions above, and have **ended cleanly**: inactive, with its last run a
success. On a test lamp on 12 Nov, pai-control exited 0 under a build where its
switch was off. The next three updates installed a pai-control that stays
up without the door (the no-door mode), but a round restarts only
what runs, so pai-control stayed dead and every skill's `do.task` failed
until a manual restart. Now each such part is started once with the added
ones. A failed part is still left, a part the build did not change is not
this round's, and a part still off by its own switch exits again at once.

pai-control itself (`CONTROL_UNIT`) is started even when the build did not
change it, whenever it ended cleanly and is enabled into `pai.target`; it always
serves the owner's side and a skill's runs. That covers lamps already stuck
on an earlier build. This
runs on an **up-to-date** round too, not only after a switch: the round that
installs a build is run by the updater the lamp had, and the new updater
(after its own switch, "lamp-update switching itself") first finds the lamp
up to date. So a lamp whose old updater lacks this gets pai-control started
by the new updater's first round, within one `--every-s`.

A part whose own `Condition…=` skipped its last start (`ConditionResult=no`,
such as pai-control before the setup marker exists) is not started: the
condition would skip it again, every round. A part stopped on purpose with
`systemctl stop` also reads as ended cleanly, so a developer who stops
pai-control (with a switch on) sees it started again by the next round,
within `--every-s`. To keep it off, turn its switches off in a drop-in.

All of it rides the switch's journal (`Switching::added`). A build put
back, or a switch cut short and recovered at the next start, stops each
added unit and removes its file, its links, an emptied `.wants` folder and
the `current` link it made. A new part's folder goes when nothing names it,
and then the folder of its builds (`/opt/pai/<part>/`) too, once empty.

Not shown: any of it on a real systemd or a 7071 lamp. A lamp imaged with
7071 lacks no product unit of today's `install` list, so the first build
that adds adds nothing there. A lamp installed before 22 Oct that runs a
managed updater lacks some (the waking face, the Wi-Fi restore and
recovery among them), and gets them enabled for its next start. A stop of
an added unit systemd never loaded (the switch cut before its reload) is
taken as done. The tests use the round's fake systemd.

### sysstat's kept files at a round (#7254)

Most lamps in homes take a build by a round and never reboot for it, so
the boot run of `lamp-update region` that removes sysstat's kept files
([install.md](install.md), "sysstat's collection off") left them on the
RAM log disk until the next power cut, and the journal stayed short. Every
round that applies (not a dry round, not one waiting for lamp-update's
own switch, and not one that finds the update lock held or cannot take it) now runs the same `install::sysstat_kept_removed` after its
build work, on an up-to-date round too: as with pai-control above, the
new updater's first round finds the lamp up to date, so the files go
within one `--every-s` of the update. The round's sandbox cannot write
`/var/log`, so it asks systemd for the same transient unit the boot run
does (`Systemd::systemd_run`, which runs only `systemd-run`). Each file is
said by name and size once removed. A removal that fails is said once per
updater run for each distinct error, never again each round. Once none is left the round finds
nothing and runs nothing, so a round, install and the boot run never
repeat one another. With `/etc/pai/sysstat-on`, nothing is removed.
journald is never restarted or signalled. The tests use the round's fake
systemd; not shown yet on a lamp.

### Settings and tmpfiles (`LAMP_UPDATE_APPLY`)


A build can carry the product's settings and tmpfiles (`apply.rs`,
#1680): a `settings` list in the signed manifest, each entry `path`,
`text` (inline), `sha256` and `mode` (`0644` or `0600`), or `path` and
`removed: true`. `lamp-update manifest --settings on` writes install's own
(`install::SETTINGS` and `pai.conf`, `install::product_settings`), but
for the product skills' files under `/var/lib/pai/skills/`: those are
`lamp-product-skills`', placed by the round and judged by the skills
guard, so one file never has two writers at the switch. The one setting
there is the Skills Store's public key (#3692):
`deploy/product/settings/var/lib/lampOS/skills/store-key.pub`
(`install::STORE_KEY_SOURCE`), when the repository has it, is carried as
`/var/lib/pai/skills/store-key.pub` (`install::STORE_KEY_SETTING`),
0644, beside the skills and never in a skill's folder. With settings, `lamp-update manifest`
refuses a file that isn't one or two keys, one a line, as a lamp reads it
(`manifest::read_public_keys`). The repository holds the Store's
production key, fingerprint `8717ddcdf9ac22fb`, as the Store's keeper
posted it (`publish::tests::the_repositorys_store_key_is_the_stores_production_key`
pins it). To rotate, the file holds the new key and the old one, a line
each, for a build, then the new one alone; each round writes the build's
file over the one it wrote before
(`apply::tests::the_stores_key_is_written_0644_and_a_rotated_one_replaces_it`).
A build without the file carries no `removed` entry for it, so it leaves a
lamp's key as it is.
The path is one build 7071's fixed settings writer already takes, so a
lamp still on that `lamp-update-back` gets it in a round
(`publish::tests::the_stores_key_is_carried_only_when_the_repository_has_it`
pins the five places as 7071 has them). pai-skills reads it before the
factory's `/etc/pai/skills/store-key.pub` ([skills.md](skills.md), "From
the Skills Store"), and the build's key wins (`package.rs`). So a test lamp
given the test environment's key with `--store-key` trusts only the
production key after any round on the channel, because every round writes the
file again. A test-environment Store check needs a lamp off the channel. Settings alone need
`min_updater` 3 (`manifest::SETTINGS_UPDATER`); `--settings on` also carries
the reset plan described below and therefore raises the floor to 5
(`manifest::RESET_PLAN_UPDATER`). The current `UPDATER` is 17; a build with the product's units raises the floor to 16 (`manifest::SKILL_PARTS_UPDATER`, so older updaters take the new skill check first), past the HAT v2 privacy drop-in (15, `manifest::HATV2_DEV_PRIVACY_UPDATER`, #9865), the factory's acceleration drop-in (13, `manifest::ACCELERATION_UPDATER`, #7946), the switch in the build's own order (9), their service units (6), a part's templates, sockets and timers (7) and the units it adds (8): see "Every lamp switches in its build's order".
A manifest without settings doesn't write the field. A path must be
`/etc/pai/records.json`, `/etc/tmpfiles.d/pai.conf`,
`/etc/pai/skills/store.env` (from updater 10), `/etc/lampOS/models.env`
(from updater 11), or a file in
plain parts under `/etc/pai/expression/`, `/etc/pai/controls/` or
`/var/lib/pai/skills/`; any other refuses the build. So a build never
writes a secret key, the voice's service, the zone, setup's answers,
`body/lamp.env`, `person/name`, the update key or the factory's Store key:
those are setup's, the person's or the lamp's. The only key a build may
write is the Skills Store's public key in the skills folder (above), which
is no secret. At most 128 settings and 160 KB of text.

With `LAMP_UPDATE_APPLY=on` in `lamp-update.service`'s environment:

- **Three-way.** For each setting: the build's before (its SHA-256 in
  `state.json`'s `settings`, as install or the last apply wrote it), the
  build's now (the manifest), and the lamp's now (the file). The lamp's now
  equal to the build's now is only recorded. Equal to the build's before,
  or never there and never recorded, it is written. Otherwise it is the
  lamp's own: kept and said (`kept PATH: this lamp's own`). One the lamp
  removed after it was recorded stays removed. A `removed` setting goes
  only where the file is still the build's before. Install records the
  `pai.conf` it writes; on a lamp installed before that, a
  `pai.conf` with no record that is one install ever shipped
  (`apply::TMPFILES_SHIPPED`) is the build's before, and any other is the
  lamp's own. The round looks at this at step 4. A build whose only change is its settings is switched too.
- **The Store's switch file.** `/etc/pai/skills/store.env`
  (`manifest::STORE_ENV`) is install's, recorded as the other settings are,
  and from updater 10 a build carries it too (`install::product_settings`),
  so a lamp installed before a build turned the Store on gets the build's:
  written while the lamp's copy is the one install wrote, kept and said
  when it was changed on the lamp. pai-cloud names it in
  `EnvironmentFile=`, so a round that writes it restarts pai-cloud. A
  build carrying it asks for updater 10 (`manifest::STORE_ENV_UPDATER`):
  an older updater refuses its path, and so does an older
  `lamp-update-back`, for the whole manifest. So a round that applies and
  would write settings from such a build, while this lamp's settings writer is not the
  lamp-update that runs (its refresh, below, failed or was put back),
  waits and says so: `build N carries /etc/pai/skills/store.env, and
  this lamp's settings writer is older than this lamp-update: waiting for
  it to be refreshed`. When the writer put back is this lamp-update, put
  back for good after its own `back` failed ("Proved, or put back",
  below), the round says so instead: `build N carries …, and this
  lamp-update was put back as the settings writer for good: waiting for a
  newer lamp-update`. A dry round (`check`, a climbed updater's confirm)
  writes nothing and never waits for it. The drop-in `store.conf` stays install's alone.
- **The models switch file.** `/etc/lampOS/models.env`
  (`manifest::MODELS_ENV`, `deploy/product/settings/models.env`,
  `install::MODELS_SETTING`) is carried by every build with settings from
  updater 11 (`manifest::MODELS_ENV_UPDATER`), `LAMP_UPDATE_MODELS=on`. It
  is read by lamp-update itself, never by systemd, and decides the models
  switch when lamp-update's environment doesn't set it ("Models in the
  manifest", above). Install doesn't write it. An older updater and an
  older `lamp-update-back` refuse its path as they do `store.env`'s, so a
  build carrying it asks for updater 11 and waits for the writer's refresh
  the same way (`build N carries /etc/lampOS/models.env, and this lamp's
  settings writer is older ...`). It is outside `/etc/lampOS/update/`,
  which `lamp-update-apply` may not write.
- **The update switch file.** `/etc/lampOS/update.env`
  (`manifest::UPDATE_ENV`, `deploy/product/settings/update.env`,
  `install::UPDATE_SETTING`) is carried by every build with settings from
  updater 12 (`manifest::UPDATE_ENV_UPDATER`, #6607):
  `LAMP_SKILL_DEFAULT_AGENT=on` (the one run
  path, #6685) and
  `LAMP_UPDATE_NOW=on` (the owner's Update now, #7517, on any lamp),
  `LAMP_HERMES_GATEWAY=on` and
  `LAMP_CODEX_ON_LAMP=tap` / `LAMP_CLAUDE_ON_LAMP=tap` (Codex and Claude
  Code on the app's tap, #9646, #9647, on any lamp, read as
  `LAMP_UPDATE_NOW` is but on `tap` exactly, `switches::update_switch_is`;
  `on` is off for them, and `tap` turns no other switch on). No round rewrites lamp-update's own unit, so
  these lines in `lamp-update.service` never reached a lamp already in a
  home. lamp-update reads each switch at its start
  (`switches::update_switches`): set in its environment, `on` exactly (`tap`
  for the two tap switches), and that always wins; not set there at all, this file, by the models switch
  file's rule (`LAMP_SKILL_DEFAULT_AGENT` from the
  file only on a product lamp); a
  missing or garbled file is off. The product file sets
  `LAMP_HERMES_GATEWAY=on`. This controls both Hermes and OpenClaw
  gateway selection according to the current default agent. While
  pai-tasks has not said the default yet (it restarts beside lamp-update),
  a round with OpenClaw already there starts no maintenance one-shot for
  it and leaves its record as it is; the next round that knows the
  default runs it (#11316). A lamp with no choice made in the app is told
  its order's first engine, so this wait ends once pai-tasks answers.
  A round
  places the file as it does
  `models.env`. After each `serve` round lamp-update reads them again, and
  when they differ from its start's (the round wrote or changed the file,
  as the promote round that first carries it does) it starts itself again
  in its own place with the same options (`switches::restart_for`), so they
  take effect with no reboot. Install doesn't write it. A build carrying it asks
  for updater 12 and waits for the writer's refresh the same way. Every
  future lamp-update switch goes in this file, never only in the unit.
- **Root, small.** At the switch, after the journal and normally before any
  unit, link or model moves (the paired head-pins exception is below), the round stages `apply/request.json` and the
  build's envelope in its records and starts `lamp-update-apply.service`
  (`systemctl restart`, which waits for a one-shot). That runs
  `/usr/local/lib/lampos/lamp-update-back apply`, install's fixed copy,
  never `update/current`. It checks the envelope's signature again with
  `/etc/lampOS/update/key.pub` and the path rules above, reads the records
  from `state.json` and never writes it. It writes `apply/back.json` (each
  file's bytes and mode as they were, or absent, and its record) and syncs
  it before the first write, writes each file whole, then runs
  `systemd-tmpfiles --create /etc/tmpfiles.d/pai.conf` if that file
  changed and is there, then writes `apply/done.json` (the records the state takes). The
  round checks the receipt's operation and build sequence against the values
  it actually asked for, before changing any setting record in `state.json`.
  It does not take that expected identity from a request the helper can
  rewrite. A mismatched or malformed receipt fails the apply and follows
  the existing recovery path. Additive fields and later versions keep their
  permanent read-through behavior; an unknown operation is still refused.
  This identity check does not authenticate the helper or validate the
  receipt's record paths or file contents. The round takes matching records
  into `state.json` and removes the request. Its unit:
  `ProtectSystem=strict`, writable only `/etc` (for the image's
  `/etc/asound.conf`, replaced by a rename beside it; what is written
  there is only what the path rules allow), `/var/lib/pai`, the records,
  `/run` (for the tmpfiles) and `/usr/local/libexec`, the update key
  read-only, no network.
- **Head pins follow their readers (#2948).** The product unit `pai-controls.service`
  reads `/etc/pai/controls/controls-pins.json`. The updater selects the matching
  layout in `head_touch.rs` from the Controls unit. For `pai-controls.service`
  it checks `pai-voice.service`, `pai-expression.service` and `pai-body.service`
  with `PAI_HEAD_TOUCH`, `PAI_PRIVACY_CONTROLS` and `PAI_BUS_ROOT` (default
  `/run/pai-bus`). The following example uses the older `lamp-controls.service` layout. When the signed settings carry
  `/etc/lampOS/controls/controls-pins.json` and Controls actually reads that
  path, build-owned pins keep
  `legacy_head: true` with old Voice and Expression units. Only the complete
  new bundle (Voice `LAMP_HEAD_TOUCH=on` and `--controls-mute`, Expression
  `--head-touch`, and Body `LAMP_HEAD_TOUCH=on`) gets false. Controls,
  Expression and Voice's head reader
  must use the same effective bus root (explicit flag, then `LAMP_BUS_ROOT`,
  then the default). Voice's enabled privacy reader must share that root too.
  Body's sleep reader must also use that bus, with its empty or unset
  `LAMP_BUS_ROOT` selecting the default. Its known calibration files retain
  the literal `BODY_POSES` format described in [install](install.md);
  their existing contents are checked, so a file cannot silently disable or
  redirect Body's sleep reader. These per-lamp files remain excluded from
  manifest settings and are not rewritten by the check.
  Legacy head-off readers do not acquire a new Body requirement.
  The helper verifies the signed input first,
  derives only this compatibility bit, and records the hash of the actual
  written bytes. Local wiring is still kept by the three-way rule; an
  incompatible custom file, partial pair, or nonliteral/local override of
  the mode refuses the round rather than guessing. Harmless exit-note
  drop-ins do not block it, nor does the factory's acceleration drop-in
  (#7946): a `lamp-body.service.d/*.conf` holding exactly an `ExecStart=`
  reset and the installed unit's own command, word for word but for the
  number after `--servo-acceleration` (`head_touch::acceleration_only`).
  The bench wrote it (`zz-acceleration-50.conf`) for servos whose EEPROM caps
  acceleration at 50. A round that changes pai-body moves it aside after
  its journal is saved: copied into the records' `aside/` folder (never
  deleted), then taken from its place, one journal line each, so the
  build's own unit runs (its pai-body takes each servo's cap itself,
  docs/body.md). A build put back, or a round cut short, puts it back where
  it was (`Journal::aside`). Any other change in such a file is refused as
  before. Nor does the HAT v2 factory kit's privacy drop-in (#9865): a
  `lamp-controls.service.d/*.conf` under `/etc` holding exactly the kit's
  `[Unit]` (`Wants=` and `After=lamp-dev-privacy.service`), its two
  `ExecStartPre=` copies of the v2 controls files, an `ExecStart=` reset and
  the installed unit's own command word for word with `--privacy-from
  /run/lamp-dev/privacy` after it (`head_touch::hatv2_dev_privacy`); a build
  that carries pai-controls must run that same command. The kit's
  `hatv2-setup.sh` wrote it (`zz-hatv2-dev.conf`) on each v2 lamp it set up
  on a build before pai-controls took v2's privacy section (#9964), where
  the slide reads backwards; an updater at 14 or below refused it every
  round, so those lamps never updated. Unlike the acceleration drop-in it is
  kept where it is, never moved aside: the lamp reads its slide through it
  until a build moves it to pai-controls' own v2 reading. Any other change
  in such a file is refused as before. The kit's reset stand-in,
  `lamp-hatv2-reset.service` (BT_3 held 5 s and let go, a factory reset),
  holds BT_3's line, chip 1 line 5, so pai-controls' request fails beside
  it once its pins name BT_3 (`button_chip`, controls.md). Only a Controls
  from #11342 on reads that section, and its executable names the field
  (serde keeps each field's name in the binary; no Controls before has the
  word, `hatv2_buttons::reads_button_chip`): the round reads the bytes of
  the executable it is about to start, so it needs no build number nor
  manifest field. A round whose
  switch restarts such a pai-controls (its unit changes, or it reads pins the
  round writes) moves it aside, as the acceleration drop-in, when
  the unit at `/etc/systemd/system/lamp-hatv2-reset.service` is the kit's
  own (its one command word for word, `hatv2_buttons::is_stand_in`) and the
  pins pai-controls reads (the file its unit names with `--pins`), as this
  round plans to write them or else as they are, name BT_3 as the reset
  (`hatv2_buttons::reads_bt3`): stopped first, then copied into `aside/`
  and taken from its place. With pins that don't, or a switch that doesn't
  restart Controls, it stays, so a lamp never ends with neither reading its
  reset. Once the settings are written, those pins are read again: when
  they don't name BT_3 after all (a settings writer older than this
  lamp-update gives no `button_chip`), it is put back and started again
  before Controls restarts, and the switch goes on. A build put back, or a
  round cut short, puts it back before the reload and starts it again once
  the units are back, its start count reset first (`Journal::aside`). Its `multi-user.target.wants` link stays: with
  the unit aside it names nothing to start. A later round that restarts
  Controls on a build whose executable cannot read `button_chip` (a promote
  put back, stable 21233 again) writes the kit's unit back from `aside/`
  when nothing is at its path, before the reload, and starts it once that
  Controls is restarted (the Controls it replaces held the line until
  then), its start count reset, before the parts are watched: the link
  enables it again at boot. That switch put back, or cut short, stops it
  and takes it away again before the reload (`Journal::stand_in_back`), the
  copy kept in `aside/`. One reader of BT_3 after each switch, never none
  and never two. On a lamp with the kit's dev
  drop-in, which copies `/etc/lampOS/controls/controls-pins-hatv2.json` over
  Controls' pins before each start, those kit pins are what Controls reads:
  a round that restarts Controls (its unit changes, or the round writes its
  pins) first gives them `button_chip` (their slide is the kit's active-low
  copy; the drop-in is what says HAT v2, `hatv2_buttons::kit_dev_drop_in`),
  keeping them as they were in `aside/`, and a build put back writes them
  back byte for byte. A unit at the stand-in's path that is not the kit's
  own keeps BT_3: no pins are given it and nothing is moved
  (`hatv2_buttons::stand_in_allows`). Controls' effective `--pins` path selects the
  file checked: build-local/custom active pins are kept byte-for-byte and
  checked against their readers, while an unused product pins file follows
  ordinary settings handling without imposing a head-reader restart.
  Settings-off preserves old pins; a unit change
  incompatible with those preserved pins is refused before writes.
  Local head-pair reads inspect the same descriptor they open without
  waiting for a FIFO writer. Regular files and regular-file symlinks keep
  their existing behavior; actual null-device masks remain empty without a
  device read, while other nonregular inputs refuse. Missing files and
  dangling links retain the previous absence behavior. This applies to
  units, drop-ins, known Body calibration and pins when read by this check,
  including the settings helper's projection and verification. It is not
  a deadline for regular-file storage or a new live-touch wait.
  The install tests keep the four refusal cases in owned children with a
  15-second setup bound and a 5-second post-ready bound, including FIFO
  reads without a writer. The five regular/symlink/missing/null-mask cases
  run full fresh installs with the ordinary suite bound and retain their
  file-preservation and head-pins migration assertions. Their old 30-second
  whole-install watchdog also counted durable binary, link and unit writes;
  it was not a preflight-liveness measurement. Product durability is unchanged.
  For a head-pins write, candidate units and links are placed after the
  journal but before apply, so the helper reads the units being installed.
  No service is restarted until the resulting pins match those units.
  An older fixed helper still writes the signed bytes unchanged: if that
  breaks the pair, the round puts everything back and names the mismatch.
  `lamp-update install` refreshes that fixed helper; a self-update alone
  does not. A cut after apply restores the pins and restarts their Controls
  reader even if its unit and binary never changed. This is update-time
  coordination, with no added work in the live touch path. Host regressions
  do not establish physical tap latency or flash durability.
- **Restarted with it.** A part whose unit names a written path, or its
  folder as a folder, is restarted and watched with the switch, as for a
  model: the controls for `controls.json`, the expression for
  `expression.json`. The skills reload by themselves, and the records'
  check reads its file at each run.
- **Put back.** A failed apply, a part not well after the switch, or a
  switch cut short (the journal's `settings`) asks `lamp-update-apply` to
  put back, after the units, links and models. It restores each file from
  `back.json` byte for byte, with its mode, or removes one the build added
  and the folders the apply made for it while they are empty, and its
  record, unless the lamp changed it again since (kept and said). A file
  already as it was (a put-back cut short and asked again) gets its record
  back too. A `back.json` of another build is never used. Then the
  tmpfiles are created again if they are there; nothing they made is
  removed. `back.json` stays as the way back by hand. With no `back.json`
  of this build the apply wrote nothing, so `lamp-update-apply` isn't
  asked at all: the build is put back and refused, and the journal
  cleared.
- **Not installed.** On a lamp installed before this, there is no
  `lamp-update-apply.service` or no `apply` in lamp-update-back: nothing is
  done, the round says `lamp-update-apply.service did nothing`, and the
  build is put back and refused, the journal cleared, since nothing was
  written. Running `lamp-update install` again
  installs both.

`back.json`, the request and `done.json` are read by a
lamp-update-back as old as the lamp's install, as `self.json` is: their
fields keep their meaning, a newer one may add fields, and each side
ignores what it doesn't know. So does a setting in the manifest.

The level-6 carrier doesn't refresh that fixed writer. A later round does,
from the lamp-update that runs (#3689 item 1, #4178): "The settings writer
refreshed", below. The new writer is proved by its own `back`, or the copy
before is put back, and no switch of lamp-update's own begins until it is
proved. [The #3689 settings-writer design](settings-writer-refresh.md) is
the other route, with an independent recovery guard. It wasn't built, and
its record foundation stays unwired.

Explicit off, an invalid value, or absence outside the managed product
carrier default leaves a build's settings unwritten. The round says which
(`build N's settings are not written (...): LAMP_UPDATE_APPLY=on is not
set`). The rest of the build is taken as today. Users and groups aren't
carried: a later step, when a build needs a new one.

### Install's settings in a round (#5984)

Every settings file install writes (`install::SETTINGS`, `STORE_SETTINGS`,
`SETUP_SETTINGS`) has one rule for a round, by who writes it besides
install. A round brings a file to its build's by that rule; "kept" means
the round writes nothing there and says `kept PATH: this lamp's own; the
build's is not written`.

| File | Who writes it | Rule in a round |
|---|---|---|
| `/etc/pai/expression/expression.json` | install and a build's settings only; no part or the app writes it | **Replace** while it is still the one install or a build wrote (its record in `state.json`'s `settings`); changed on the lamp, **kept and said** |
| `/etc/pai/records.json` | install and a build's settings only | **Replace**, or kept and said, as `expression.json` |
| `/etc/pai/controls/controls-pins.json` | install, the factory step (`discover-head`: `head_pads`, `head_rest`), a V1 move (pai-keeper's `provision/`), and install's `own_pins_follow_build` | **Replace** while it is install's or a build's; the lamp's own is **merged by key** (below) |
| `/etc/pai/controls/controls.json` | install, a V1 move, and install's `own_pins_follow_build` (its `head_pads` names) | as `controls-pins.json` |
| `/etc/tmpfiles.d/pai.conf` | install and a build's settings | **Replace**, or kept and said (`apply::TMPFILES_SHIPPED` counts as install's) |
| `/etc/pai/skills/store.env` | install and a build's settings; a change on the lamp is the lamp's | **Replace**, or kept and said |
| `store.conf` (`pai-skills-manage@.service.d/`) | install only | **Install's alone**: not a path a build may write (`manifest::is_setting_path`), so a round leaves it; a change to it needs `lamp-update install` |
| `/etc/pai/setup/serve.json` | `install --setup on` and setup | **Setup's**: never a build's setting; a round leaves it |
| product skills' files (`/var/lib/pai/skills/`) | not settings files | the folder install copies whole is placed by the round from `lamp-product-skills` ("The product's skills", above): a core skill's files put back, one turned on kept on |

**Merged by key** (`apply::MERGED`, `apply::merge_own`): where Controls'
file is the lamp's own and both it and the build's are JSON objects, a
top-level key of the build's the lamp's lacks is added, of the keys
`MERGED` names for that file, and every key the lamp has keeps its value, a
lamp's head pins and their rest among them. For `controls-pins.json` the
one key is `privacy`, the section install's `own_pins_follow_build` adds:
the build's other pin sections, `reset` (the product's factory-reset line
100) among them, are never added, since they name lines of the product's
wiring a board whose pins were set by hand may not share (#7123).
For `controls.json` every key of the build's is added: each of its keys is
one a lamp's own file must already have to be read, or an optional one;
none names a line today. The file is written as install writes a lamp's own
object (pretty JSON, a newline at the end) and said: `merged PATH: added
the build's KEYS; this lamp's own values are kept`. Its record is not
changed, so it stays the lamp's own and the next build's file never
replaces it whole. With nothing to add, or either side not an object, it is
kept and said. The round and `lamp-update-apply` both merge, so the round
restarts Controls for it; a put-back restores the file byte for byte, as
for any setting. A `lamp-update-back` from before this keeps the file whole,
as before, until a round refreshes it ("The settings writer refreshed").
Install's own key moves (the privacy section, the old guessed head pads,
`legacy_head`) stay install's. One section is no build's: a HAT v2 lamp's
own pins (v2's slide section exactly, or the kit's dev drop-in on the
lamp; no `button_chip`, no `reset`, no button, its hand inputs off chip 1)
gain HAT v2's `button_chip`, BT_2 the primary on chip 1 line 12 and BT_3
the reset on line 5 (`hatv2_buttons::give`, #9865), said as `merged PATH:
added the build's button_chip (HAT v2's BT_2 and BT_3, #9865); …`, unless
a unit not the kit's own sits at the stand-in's path. Install gives it
too, only with no unit there. A v1 lamp's slide is active-low and it has
no kit drop-in, so its pins never gain it. A build before #11342 reads
past the section (controls.md).

Tests (`crates/update/tests/round/install_settings.rs`):
`a_round_over_an_older_installed_expression_gives_the_builds`,
`a_lamps_own_pins_survive_a_round_and_gain_the_builds_new_keys`,
`a_lamps_own_pins_without_a_reset_line_gain_privacy_and_never_the_builds_reset`,
`an_expression_changed_on_the_lamp_is_kept_whole_and_said`; in
`crates/update/src/apply.rs`:
`own_pins_gain_only_privacy_and_a_put_back_restores_them`,
`own_controls_gain_every_new_key_of_the_builds`,
`an_own_file_not_an_object_and_a_removed_setting_are_not_merged`.

### Setup's reset plan (#806)

The reset plan, `/etc/pai/setup/reset-plan.json`, is what the 5 s reset
wipes. It is the product's and never the person's: an old plan makes the
reset wipe less than the build's stores, so a person's own keys or display
name would survive a reset. Found on lamp-06c1 on 21 Oct: its plan was the
fixture of 19 Oct (`4de8ebe1c`, sha256 `5dff6f81…`), 10 stores short, kept
by install as "this lamp's own" and never carried by a round.

- **Carried.** `lamp-update manifest --settings on` also writes
  `reset_plan`, the fixture `crates/setup/fixtures/reset-plan-product.json`
  as one setting (`install::reset_plan_setting`), 0644, and raises
  `min_updater` to 5 (`manifest::RESET_PLAN_UPDATER`). `UPDATER` is 17. It
  is a field of its own, not in `settings`, for the image's reason: a
  lamp-update-back from before it refuses a setting path it doesn't know,
  and passes over a field it doesn't know. Its path must be the plan's,
  never removed, 0644, at most 16 KiB (`manifest::check_reset_plan`).
- **Always the build's.** With `LAMP_UPDATE_APPLY=on`, wherever the lamp
  has a plan, lamp-update-apply writes the build's over it, whatever it
  is (`apply::reset_plan_step`): a past build's, one placed by hand, one
  changed on the lamp. It is never kept as the lamp's own. The build's
  already there is only recorded. A lamp with no plan gets none: on a lamp
  set up by hand (lamp-4ace), with setup's marker, a plan would start
  `pai-setup-reset.service` and arm the 5 s reset.
- **Backed up.** Before the first write, the old plan is copied whole into
  the records as `reset-plan.json.before-<build>` (`-<ms>` after it if one
  of another plan has that name), 0600, unless it is the plan recorded
  (a build wrote it, and `back.json` holds it). The journal line says
  whether it was a plan an earlier build shipped
  (`install::RESET_PLAN_SHIPPED`, every version of the fixture in git) or
  one no build shipped. `back.json` holds it as every setting, so a build
  put back puts the old plan back byte for byte.
- **Nothing restarted.** No part is restarted for it: the reset's watcher
  hands each reset to `pai-setup reset-now --plan`, which reads the file
  again.
- **An older lamp-update-back** (installed before this) writes the rest of
  the build's settings and not the plan; the round goes on and says
  `/etc/pai/setup/reset-plan.json was not written: this lamp's
  lamp-update-back is older than it, so install again`.
- **Install** does the same at every run (`install::reset_plan`): with
  `--setup on` it writes the plan where there is none; with or without it,
  it writes the build's over any other, the old one kept in the records
  first, and records it. Without `--setup on`, a lamp with no plan gets
  none.

### The image's own files (`LAMP_UPDATE_IMAGE`, off)

The image lays down files of its own that `install` never placed
(`robots/lamp/rootfs/`, and `robots/lamp/overrides/<variant>/rootfs/`
over it): a fix to one reached only newly imaged lamps (#1369). A build can
carry them (`image.rs`, #1680 step 6): an `image` list in the signed
manifest, each entry `variant`, `path`, `text`, `sha256` and `shipped`.
Not in `settings`: install's fixed `lamp-update-back` refuses a setting
path it doesn't know, and ignores a field it doesn't know.

- **Which.** Only `manifest::IMAGE_FILES` (checked when the manifest is
  read, and again by lamp-update-apply before its first write, as on
  put-back; a build that names any other path, or one path as both a
  setting and an image file, writes nothing): `/etc/asound.conf`,
  ramlog's `/etc/default/orangepi-ramlog` (#2602; the base image's own
  file is listed as shipped too, so it is replaced, and a lamp's own
  `SIZE` is kept), `pai-cmedia-speaker.service`, `respeaker-lite-softvol.service`,
  logrotate's `zz-lamp-ramlog.conf` and its `pai-ramlog-postrotate`,
  ramlog's `zz-lamp-journal-keep.conf` and its `pai-journal-keep` (#2602:
  the last 2 boots' journal on the eMMC; a daemon-reload, so the next
  shutdown keeps, and the boot after links; since #5144 it also wants
  `pai-journal-setup.timer`), `pai-journal-setup.service` and
  `pai-journal-setup.timer` (#5144: a first-time setup's journal on the
  eMMC; started at the next boot, install.md), the voice's
  `pai-voice.service.d/pai-fault-keep.conf` (#8713: a fault's last lines
  on the eMMC; a daemon-reload, so the voice's next stop runs it, no
  restart), journald's `zz-lamp-journal.conf`, and the udev rules `90-respeaker-lite`,
  `91-pulseaudio-hal-ignore` and `99-lamp-device`. Never V1's HAL
  (`/opt/hal/.env`, `led-boot`/`led-shutdown`, `hal.service`'s drop-in),
  never the radio scripts (`device-ap-mode`/`device-sta-mode` are written
  by `build-orangepi.sh`, not files in the tree), and never a drop-in a
  lamp or a person made, such as lamp-4ace's
  `pai-cmedia-speaker.service.d/30-local-gain.conf`.
- **Variants.** `lamp-update manifest --image robots/lamp` writes each
  variant merged as `apply-overrides.py` merges it: the variant's own file
  where it has one, else the standard one. On the lamp, the variant is
  `/etc/autonomous/hardware-profile` as the image wrote it (none, empty or
  `standard`: the standard lamp); one that isn't a plain name carries
  nothing. `min_updater` is then at least 4 (`manifest::IMAGE_UPDATER`).
- **Shipped.** `install` never recorded these files, so the build's before
  is also every SHA-256 the image has shipped at that path for that
  variant: `deploy/image/shipped.json`, from the history of `robots/lamp`.
  Publishing refuses a file whose SHA-256 it doesn't list, and a test
  (`image::tests`) fails the same way: change a file in `robots/lamp`, add
  its new SHA-256, never remove one. A lamp's file that is none of them
  and not what an update recorded is the lamp's own: kept and said.
- **Written** by `lamp-update-apply` with the settings, by the same rule,
  when the round's request says `image` (only with the switch on). Each
  unit (not a drop-in) is first staged in `/run/lampos-update-apply/` and
  checked with `systemd-analyze verify`; one systemd can't load fails the
  apply with nothing written. After the writes: `systemctl daemon-reload`
  for a unit or a unit's drop-in, `udevadm control --reload` for a rule
  (no trigger: a rule is used at the next plug or boot), and
  `pai-cmedia-speaker.service` started once when it changed (a failure
  there is said: a lamp without the C-Media card). A put-back restores each
  file byte for byte and runs the same reloads.
- **journald is never restarted** or signalled by an update (the first
  builder on #1680, 19:48: restarting it broke every part's log pipe on
  15 Oct). Its drop-in is read at the next boot, and that is said. Every
  command lamp-update-apply runs passes `image::guard` first, which
  refuses any that names journald.
- **The voice, at a quiet moment.** `/etc/asound.conf` changed restarts
  the voice (`image::restarts`), which ALSA's configuration reaches only
  when it opens its devices. A round writes it only after the switch's
  quiet gate (`quiet.rs`: nobody heard or answered and the voice resting
  for 45 s), the gate every switch of the voice passes. With no quiet
  moment within the initial `--quiet-wait-s`, nothing is written or
  restarted, the round ends `not-quiet`, and the next round tries again.
  A lamp's own `asound.conf`, kept, restarts nothing.
- **Older lamp-update-back.** A lamp installed before this has a
  lamp-update-back that ignores `image`: nothing of it is written, the
  round says so (`this lamp's lamp-update-back is older than them, so
  install again`), and the rest of the build goes on. A part restarted
  only for a file not written (the voice for `asound.conf`) isn't
  restarted.
- **check-units.** The image's units (`pai-cmedia-speaker.service`,
  `respeaker-lite-softvol.service`) are "the image's", not "not in the
  product". With `--image robots/lamp [--variant NAME]` each is compared
  with that variant's, and a difference fails the check.

Off, or absent: none of the image's files is written, except the journal's
(below); neither they nor `/etc/autonomous/hardware-profile` is read (a
build carrying a journal file has the profile read for it), and the round
says so (a build with both says `image files but the journal's are not
written`) (`build N's image files are not written:
LAMP_UPDATE_IMAGE=on is not set`). On, a profile or image file that can't be
read is said, and the rest of the build goes on without the image's files.

The release publisher omits both image options. Migrated lamps still use
`lamp-journal-setup.timer` to clean up `/var/lib/lamp-journal`. Switching
to the new timer alone would leave expired logs in that directory.

For an offline manifest, `--journal-image robots/lamp` selects the six
journal files below for every hardware variant. Use `--image` separately
for the full image. The 20 MiB limit controls space. Retention time depends
on log volume.

**The journal's files, with the switch off (#7254).** When a build includes these files, a lamp can update
the journal's size and the clean-shutdown keep without the
whole image: `manifest::JOURNAL_FILES`, today journald's
`zz-lamp-journal.conf`, ramlog's `zz-lamp-journal-keep.conf`,
`/usr/local/libexec/pai-journal-keep`, the voice's fault keep
`pai-fault-keep.conf` (#8713), and `pai-journal-setup.service` with its
timer, which ramlog's drop-in wants and which deletes kept journal after
72 hours (#5144, #5358), each one of `IMAGE_FILES`. When a
build carries any of them and the switch is off, the round asks
`lamp-update-apply` for them alone (`image_journal` in `request.json`,
`image` off), and the writer takes the build's image files that are in that
list and no other, by the same rule as above: a file is written only where
the lamp has a version the image shipped, so a hand edit is kept and said.
No new manifest field, so no `min_updater`: a writer older than
`image_journal` ignores it and writes no image file at all, and the round
finds them not written as it does for any file the writer left. journald is
never restarted or signalled: its drop-in is read at the next boot. A second round finds them as written and changes nothing.

## What was measured, and where

On the development Mac (Intel, macOS 26.6, Rust 1.96.0), not on a lamp:

- `cargo test -p pai-update -- --test-threads=1`: 29 unit tests and 15
  rounds on a lamp made of files (`tests/round.rs`), passed; one test
  against the network ignored.
- The rounds, with a channel, systemd, bus and clock of the test's own:
  a new build installed beside and switched (only the voice restarted,
  after 45 s of quiet and a 60 s watch); a unit the build carries carried,
  with the build written in; a bad signature and a bad checksum refused
  with nothing installed and systemd not asked; a part that dies put back
  (the units and `/opt/pai` byte for byte as before, the new folders
  removed) and its build not tried again; a part in error in the lamp's
  health put back after its minute; no network: nothing changes and it
  says so; the voice not switched while someone speaks every 30 s, then
  switched in the next quiet round; a disk too full refused before anything
  is written; without `--apply` nothing written, records included; an older
  build refused; a switch cut short put back at the next start; a new
  worker beside an unchanged voice in a folder named by its list; a folder
  made two builds ago removed and the one installed by hand kept; a part
  whose folder is gone installed afresh; a voice that is well put back only
  5 s after the last word; a part put back saying its restarts and last
  line in the outcome and never in `state.json` or `log.jsonl`; the old
  build not well either, the first unit not well's line after `after`; no
  line asked of a good switch, none said when there is none, and none asked
  when systemd itself cannot be asked; the journal line picked from
  `journalctl -o json` (the unit's own last, others' and the old main
  process's skipped, cleaned and cut); a command bounded in time and read
  whole however much it prints; the units' state query (`systemctl show`)
  bounded too, within 5 s (`JOURNAL_WITHIN`), group-safe and capped as the
  other queries (1 MiB stdout; stderr drained, 64 KiB kept): one that
  stalls, or ends while a child it left holds its pipes, is an error and
  that child is killed with its group; a failed query says its trimmed
  stderr. In the watch a failed query is asked again until the watch's
  deadline, putting back only if systemd still cannot be asked at the end.
  Install's own commands go through the same helper: its `systemctl`
  steps and Harness's service steps within 120 s (`RESTART_WITHIN`),
  Harness's installer, which fetches, within 15 min (`INSTALLER_WITHIN`),
  `systemd-tmpfiles` and `date +%z` within 5 s, `harness version` within
  30 s (`VERSION_WITHIN`; past it, the Harness there is kept as not
  known, never installed over); one that stalls or leaves a child holding its pipes is an
  error naming it and the bound, a failed one says its trimmed stderr.
- With product parts (task #811, `cargo test -p pai-update --test round`,
  19 rounds): a lamp with both kinds switched in one round, the voice by its
  unit and the eyes by their link, the eyes' unit byte for byte the same; a
  product part that dies put back by its link, the lamp byte for byte as
  before; a link switch cut short put back at the next start; a product part
  keeping its build and the one before, the one two builds ago removed and
  the one installed by hand kept. With the link never moved on purpose,
  those four fail and the other fifteen pass.
- After install (#1680, `a_round_after_install_keeps_lamp_updates_own_folder`):
  a blank lamp given build 1 by `lamp-update install`, then a round that
  switches to build 2, keeps `update/current` naming a folder that is there.
  Without the fix the round removes that folder and the test fails.
- Settings and tmpfiles (#1680, `apply.rs` and `tests/round.rs`,
  `LAMP_UPDATE_APPLY` on unless said): a setting still the build's is
  written at the switch, before any part restarts, and only the part whose
  unit reads it is restarted; one the lamp changed or removed is kept; the
  tmpfiles are created once when `pai.conf` changed; a part not well,
  and a switch cut short after the apply, put each file back byte for byte
  with its mode and its record; one changed again since is kept; another
  build's `back.json` is never used; an envelope signed with another key,
  or of another build, writes nothing; a lamp without lamp-update-apply puts
  the build back with nothing written, its journal cleared and the build
  refused; with the switch off nothing is written and that is said. With
  the put-back left out, the two put-back tests of `tests/round.rs` fail.
  From the review of #1913: a product lamp whose `pai.conf` install wrote
  without a record takes the build's, and an unrecorded one of its own is
  kept; install records it; a put-back asked again after being cut short
  puts every record back; the tmpfiles are created only when they are
  there; a new skill's folder goes with it and one the person added to
  stays; a link left beside a temp file is replaced, never written
  through. Each fails with its fix taken out.
- Apply receipt identity (#3689, `apply::merge_for` and the parent-round
  control), qualified on 27 October on Apple Silicon
  (`aarch64-apple-darwin`, macOS 26.6.2, Rust 1.96.0), distinct from the
  historical Intel host named above. On base `e362659ce`, fmt and
  strict Update all-target Clippy passed; the full library passed
  **152 / 0 / 2 ignored**, and 65 selected settings, image, reset-plan,
  head-touch and product-carrier round tests passed **65 / 0**, with 132
  filtered out. Both wrong-identity library controls failed on the original
  production, as did the rewritten-request round control, which incorrectly
  returned `Switched(2)`. That old round stopped at its first operation case;
  the separate library test proved the sequence failure. All six new test
  functions pass with the fix, including both parent-round variants and
  later-version/additive-field acceptance. These local results do not cover
  the whole round suite, Linux/ARM64, a device, helper authentication or the
  frozen writer guard.
  A later gate on the same Apple Silicon host, on base `1fb93206e`, adds
  two controls that wrap the actual
  applier: a wrong Apply receipt still restores overwritten, removed and new
  settings, modes and records through real Back; a wrong Back receipt keeps
  the incomplete journal until a later idempotent Back is acknowledged,
  without applying the refused build again. Full library **155 / 0 / 2
  ignored** and the prior 65 plus those two round tests **67 / 0**, with 134
  filtered out, pass with fmt and strict Update all-target Clippy. These are
  filesystem/FakeSystemd fixtures, not a root one-shot, reboot or lamp trial;
  their results are separate from the earlier `e362659ce` qualification.
- Models in the manifest (#1680, `tests/round.rs`, `LAMP_UPDATE_MODELS`
  on unless said): a changed eyes model is fetched once, checked, and its
  path linked into the store with the eyes switched, install's file kept
  in the store; a changed voice model goes into a new voice folder though
  the binary is the same; unchanged models aren't fetched and install's
  file stays a file; a model whose bytes don't match refuses the build
  with the lamp byte for byte the same and nothing restarted; a part that
  dies puts the model back as install's file; a switch cut short puts it
  back at the next start; only a model changing restarts the eyes, and
  after three builds the store keeps the last two builds' models; 50 MB of
  models on a disk with 10 MB to spare is refused before any model URL is
  read, the number in `log.jsonl`; a model new beside a part whose folder
  already holds its pinned one, as CAM++ beside the voice, is the only one
  fetched, a copy that doesn't match refusing the build with the lamp byte
  for byte the same and the next build placing it beside the kept one
  (`a_model_new_beside_a_part_is_the_only_one_fetched_and_a_bad_copy_switches_nothing`); with the switch off a build with another
  model is refused and one with the lamp's models is taken as today. From
  the review of #1879: a model path that can't be put back leaves the
  others put back and the journal kept, a store entry still linked kept
  (`a_model_that_cannot_be_put_back_leaves_the_others_put_back_and_the_journal_kept`);
  a model-only switch cut short restarts the eyes
  (`a_model_only_switch_cut_short_restarts_the_part_that_reads_it`); a
  `state.json` set aside keeps the linked entries
  (`prune_keeps_what_a_model_path_links_to_when_the_state_was_set_aside`);
  a model fetch cut by the network is unreachable
  (`a_model_fetch_cut_by_the_network_is_unreachable_not_refused`); off and
  on both keep a lamp's own model
  (`with_the_switch_off_a_lamps_own_model_is_kept_as_with_it_on`); and with
  `self_switch` on and models off, the new updater confirms, the build waits
  with nothing written, and no round climbs again
  (`with_models_off_a_new_updater_confirms_and_the_build_waits_for_models`).
- lamp-update switching itself (#1680, `tests/round.rs`, on a lamp given
  build 1 by `install`, with `self_switch` on unless said): a new updater
  that confirms keeps its switch, and a later failure or the deadline leaves
  it; a new binary that exits at once (a real `#!/bin/sh` `exit 1`, run) is
  put back by `OnFailure=`'s run of back and refused; one that runs but isn't
  confirmed is waited for at 1 min and put back after 10; one that refuses
  every manifest (another key) or cannot reach the channel never confirms,
  and is put back by the deadline; while `self.json` waits a round is
  refused with the lamp byte for byte the same, and with the lock held
  elsewhere the confirmation, back and a round all do nothing; with the
  switch off the round switches the parts and lamp-update stays, and back
  and the confirmation write nothing; install writes back at its fixed path,
  0755, outside `ReadWritePaths`, and two self-switching rounds leave it as
  it was; back reads a `self.json` of version 5 with fields it doesn't know.
  Prune keeps the running binary's folder, both in a round by hand with no
  lamp-update unit and in one made by the old binary after its own switch.
  Without the fix both tests fail.
- Independent self-update recovery (#2700, `tests/round/self_recovery.rs`):
  a missing, non-executable, directory or symlink fallback defers only the
  updater; an unavailable recovery query also defers it, then a later ready
  round takes the same candidate. The `min_updater` path leaves all parts
  unchanged while recovery is unavailable. Off, unchanged and refused
  candidates do not query recovery. `world.rs` tests distinguish a running,
  persistently enabled timer from inactive or runtime-only enablement.
- Self-switch cut fixtures (#2810, `tests/round/self_cuts.rs`): six tests
  cover the five prefixes described above and the off switch. Recovery
  completes through confirmation or put-back and a subsequent round;
  interrupted put-back is retried without losing the runnable current
  updater or changing the fixed fallback. A separately reconstructed
  post-refusal prefix clears stale pending state without a duplicate
  refusal. These are logical-prefix checks, not a lamp-storage power-cut
  result.
- The real HTTPS path, once, by hand (the ignored test
  `a_release_file_from_github`): 646 bytes of this repository's
  `models/ambernet` release, through GitHub's redirect to
  `release-assets.githubusercontent.com`, and a missing asset read as
  missing. 0.88 s.
- `lamp-update manifest` on run 144's real artifact (`main` at
  `bc3fccb54`) and this repository's `deploy/`: 31 binaries (146.95 MB), 12
  units (nine of lamp-4ace's, three of lamp-52e6's; `pai-voice-pilot@` and
  the templates are not parts installed by build). `check` against a lamp
  made of lamp-4ace's units, with a key made for that check and thrown
  away, printed the plan for nine units and wrote nothing.

### Lamp trials: local channels signed with test keys

- **19 October 2026, 10:54–10:59 (+07), lamp-4ace:** the first builder's
  [parts update proof on #737](https://github.com/autonomous-ai/physical-ai/issues/737#issuecomment-6259361314)
  ran `lamp-update once --apply on`. Build 3005 installed 15 parts beside
  the old ones, switched at a quiet moment and passed the health watch.
  Build 3006 deliberately failed the voice and was put back automatically.
  The body was excluded from the channel and kept its build.
- **20 October 2026, 05:54–06:11 (+07), lamp-4ace:**
  [the self-update proof on #1788](https://github.com/autonomous-ai/physical-ai/pull/1788#issuecomment-6279387052)
  ran `run-1788.sh` v3b on merged commit `647f1ee63`. Cases A, B and C and
  restoration passed: a good updater confirmed; one that exited was put
  back 107 s after the restart; one that never confirmed was put back about
  693 s after its switch (the 600 s deadline plus a timer pass). The channel
  used the lamp's installed sequence, so only lamp-update switched: no
  product part or skill changed. Restoration checked the records, units,
  fallback binary and key against their originals, removed the trial's
  unit and drop-in, and left lamp-update inactive as before.

Both trials used local channels and test keys. They do not show a release
fetched over the internet with the real signing key, an update including
the body, or a combined update of models, settings and image files.

## On lamp-4ace: from one build of `main` to the next

For the first builder, who owns the lamp. Before CI publishes, the channel
is a folder on the lamp, made on the office Mac from two runs' artifacts and
signed with a key the first builder makes there for this test (never
committed, never the owner's real key). `L` is the runbook's SSH alias.

1. **Room first.**

   ```sh
   L 'df -h / /opt/pai /var/tmp; sudo du -sh /opt/pai/* | sort -h | tail'
   ```

   A round needs the new folders whole (the voice's about 94 MB with its
   worker, model and library; every changed part together under about
   150 MB) and 256 MB to spare; the channel folder copied to `/var/tmp` is
   another 147 MB. If the disk is near its 10% warning, old folders in
   `/opt/pai/releases/` the units do not name are the first builder's to
   remove by hand: lamp-update never removes a folder it did not make.

2. **What the lamp runs, written down** (joining.md):

   ```sh
   L 'systemctl list-units "pai*" "lamp-update*"; sha256sum /etc/systemd/system/pai-*.service /etc/systemd/system/lamp-update*.service; ls /opt/pai/*/ /opt/lampOS/update/'
   ```

3. **A key, and the channel folder, on the Mac** (from `os/`, a
   checkout of this branch; `B` is the run of the `main` head to go
   to, built after the one installed):

   ```sh
   umask 077; openssl genpkey -algorithm ed25519 -outform DER | base64 > ~/lampos-update-test.key
   cargo run -q -p pai-update -- public-key --key-file ~/lampos-update-test.key > ~/lampos-update-test.pub
   gh run download B -R autonomous-ai/physical-ai -n lampos-arm64-<sha of B> -D ~/lampos-channel
   cargo run -q -p pai-update -- manifest --binaries ~/lampos-channel --deploy deploy --skills skills \
     --channel lamp-voice --sequence <run number of B> --commit <sha of B> \
     --files-url file:///var/tmp/lampos-channel/
   cargo run -q -p pai-update -- sign --key-file ~/lampos-update-test.key \
     --manifest ~/lampos-channel/manifest.json --out ~/lampos-channel/lampos-manifest.json
   ```

4. **lamp-update and the key on the lamp** (the binary from B's artifact,
   or from this branch's ARM64 run):

   ```sh
   scp -r ~/lampos-channel LAMP:/var/tmp/      # with the runbook's key options
   H=$(shasum -a 256 ~/lampos-channel/lamp-update | cut -c1-64)
   L "sudo install -D -m 0755 /var/tmp/lampos-channel/lamp-update /opt/lampOS/update/$H/lamp-update"
   L 'sudo install -m 0644 /dev/stdin /var/tmp/lampos-channel/test.pub' < ~/lampos-update-test.pub
   L 'sudo sync'
   ```

   **Never write the test key into `/etc/lampOS/update/key.pub`.** That file is
   the lamp's trust root, put there at the factory and never written by
   setup or a round; a lamp that keeps a test key there trusts nothing the
   product signs, so no round can read stable's manifest and it never updates
   (lamp-9adf, 23 Nov, #8353: refused every round with "signed with key
   54213f8d3aa2f241, and this lamp trusts key acdeb27da34006fe"). The test
   key rides beside the channel folder and is passed as `--key-file` to each
   command below, as the row scripts do; the lamp's real key is never touched.
   If one was written by hand, put the production one back (its fingerprint,
   the first 16 hex of the SHA-256 of the base64-decoded line, is
   `54213f8d3aa2f241`) and check it before and after.

5. **The dry run** (writes nothing):

   ```sh
   L "sudo /opt/lampOS/update/$H/lamp-update check --channel-url file:///var/tmp/lampos-channel/ --key-file /var/tmp/lampos-channel/test.pub"
   ```

   It names each unit that would change, old folder to new, and every line
   of its unit file that would change. **Read those lines.** They come from
   `deploy/lamp-4ace/` in build B; where the repository's copy is not what
   the lamp runs, carrying it would undo what was set on the lamp (a switch
   turned on there and not in the repository). Make the two agree first.

6. **The minute with the switch off**: the unit from the template, with
   `@UNIT_ID@` `lamp-4ace`, `@UPDATE_SHA256@` `$H`, `@UPDATE_CHANNEL_URL@`
   `file:///var/tmp/lampos-channel/` and `@UPDATE_APPLY@` `off`; then
   `sudo systemctl start lamp-update`, a minute, and
   `journalctl -u lamp-update -o cat` says what it would do. Step 2's
   commands again: the same. The unit keeps the lamp's own key; for this
   minute a drop-in (`ExecStart=` emptied, then the same line with
   `--key-file /var/tmp/lampos-channel/test.pub`) carries the test key,
   removed after, as the row scripts' `serve_dropin` does.

7. **One round, attended:**

   ```sh
   L "sudo /opt/lampOS/update/$H/lamp-update once --channel-url file:///var/tmp/lampos-channel/ --key-file /var/tmp/lampos-channel/test.pub --apply on; echo status \$?"
   L 'sudo tail -n 5 /var/lib/lampos-update/log.jsonl; pai-health; sudo sync'
   ```

   It waits for 45 s of quiet (up to an hour), switches, watches a minute,
   and prints `switched to build N; every part is well`, or what it put
   back and why. Then speak to the lamp.

8. **A rollback on purpose** (optional, attended, a few seconds without a
   voice): a copy of the channel folder with `pai-bus` copied over
   `pai-voice` and `SHA256SUMS` removed (it no longer matches), the
   manifest made and signed again with a greater `--sequence`. Given the
   voice's arguments `pai-bus` prints its usage and exits with 2, systemd
   starts it again, and the round must put the voice back within seconds.

9. **On:** `@UPDATE_APPLY@` `on`, and, once the CI job publishes,
   `@UPDATE_CHANNEL_URL@`
   `https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/`
   with the owner's public key in `key.pub`.

## What parts say to each other, one build apart

The parts of one build are signed together, but they are not switched
together. For a while, short or long, a part of the new build talks to a
part of the one before. The rule (the first builder on #3126, 23 Oct):
**any change to what one part says to another works with the previous
build on the other side, both ways.** That covers the bus, the sockets,
memory's protocol and the tool calls between crates.

- **An old reader ignores new fields.** A field or a value the next build
  adds is skipped by the build before, and it goes on as it did.
- **A new reader refused by an old server acts safely and says so.** It
  does not guess and does not act on half an answer. #3127 is the example:
  an older pai-memory refuses `observations`, so the voice removes nothing
  and tells the person it couldn't forget.

Why the window can't be zero:

- **Signed together.** pai-voice and pai-memory are both `core`
  (`deploy/package-binaries.json:4-5`), and one envelope covers the whole
  manifest (`lampos-publish.py`'s `prepare` signs `manifest.json` into it).
  Publication is on: main's push runs `lampos-arm64.yml`'s "sign and
  publish" job, behind `vars.LAMPOS_UPDATE_PUBLISH`.
- **Not switched as one step.** Each `current` link is renamed in turn,
  and each active changed unit is restarted separately, in the candidate
  unit graph's startup order (step 8 above). Voice's declared prerequisites
  restart before it; old Voice can talk to new Memory while Voice waits
  for its own quiet boundary, up to `--quiet-wait-s` (3600 s by default).
  Dependents that declare themselves after Voice still restart after it.
- **Failures leave a mixed build.** Put-back uses the saved old startup
  graph and waits for a gap between turns at Voice's own restart boundary.
  New Voice can therefore talk to restored old servers during that wait.
  A failed restart, a power cut between renames, or a part that was not
  running (switched, not started) can also leave two versions in use.
- **Test lamps skew on purpose.** lamp-4ace's units pin each part's build,
  and `deploy.sh` swaps the voice alone (`deploy/lamp-4ace/RUNBOOK.md:51`).
  lamp-06c1 runs a hand-swapped voice on an older build
  (`deploy/lamp-06c1/LAMP.md:2`).

The app's Check for update (#4153) is one such change. An older
lamp-update never subscribes to `update/check`, so it ignores it and its
rounds go on every `--every-s`. A newer pai-cloud beside it sees that
nobody reads the topic (no subscriber took the message) and refuses with
`lamp-update is not listening for a check`, so the app is never told a round
started when none will. An older pai-cloud never says a check, and a newer
lamp-update waits as before. Even when one is taken, the app follows the
round on `update.status`, not on the check's reply.

Who is known at the lamp (#10152) is another. The eyes no longer write
their known file and its siblings in `/run/pai-eyes`; they answer
`{"known":true}` and `{"tellable_check":[ids]}` on the bus's `eyes/who`,
and the waits on `eyes/known` (their who socket and its
`{"known_subscribe":true}` until #10152's last step)
([eyes.md](eyes.md#who-is-known-asked-10152)). New eyes beside an older
voice, pai-skills or pai-cloud: the old readers find no file, or no who
socket, and read nobody known, and the cloud sends a named text unnamed,
until they are switched too. An older unit that still passes `--known-file`
or `--who-socket` to new eyes starts them: the flag is taken and ignored,
with a journal line.
A new voice, pai-skills or pai-cloud asks on the bus, so older
eyes, which serve no `eyes/who` or `eyes/known`, are not reached: nobody
known and nothing tellable, never a stale name, and the voice's journal
says the eyes' who service is not reached. Either way a known
person is not named for that while, and nobody is named who should not be.

Dependency order changes which side moves first; it does not remove the
compatibility rule. The updater reads the managed base service files:
drop-ins, aliases, symlinked units and dependency paths through external,
socket or target units are not resolved. Restart order is not a readiness
handshake or an atomic protocol cutover.

## Every part's saved data, one version ahead

An update can be put back, by a round, by `install` or by hand, after a
newer build has already written its data. On 18 Oct a PR check wrote
`told` into pai-tasks' store, and the installed build refused it at
start (#1505). The rule since (#1505, the first builder at 14:02, 18 Oct):
**each part's store reads one release forward, and what can't be read is
set aside, never dropped.** An extra field or a new value written by the
next build is read; the unknowns are kept or dropped as the store says;
the part starts. A store it truly can't read (a real schema bump) is set
aside under a new name with a journal line, and the part starts without
it.

**And one version back** (the build row "Updates cover the whole lamp, V3 to
V5", 21 Oct): each store as its day's build wrote it is kept as a
fixture, and every later build's tests read it, as a restart in the same
boot and after a reboot. A shape change adds the new day's file and keeps
the old ones. Kept so far, each in its crate's `tests/fixtures/stores/`:
pai-tasks (the state and the database around it, as SQL); pai-schedule
(its reminders and timers, the same two, and the voice's delivery ledger,
which Schedule's code keeps in a store of its own); memory across days (its database,
as SQL); the eyes (their known people); lamp-update (its own state and
journal); the voice (its thread file, which outlives a restart in
`/run/pai-voice`); and pai-cloud's reports (setup's answer, the person's
own choice, the queue and the exit note a crash came from, and the login a
ping rotated, `rotated.json`); the controls (`controls.json`, the product's
pins file, read with `--touch`, and the pins file prepare gives a lamp moved
from V1, read without it); the skills turned off (`off`, read by pai-skills at
a start and by pai-cloud for the app); pai-records (a voice session
folder, taken as a session with nothing refused); and the body (#5759): the
lamp's own poses, `/etc/pai/body/lamp.env`, in each shape its writers give
and as lamp-06c1 and lamp-fc4b hold it, started from the product unit and read
by the let-go, the generic package's seated `measured.env` started from its
own unit, and the first stand's record, read so a lamp that stood never asks
again. Not kept, and why: setup's reset plan is a build's own setting, and
install keeps every SHA-256 it has had (`install::RESET_PLAN`);
pai-policy's `--log-dir` is written and never read back; the output caps
are on in the product (`PAI_OUTPUT_CAPS` in the `pai-actions`,
`pai-skills` and `pai-voice` units), and their fixture is still owed. The other parts follow,
by harm.

**Published Controls single-implementation replay check** (#2809): the
Controls `release_pair` target selects pinned 6408/6498
`calibrate-touch --replay` writers and opposite `replay --touch` readers,
both directions and back to the original reader. Both releases contain the
same Controls bytes, so this is not a distinct-implementation compatibility
check. Native ARM64 run 40075828326 passed both cases on `27b3695f0`, and
independent reads passed; later documentation-only heads retain that result
as historical evidence alongside their own current CI.
This qualifies only synthetic calibration/pins files, not physical touch,
real acquisition latency or whole-lamp update/rollback. The ordinary current
CLI test checks the fixture only; the two ignored cases are the actual pair.
[Scope and execution record](verification/controls-release-pair-20261024/README.md).

**Published routine-state readers** (#2809): the manual Skills `release_pair`
target covers daily claims and on/off preferences with the actual pinned 6408
and 6498 ARM64 executables, both directions and back to the original reader.
Private synthetic peers supply the triggers and helper requests. The
[scope and execution record](verification/routine-state-release-pair-20261024/README.md)
separates these four cases from ordinary-suite skips and from the still-open
rested-night, full-loader, installation and physical power-cut boundaries.

**Rested-night continuation** (#2809): two additional Skills cases keep one
unchanged synthetic skill through 6408 → 6498 → 6408 and the reverse. They
require the actual released writer's matched rest admission and persisted
night, the replacement reader's single morning stretch at a private fake
Body socket, and the original reader's suppression of the spent morning.
Fresh owner probes distinguish persisted history from resumed active rest.
Fixed local offsets map consecutive dates; no physical night is elapsed and
no timezone migration is qualified. The separate
[rested-state plan and gate record](verification/rested-state-release-pair-20261024/README.md)
records dedicated native six-case passes on its separate earlier heads;
the combined eight-case composition requires its own execution. Ordinary
suite skips establish no released-process result.

**Published local-package readers** (#2809): two additional ignored Skills
`release_pair` cases use actual 6408/6498 `pack`, `install` and `list` commands
in both directions. They check synthetic versioned installable folders,
disabled inventory/tool reservation, selected strict refusals and preservation
of the existing files after a refused replacement. The
[package scope and execution record](verification/package-state-release-pair-20261024/README.md)
records the earlier separate six-case pass and requires new evidence for
the combined eight-case composition. Inspecting the installer's
`.package.json` output does not execute Cloud's provenance reader; this slice
also excludes Store trust, the full product catalog, updater restoration and
physical output.

What follows is the audit for #1680 at `647f1ee63`, read from the code
(paths relative to `os/`). The tasks, schedule, eyes and cloud rows
were also checked with temporary tests, since removed. "Unread" marks what
wasn't traced to the end.

**Risk:** **high**, a record one version ahead stops the part from
starting (it exits, and systemd gives up after its restarts) or wedges it;
**medium**, it silently drops or resets data, or a feature stays dead with
the data kept; **low**, it's set aside or skipped with a journal line, or
the file is never read back.

"Field" and "variant" say whether an unknown field
(`#[serde(deny_unknown_fields)]`) or an unknown enum value (no
`#[serde(other)]` or fallback) is refused.

### High

| Part | Store, path | Format | Version | Field | Variant | At start, on a record it can't read |
|---|---|---|---|---|---|---|
| controls | `/etc/pai/controls/controls.json`, `controls-pins.json` (update's settings write them, `install.rs:339`) | JSON | none | **read**, named once by path (`controls/src/forward.rs`, #1680). A key-like field, or one about privacy (`privacy`, `slide`, `mute`) or the reset (`reset`), is refused by name, whatever its value; the `privacy` section stays strict. The legacy reader's own pins file, kept beside its binary, stays strict at its top | refused: a bad known value (a new `pull`, a strip `mode`) | starts, with one journal line naming the fields. A file that doesn't parse, a bad known value, or an unknown privacy, reset or key field still refuses to start, told by serde's category, line and column only. Apply also restores the files with the build on going back (`update/src/apply.rs:14-20`); a person's own edit is kept and not restored |
| body | poses `pai-body-measure` writes once, `/etc/pai/body/lamp.env` (`BODY_POSES`, passed as arguments) | env | none | **refused, on purpose: a safety rule, not an oversight.** An option from `BODY_POSES` this build does not read stops the body, and the journal names it and says the body stays still until the lamp is updated (`pai-body.rs` `parse_with`) | an unknown on/off value refused | **refuses to start** (`StartLimitBurst=3`). The one store where "never stop the part" gives way to "never move unsure": a pose option a newer measure adds may be a bound the arm needs, as `--pitch-window` once was, and a rolled-back body that dropped it would move outside it (the first builder on #2071, 20 Oct 06:28). Tests: `pai-body.rs` `a_newer_poses_files_option_still_stops_the_body`, `every_option_the_usage_names_is_known` |

### Medium

| Part | Store, path | Format | Version | Field | Variant | At start, on a record it can't read |
|---|---|---|---|---|---|---|
| tasks, schedule | the newer build's optional fields | JSON | — | read and dropped | — | tasks rewrites its state as it opens, so they go at once; schedule at its next save (`schedule/src/engine.rs:409`). As designed in #1505, but the data is lost on a roll forward |
| schedule (run by the voice) | reminder delivery ledger, `/var/lib/pai/voice/schedule-delivery/schedule.sqlite3` | SQLite + JSON | `user_version` 1; `schema` 1, higher **set aside** (`schedule/src/delivery.rs:562-605`) | top level read (`delivery.rs:397`); nested types refused (`delivery.rs:45-185`) | refused (`delivery.rs:128,164`) | a nested field or a new value without a bump, or a higher `user_version`: the reminder child exits, the voice logs "Schedule consumer failed" and runs on (`voice/src/reminders.rs:319-326`). Reminders stay unsaid on every restart; the data is kept |
| memory | old journal and kept files, imported once, `/var/lib/pai-memory/<person>/journal-*.jsonl`, `kept.jsonl` | JSONL | none | read, dropped (`Exchange`, `Kept` take no `deny_unknown_fields`) | — | a line that doesn't read is only counted, then the file is deleted (`days.rs:228-295`, `308-324`): **dropped**. Not changed by #1680: an older build's files, not a newer one's, and a line that doesn't read is a cut or broken one; keeping it would keep a journal past `keep_days` and past a forget |
| memory | a tidy job's input and result (`jobs` table) | JSON in TEXT | none | refused (`tidy.rs:52-93`; `#[should_panic]` test `tidy.rs:395`) | refused (`Category`, `tidy.rs:44`) | not at start: that tidy fails "stored tidy input is invalid" (`days.rs:976`, `1127`, `1147`). The job clears a day after it was prepared, as every job does: `maintain` runs at start and before every request (`days.rs:344-347`, `days_protocol.rs:245`); until then it counts toward the 8 pending (`MAX_PENDING`) |
| eyes | forgets waiting, `/var/lib/pai-eyes/set-aside/forgets-pending` | JSON | none | read | n/a | set aside as `forgets-pending.unreadable-<unix s>` with a line, never counted as records, and forgetting goes on; merged back at a start once it can be read (`who.rs` `pending`, #1680) |
| skills | skills the person turned off, `/var/lib/pai-skills-state/off` (cloud reads it too, `cloud/src/skills.rs:81`) | text lines | none | n/a | n/a | a line that isn't a plain name is skipped with no line (`skills/src/lib.rs:3158-3170`) and gone at the next rewrite (`lib.rs:3178-3190`) |
| cloud | login a ping rotated, `/var/lib/pai-cloud/rotated.json` | JSON | none | read (`cloud/src/account.rs:14`) | n/a | unreadable falls back to setup's account silently (`main.rs:124-128`); the next rotation overwrites it whole |
| records | voice sessions, `/var/lib/pai/voice/sessions` | folders | n/a | an extra file in a session is refused (`records/src/store.rs:22-28`, `394-396`) | n/a | that session is kept and reported and the run exits 1 (`run.rs:253-261`); a newer voice's sessions are never pruned |
| eyes | faces from photos, `<people>.from-photos` (whenever the eyes remember faces since #10152; before, only with `--photo-dir`, in the product unit since 9 Nov, #5750) | JSON | `version` 1; any other **deletes the file** (`eyes/src/photo.rs:136-150`) | read | n/a | dropped with a line. On in the product |
| voice | person's light, `/var/lib/pai/light/person.json` (`PAI_LIGHT_KEEP`, on in the product since #8634; read by the ring and by sleep, `ring_asleep.rs`) | JSON | none | read (`msgs/src/lib.rs:597`) | an unknown colour filtered (`ring_light.rs:170-175`) | dropped silently, overwritten at the next change. On |
| voice | made skills index, `/var/lib/pai/voice/made-skills/made.json` (`PAI_MAKE_SKILL`, on in the product since fourteen-P15) | JSON | none | `Value` | n/a | unreadable reads as `[]` (`made_skill.rs:510-515`) and is overwritten (`547-575`). On |
| tasks | mark of machine-written targets, `targets.json.from-machines` (only `--targets-from-machines`, on in the product unit since 3 Nov) | text | none | n/a | n/a | may overwrite a newer build's targets file whose hash is marked (`runtime.rs:1186-1220`) |

### Low

| Part | Store, path | Format | Version | Field | Variant | At start, on a record it can't read |
|---|---|---|---|---|---|---|
| memory | memory across days, `/var/lib/pai-memory/memory-days.sqlite3` | SQLite | `user_version` 1; higher is **set aside** whole as `memory-days.sqlite3.newer-db<version>-<s>` (its sidecars too, if any outlived the close), never changed, with a journal line naming only the file, and the part starts with an empty store (`memory/src/days.rs:173-180`, `1266-1289`); health warns with `set_aside` on every start while the file is there (`days.rs:1331-1352`, `application.rs:199`, `health.rs`; #1680). Read before any setting is applied, so `journal_mode` never rewrites it. No code reads it back yet: a roll forward opens `memory-days.sqlite3`; whichever build brings `user_version` 2 reads `newer-db2-*` back | columns read by name; `CREATE … IF NOT EXISTS` | n/a | the part starts and serves. Side tables added since keep `user_version` 1 (`follow_ups`, `event_days`, `follow_up_offers`, and #2849's `speakers`, who said a room line, `days.sql`): a store made before one gets it on open, an older build passes it over, and that build's forgets and expiry still take a row with its entry by the foreign key (`tests/it/days_speakers.rs`). After a rollback, that build's `adopt` (the room's early words following a known face) keeps a `speakers` row on a line that is then someone's own: harmless, since `forget_said` reads only the room's lines and the row goes with its entry. The kept file's records are not read or searched here. Every forget (`forget`, `forget_last`, `forget_all`) removes every set-aside file whole, sidecars too, and health's warning clears; so does the usual pass once the file's `<s>` stamp is `keep_days` old (`days.rs:349-353`) (`days.rs:605-609`, `646`, `686`, `690-697`, `1294-1328`, `server.rs:262`; #2067); the 5 s reset wipes the whole folder (`setup/fixtures/reset-plan-product.json:5`) |
| memory | `category` of an entry | SQLite text | — | — | an unknown one reads as no category (`category_from`, `days.rs:1421-1431`): kept as stored, never read as another, given to a tidy as a previous observation, chosen as one, or superseded (`days.rs:1025`, `1067`; #1680) | the entry is kept and read; in a session note it is a plain fact |
| schedule | the store's container, `/var/lib/pai-schedule/store/schedule.sqlite3` | SQLite | `user_version` 1; higher is **set aside** whole as `schedule.sqlite3.newer-db<version>-<s>`, never deleted, with a journal line, and the part starts with an empty store; read from the file's header before any SQLite connection, so a newer build's WAL database, or one with `-wal`/`-shm` beside it, is set aside with its sidecars, not refused, and a start after a crash between the sidecars' renames and the database's keeps the database under their `<s>` (`orphan_stamp`), but only when the database's mtime is no later than those sidecars' ctime and none of its own sidecars would land on a name already there; otherwise it takes a new stamp (`schedule/src/store.rs:172-287`, `454-463`); health says it (`set_aside`) until the file is gone (#1680) | n/a | n/a | the kept file's reminders are not sounded by this build. `user_version` 0 with tables, or a schema it doesn't expect at 1, still refuses to start (corruption, not a newer build) |
| schedule | reminders and timers in the same file | JSON | `schema` 1; higher is **set aside** as `schedule.sqlite3.newer-…`, its identity kept | read | a reminder with a value it doesn't know (e.g. a repeat `kind: "monthly"`), a field twice, a zone its tzdb doesn't know, or newer tzdb rules for one it knows (an offset that doesn't match, e.g. a daily 07:00 Asia/Ho_Chi_Minh stored at +08:00), at the same schema, is **unread**: skipped with a journal line naming only its id, kept in the store byte for byte and written back in id order, so the build that wrote it finds it again; counted on health (`unread`, a warning) and toward `MAX_ITEMS` (`engine/stored.rs:30-97`, `time.rs` `zone_rules_differ`, `engine.rs:153-185`; #1680) | the part starts and serves. An unread reminder is never sounded, snoozed or acknowledged here. A new stored value still needs a `schema` bump, now pinned by a test (`a_new_stored_value_comes_with_a_schema_bump`). The receipt alone is dropped with a line |
| schedule | the zone setup and install write, `/etc/pai/zone.env` (`PAI_ZONE`) | env | none | n/a | a zone this build's tzdb doesn't know | falls back to the system's zone when it names one it knows; setup links `/etc/localtime` to the same name, so in practice to the fixed offset `PAI_UTC_OFFSET_MINUTES` from the same file (`Etc/GMT+3` for -180): 07:00 rings at 07:00 at the lamp, an hour off at most across summer time. With no whole-hour offset stored, `Etc/UTC`, and a new reminder at a clock time with no zone of its own is refused (`bad_time`, with the reason), while one in minutes from now is set (`engine.rs:437-480`, `895-906`, `1017-1027`). A journal line and a health warning (`zone_asked`, `zone`; #1680) say it. Reminders a newer build set in that zone are unread here and stay silent, one-offs too, though their `unix_ms` is stored (row above) |
| tasks | the store's container, `/var/lib/pai-tasks/store/tasks.sqlite3` | SQLite | `user_version` 1; higher is **set aside** whole as `tasks.sqlite3.newer-db<version>-<s>`, never deleted, with a journal line, and the part starts with an empty store (`tasks/src/store.rs:418-452`, `203-291`); health says it (`set_aside`) until the file is gone (#1680). `user_version` is read from the file's header first, with no SQLite connection (`store.rs:180-195`), so a newer database in WAL mode, or with `-wal`/`-shm` beside it, is set aside with its sidecars (renamed `<kept>-wal`, …) byte for byte, not refused; the sidecars go first, and a start after a crash between those renames and the database's keeps the database under its sidecars' `<s>` (`orphan_stamp`), so they stay paired, but only when the database's mtime is no later than those sidecars' ctime and none of its own sidecars would land on a name already there; a stale leftover from an older crash, or a complete earlier set-aside, gets a new stamp; a version bumped only in a `-wal` not yet checkpointed isn't seen and is refused, as a version-1 WAL database is. Every set-aside file is kept: a lamp that flips versions keeps one per flip, each up to 32 MiB, health names only the newest, and nothing in this build removes them. The schema has one version and no additive history, so nothing higher is read in place | an extra table, index or trigger at version 1 is refused (`store.rs:300-318`) | n/a | the kept file's tasks are not run, watched, told or closed by this build; their harnesses are left as they are. `user_version` 0 with tables, or a schema it doesn't expect at 1, still refuses to start (corruption, not a newer build) |
| tasks | task state in the same file (`state.snapshot`) | JSON | `schema` 2 (oldest 1); higher is **set aside** as `tasks.sqlite3.newer-<schema>-<s>`, with a journal and health line | read on `State`, `Task`, `Dispatch` (#1512); a field on `Target`, `Launch`, `Observation` without a bump makes that task unread (below) | a task with a value it doesn't know (e.g. `dispatch.state: "later"`) at the same schema is **unread**: skipped with a journal line naming only its id, kept in the store byte for byte and written back in id order, so the build that wrote it finds it again; counted on health (`unread`, a warning) and toward `MAX_TASKS` (`engine.rs:441-482`, `380-413`; #1680) | the part starts and serves. An unread task is left alone, mid-run or not: never invalidated, launched, watched, told or closed here. A new stored value still needs a `schema` bump, now pinned by a test (`a_new_stored_value_comes_with_a_schema_bump`) |
| tasks | targets, `/var/lib/pai-tasks/targets.json` | JSON | `version` 1 | refused, read as "newer" | refused, read as "newer" (`runtime.rs:255-279`) | runs with hand-overs off, journal and health say so (`main.rs:132-150`) |
| tasks | computer names, `targets.names.json` (only `--set-up-later`) | JSON | `version` 1 | refused (`runtime.rs:992`) | n/a | no names, one line (`runtime.rs:1275-1283`) |
| eyes | known faces, `/var/lib/pai-eyes/people.json` | JSON | `version` 1; higher sets the whole file aside in `set-aside/` (`eyes/src/who.rs:426-437`, `1153-1168`) | read, dropped on save (`who.rs:295`, `309`) | n/a | a person it can't read is set aside alone, one count-only line (`who.rs:441-478`). Nothing reads `set-aside/` back, so a version 2 leaves the lamp knowing nobody |
| eyes | its own set-aside records, `set-aside/people-*.json` | JSON | — | `Value` | n/a | not loaded; counted on health (`who.rs:1222-1228`) |
| skills | installed skills, `/var/lib/pai/skills/<name>/` (`skill.toml`, `SKILL.md`) | TOML + Markdown | the skill's own semver only | refused (`skills/src/lib.rs:125`, ~20 nested types) | refused (`lib.rs:663-664`) | that skill is "not loaded: …" and the rest load (`main.rs:687-690`, `lib.rs:2828-2836`). Its functions are gone, core skills included |
| voice | Live provider settings (install writes them), `/etc/pai/voice/provider.json` | JSON | none | read past, named once in the journal: `pai-voice: <file>: fields this build does not read, ignored: …` (`voice/src/config.rs:70`, `90`, #1680); a field named as a key's (`*_key`, `token`, `*_secret`, `*_password`) is refused by name, since the file never holds a key (`config.rs:80`) | refused: a known field's bad value is a broken config, not a newer one (`Authentication`, `ReconnectContext`, `SilentResponse`, `config.rs:120-153`) | a file that doesn't read, or a known field with a bad value, still **refuses to start**: the voice can't run without it. The line names the file and serde's reason (`config.rs:226`) |
| voice | second route's settings, `/etc/pai/voice/second.json` | JSON | none | read past and named, as `provider.json` (`second_config.rs:79`, `319`; line `pai-voice second: …`), a key's field refused by name | `tts_provider` is a string checked against a list (`second_config.rs:338-347`), still refused | as `provider.json`: unreadable or a bad known value refuses to start, naming the file (`second_config.rs:310-336`) |
| voice | conversation thread, `/run/pai-voice/thread.json` (kept across a restart) | JSON | none | refused (`thread.rs:153`) | n/a | set aside as `.unreadable-<ms>` with a line (`thread.rs:368-372`, `917-940`) |
| voice | news told, tasks typed, `/var/lib/pai/voice/tasks-told`, `tasks-typed` | text lines | none | n/a | n/a | read as empty, no line (`task_news.rs:419-423`): news may be told again |
| voice | room sounds yes, `/var/lib/pai/consent/room-sounds.json` (`PAI_ONBOARDING`, no-slide lamps only) | JSON | `version` 1, ignored | ignored | only `"yes"` is yes | pai-ears reads anything else, or no file, as no; the voice removes it at start when its progress holds no yes, unless it is the owner's yes from the app (`"by":"app"`, #5500) given after the step's last redo and any later "no"; never writes it back (`onboarding/storage.rs`). `by` is read by the voice only; a build before it reads an app yes as its own and removes it at start when no `done` is behind it |
| voice | onboarding progress, `/var/lib/pai/voice/onboarding/progress.json` | JSON | none | ignored | a step name this build doesn't know is read past and kept, the walk goes on with the steps it knows (#2110); an outcome it doesn't know is refused | an unreadable file stops the walk with `onboarding_storage_failed` (`onboarding.rs`, `Progress::check`) |
| voice | relay key `/etc/pai/voice/credential`; person's name `/etc/pai/person/name` | text | n/a | n/a | n/a | key read raw (`config.rs:400`); an unfit name is no name, with a line (`person.rs`) |
| voice | sessions and first output, `/var/lib/pai/voice/sessions/…`, `first-output/*.jsonl` | JSONL | first output `schema` 1 | — | — | written only, never read back at start |
| cloud | setup's account, `/etc/pai/setup/backend.json` | JSON | none | read (`account.rs:14`, all `serde(default)`) | n/a | an extra field reads. A changed type or bad JSON refuses to start, exit 2 (`main.rs:120-123`) |
| cloud | the person's own reports choice, `/var/lib/pai-cloud/reports.json` (#2052) | JSON | none; the fields `share`, `at`, `by`, `held` | **read as off**, whatever `share` says, and kept for a roll forward, with a line (`cloud/src/reports.rs:774-814`). A no given over it is not taken for one already given: written, the queue deleted, `stopped` sent (`reports.rs:1163`) | an unknown `by`, or a `held` that isn't a boolean: read as off the same way | unreadable (garbage, cut short, no boolean `share`, can't be opened) **reads as off, never falls through to setup's yes**, and at start is set aside whole as `reports.json.unread-<s>`, an off written in its place, with a line (`reports.rs:1094-1126`). A newer record with a `share` that isn't a boolean is one of these: set aside and replaced by an off, not kept in place, which fails safe |
| cloud | setup's reports answer, `/etc/pai/setup/reports.json` | JSON | `asked`; above 1 reads as "no", said by nothing (a re-ask, as designed) | **read as off** with a line, left there (#2052, `reports.rs:815-854`) | n/a | unreadable reads as off with a line; left where it is, since it is root's and `pai-cloud` can't write `/etc` |
| setup | its reports answer, `/etc/pai/setup/reports.json` | JSON | `asked` 1 (`setup/src/serve.rs:592`) | n/a | n/a | written whole by `reports_record` (`serve.rs:595-615`, `694-700`), never read back by setup |
| cloud | queue state, `/var/lib/pai-cloud/reports/state.json` | JSON | none | read, dropped at the next save; a missing field is its default (`serde(default)`, `reports.rs:911`) | n/a | unreadable is set aside whole as `state.json.unread-<s>` with a line (`reports.rs:1130-1156`); the next `seq` goes past every report still on flash (`reports.rs:1052`). Lost with the queue empty, `seq` starts again at 1: harmless, since the backend drops a duplicate by `(device, seq, sent_at)` |
| cloud | queued reports, `/var/lib/pai-cloud/reports/<seq>.json` | JSON | `schema` `lamp-report/1`; a higher one is **kept where it is and not sent**, with a line (`reports.rs:945-993`) | read, and sent as is | a `kind` other than `crash` or `stopped`: kept and not sent, as a newer schema | unreadable (garbage, cut short, over 4 KiB, no `sent_at`) is set aside whole as `<seq>.json.unread-<s>`, never sent, with a line; the rest are read. A no deletes the kept newer ones too (`reports.rs:1280`) |
| cloud | exit notes, `/run/pai-exits/<unit>@<at_us>.json` (root's, 0644) | JSON | none | read | a new `result` sends no crash | unreadable is skipped with one line and left whole: `pai-cloud` can't write the folder, and `/run` goes at the next boot; `write_whole`'s `.tmp` is no longer read (`reports.rs:1457-1508`) |
| setup | serve config (only `lamp-update install --setup on` writes it, `update/src/install.rs:375-384`), `/etc/pai/setup/serve.json` | JSON | none | read, dropped with a line (`setup/src/serve.rs`, `read`) | n/a | an extra field is dropped and named in the journal; a bad known value or bad JSON still refuses to start, exit 2. Not in update's settings list, so a put-back never restores it |
| setup | reset plan, `/etc/pai/setup/reset-plan.json` | JSON | none | **refused**, except `keep_back`, whose every entry is dropped with a line and its path wiped (`setup/src/reset.rs`, `read`) | a `wipe` entry that isn't a plain path's text **refuses the reset**; a newer plan's extra plain path is wiped (still checked against `PROTECTED`) | all or nothing: a refused plan journals nothing, keeps the marker and wipes nothing; `watch-reset` keeps watching and tells the person who holds the button "Nothing was wiped. Update me, then reset again." (say service, network only), the other commands exit 2. A bad known value or bad JSON is refused as before. Written over by the build's at each install and each round that carries `reset_plan` (#806), the old one kept in the records first; a put-back restores it |
| setup | done marker `/var/lib/pai-setup/done`; reset journal `reset.json` | file / JSON | `version` written, never read | n/a | n/a | existence only (`serve.rs:702-703`, `reset.rs:333`) |
| update | lamp-update's own switch, `/var/lib/lampos-update/self.json` | JSON | `version` 1, never checked | read, dropped (a guard test) | n/a | fixed for #1680: one it can't parse is a switch that **failed**, never one confirmed. When the link moved after the file was written and `update/` holds exactly one other build, the new build is refused, then the link goes back, then the file is set aside (`update/src/own.rs`, `known_builds`, `settle`); a cut between steps never turns it around, since a start that finds the other build refused takes the put-back as done and only sets the file aside. This is done by the updater that runs, which then execs the old one, or by `lamp-update-back` on its usual gate, the deadline counted from the file's mtime. When the builds aren't known it's renamed `self.json.corrupt-<ms>` with a `log.jsonl` line and the link left, by `serve` only after the dry round a confirm needs. A round refuses while it waits. A file the disk won't give (not bad JSON) is never settled: that round is refused with a line (`self-unread`) and the next one reads it again. Only a `lamp-update-back` installed from this build on does its part |
| update | `/var/lib/lampos-update/state.json` | JSON | none | **kept**: fields a later build wrote survive a save (`State::later`, `records.rs`) | n/a | read when a round acts. Unparseable is set aside as `state.json.corrupt-<ms>` with a line. `peek_state` (dry rounds) still falls back to empty silently |
| update | `/var/lib/lampos-update/journal.json`, a switch under way | JSON | none | read, dropped (`records.rs`) | n/a | fixed for #1680: one it can't parse is set aside as `journal.json.corrupt-<ms>` with a line (`round.rs`, `acting`), and the round goes on from the units as they are. What it drops is a half-done switch's put-back: units, links, models, settings and skill files stay as the cut switch left them, the next round finishes that switch, and if that fails its put-back returns to the mixed state, not to the build before. Still better than every round failing for good. A newer field about what to put back is still not put back |
| update | `self-refused`, `previous/`, `log.jsonl`, `harness-at-boot` in `/var/lib/lampos-update/` | text / JSONL | none | n/a | n/a | bad lines skipped (`own.rs:109`, `records.rs:375`); `log.jsonl` read back only for its last round's end, when lamp-update starts (`records.rs`'s `last_round`) |
| update | apply's `request.json`, `back.json`, `done.json` in `/var/lib/lampos-update/apply/` | JSON | `version`, never checked (`apply.rs:79`, `112`) | read, dropped | `Op` refused (`apply.rs:68`) | refused when used: that apply or back fails and writes nothing (`apply.rs:370`, `623`, `297`) |
| policy | decision and judge logs, `/var/lib/pai-policy/<kind>-<date>.jsonl` | JSONL | none | never parsed by the daemon (`record.rs:136-145`) | n/a | only the last byte is read, to end a cut line |
| policy | judge key, `/etc/pai/policy/jev.key` | one token | n/a | n/a | n/a | refuses to start on anything but one token (`decide.rs:997-1014`); a token can't gain a field |
| selftest | reports, `/var/lib/pai-selftest/` | JSON + text | none | — | — | written only; pruned by name (`selftest/src/report.rs:40-55`) |
| records | retention config (install writes it), `/etc/pai/records.json` | JSON | `schema_version` 1; higher is told apart first (`records/src/config.rs`, `read`, #1680): `check` prunes nothing, writes no result, says so in one line and succeeds; the reporter says "records: a newer schema, cleanup paused" at warn in pai-health | **read**, named once a run by path (`records/src/forward.rs`); a key-like field refused by name | refused (`Kind`): an unknown kind never becomes a path | runs as before, with one line naming the fields. A file that doesn't parse or a bad known value still fails the run, told by serde's category, line and column only |
| records | last cleanup report, `/run/pai-records/last.json` | JSON | `schema_version`; higher is **set aside** as `.newer-N-T` (`json_file.rs`) | read, dropped (`lib.rs`, `RunReport`) | at schema 1 a plain new `mode` (lowercase and `_`, every other field this build's) is **set aside** as `.newer-mode-T` and the cleanup runs (#1680); any other mode is refused | a malformed one, or a new mode beside a field that doesn't read, is still "not a recognized cleanup result" and left in place. tmpfs, so a boot clears it |
| near-call | the near call's bar, `/var/lib/pai/voice/near-call.json` | JSON | none | read (`near-call/src/lib.rs:189`) | n/a | unreadable is the default bar, no line, file kept (`lib.rs:246`) |
| keeper, bus | `keeper.json`; kept logs `logs.*.jsonl` | JSON / JSONL | none | read | n/a | not ready by default (`keeper/src/package.rs:259`); logs only listed by name |
| settings | snapshot, `--dir/settings.json` | JSON | `version` must be 1 | refused (`settings/src/engine.rs:47,57`) | refused | refuses to start (`main.rs:156`; `#[should_panic]` test `engine.rs:331`). No unit runs pai-settings |
| station | a run's record, `--out/<run>.json` | JSON | `format` 1 | refused | refused | only as `--retest-of`, which refuses that run (`station/src/main.rs:117`). A bench tool, not on the lamp |
| expression | `/etc/pai/expression/expression.json` (update's settings, `install.rs:335`) | JSON | `version` must be 1; another is refused | **read**, named once in the journal by path (`catalogue.rs`, `Catalogue::from_json_naming`; `main.rs`, #1680) | refused (`Trigger`, `catalogue.rs:13`) | a newer catalogue's unknown fields, at any depth, are read past and named ("fields this build does not read, ignored: …"); a bad known value, a new trigger or another `version` still refuses to start. Tests: `crates/expression/tests/it/forward.rs` |

No store: health, mood, air, name (it reads only its models), actions,
turn-end, observer, ears, camera, audio, ring, environment, lean,
turn-owner, voice-processes, gemini, msgs, same-voice, local-time, ipc.
surround has stores but no lamp runs it (`deploy/product/README.md:41`);
its forward-read tests are written and expected to fail. sound-fixtures
and voice-eval are for the Mac only.

### Fix order

One PR per crate onto `main`, each with a test that loads the next
release's record and fails without the change, as pai-tasks' fixture
test does (#1512):

1. **voice**: `provider.json` and `second.json` read past an unknown field
   and value; a file it can't read at all is the only refusal. Done for
   fields (#1680); a new value of a known field is still refused, since
   these are settings and running on a broken one is worse. Then the
   delivery consumer's child (with schedule, below).
2. **setup**: `serve.json` and `reset-plan.json` read one release
   forward (`el/stores-setup`, the rule agreed on #2060). A next build
   names anything to wipe as a plain path in `wipe`, which this build
   wipes, and anything to keep back only in `keep_back`, whose entries
   this build drops (wiping more). A new `wipe` kind or any other new
   field refuses the reset whole, with nothing wiped.
5. **memory**: a higher `user_version` sets the database aside and starts
   a new one, with a line and a health warning; an unknown category is
   kept, not read as `Thread` (both done, #1680). Old journal lines that
   don't read stay dropped: they are an older build's (the row above).
6. **update** (done): `self.json` it can't read is a failed switch, put
   back when both builds are known, else set aside, and the rounds go on;
   `journal.json` is set aside with a line; `state.json` keeps a later
   build's fields.
7. **controls**, **expression** (#2065), **records**: read their files
   one release forward (one PR each). **body** stays strict (#2071): its
   poses are a safety exception.
8. The medium rows after: **cloud** (reports deleted and `state.json`
   reset silently; done in #2077, with the choice read as off
   when it can't be read), **eyes** (`forgets-pending`: done, set aside
   with a line), **skills** (`off`). The eyes' `.from-photos` stays as it
   is: a file it can't read, a later version's included, is deleted on
   purpose, since unconfirmed prints out of the 30 days' reach are no
   one's to keep (the reviewer on #1968).

## Most likely wrong on a lamp

- **That a minute of health says enough to put back a bad voice.** A voice
  that crashes, is restarted by systemd, or says it is in error on
  `diagnostics` is caught. A voice that runs, says it is well and hears
  nothing, mishears, or answers badly is not: the voice's own report says
  only whether it can reach the speech service. A part whose unit is
  `Type=exec` (all of lamp-4ace's) is "running" as soon as it has started;
  the body's start checks and the voice's first listening are not waited
  for. Until parts say ready (keeper.md), a first conversation after an
  update is the real check.
- **Unit files that change between builds.** Ordinary linked product services now use the signed `product` carrier above; pinned and exact lamp-specific services are carried from
  `deploy/<lamp>/` of the build, which the first builder keeps by hand, and
  LAMP.md and the units there already disagree (LAMP.md says voice
  `d628ed1d`; `pai-voice.service` names `c8ccd3dd...`). The build is
  written into a carried unit, so a stale build there does no harm; a stale
  option or `Environment=` line does. A drop-in (`pai-voice.service.d/`)
  is not read and still overrides. Restart ordering reads these managed
  base service files, not systemd's effective graph: unit aliases and
  symlinked unit files are not resolved, and `.socket` units and external
  services are not graph nodes or directly restarted. The parser recognizes
  `Sockets=` as an ordering declaration, but the current managed inventory
  contains only services. The product Eyes and Skills units declare `After=` Voice;
  their order follows those files too. A unit the build carries for a part
  not installed is not added, and a part's new unit is never enabled:
  adding a part to a lamp stays the first builder's.
- **The disk holding two copies.** lamp-4ace's board said 14% free on
  2026-10-14 (health.md); the disk's size is not in the repository. The
  check counts every new file whole, and `/opt/pai/releases/` already
  holds every voice installed by hand, which lamp-update never removes.
- **The quiet moment.** It needs the voice on the bus (`PAI_BUS=on`, as on
  lamp-4ace). In an office the 45 s may come only at night. The check is
  made again right after the units are written and, after reading queued
  speech, at the voice's own restart boundary. Someone can still start a
  turn after the last check and before systemd stops the voice: it has no
  pause that closes it to new turns yet.
- **Switching parts from the updater's sandbox.** The 19 October
  parts trial ran `once` directly; the 20 October service trial switched
  only the updater. Neither shows a round that switches parts under the product
  updater unit's `ProtectSystem=strict` sandbox.
- **The body's restart folds the lamp** (body.md); at a quiet moment it
  may still be standing from the last conversation.

## Not shown

- A published release put back on failure, and an attended run with the
  body. These remain
  [#1812](https://github.com/autonomous-ai/physical-ai/issues/1812)'s acceptance
  checks. A published release fetched over the internet, checked with the
  stable key and switched at a quiet moment has run on real lamps: lamp-9adf
  8899 → 8999 → 9063, lamp-52e6 and lamp-0c89 (30 and 31 Oct), each
  keeping its parts after the watch. A 7071 lamp's climb to a build that
  asks `min_updater` 9 has run only on Tests' ARM64 rig, with 7071's own
  binary and unit line against the live stable feed (7071 → 9063 and →
  9136, #3689, 31 Oct), not on a real 7071 lamp. A lamp flashed with 7071
  and set up at home would run it first. The ten customer lamps updated
  past 7071 at the factory (the lead, #1711, 30 Oct). Publication is now active, but independent verification with the
  trusted public key and the attended acceptance run remain outstanding;
  the local trials do not complete them.
- Independent trust and device acceptance of the published release. Real
  CI publication itself has run: release `lampos-lamp-voice-6449`, source
  `be16c3327`, came from successful ARM64 build and publisher run
  [39973722029](https://github.com/autonomous-ai/physical-ai/actions/runs/39973722029).
  Matching downloaded bytes to its asset digest and manifest entry does not
  substitute for independent signature verification or an attended install.
- A power cut during a switch, on the lamp's storage: the journal is
  tested with the files a cut would leave, on the Mac.
- Models in the manifest (`LAMP_UPDATE_MODELS`, on in the product since 4
  Nov): tested on the Mac only (`tests/round.rs`). A download cut short
  starts again from nothing; it isn't resumed. Published builds now carry
  the product's pinned models (`deploy/product/models.json`); a lamp
  fetches them only where `LAMP_UPDATE_MODELS=on`, and with it off refuses
  a build whose pinned file it has, as install placed it, with another
  SHA-256 (`WaitsForModels`).
- The image's own files (`LAMP_UPDATE_IMAGE`): tested on the Mac only
  (`image.rs`, `apply.rs`, `tests/round.rs`), with lamp-update-apply called
  in the round's place of systemd and every command recorded, not run.
  From the review of #1945: an image path outside `IMAGE_FILES` (manifest
  check), listed twice, or whose text isn't its SHA-256 is refused; a
  signed build naming `/etc/sudoers.d/lamp` writes nothing; a hardware
  profile that can't be read fails no round, on or off; an older
  lamp-update-back doesn't get the voice restarted.
  `systemd-analyze verify`, `daemon-reload`, `udevadm control --reload`
  and the speaker unit's start haven't run on a lamp, nor the wider
  sandbox. No published build carries the image's files yet.
- Settings and tmpfiles (`LAMP_UPDATE_APPLY`): tested on the Mac only
  (`apply.rs`, `tests/round.rs`), with lamp-update-apply called in the
  round's place of systemd. On a real lamp, lamp-9adf's 8899 → 8999 round
  (30 Oct 23:39:26, product unit, `LAMP_UPDATE_APPLY=on`) ran
  `lamp-update-apply` inside its switch. It wrote the two settings that
  build changed (`/etc/tmpfiles.d/pai.conf` and the reset plan), kept
  the lamp's own `controls-pins.json` ("this lamp's own; the build's is not
  written"), and ended cleanly. Afterwards every other setting's SHA-256 was
  the build's (Fourteen, #3997, 31 Oct 07:31). The 9063 round after it wrote
  none, since 9063 changed none. Not read on a lamp: what
  `systemd-tmpfiles` did with the new `pai.conf`, and an attended
  settings check.
- Setup's reset plan (#806): tested on the Mac only (`tests/round.rs`,
  `tests/install.rs`): a lamp with the plan of 19 Oct or of 20 Oct 10:36
  (lamp-0c89's), updated by a round, ends with the build's and a backup.
  A round that changed the plan has run on a lamp: lamp-9adf's 8899 → 8999
  wrote `/etc/pai/setup/reset-plan.json` (`cf1adcb3…` to `c0984e92…`, the
  build's) at its switch (above). Not shown: a reset run on a plan a round
  wrote.
- The keeper,
  `pai.target`, timers of no part, models and libraries a build does not carry,
  configuration under `/etc/pai` (but for `second.json`, above), and a
  part new to a lamp.
- Two parts of one build that must change together across a failed
  switch: everything changed is put back together, but a part that stores
  data in a new form (memory, schedule) before being put back is not
  undone.

### Released Cloud readers of installed package provenance

The [Cloud provenance release-pair record](verification/cloud-provenance-release-pair-20261024/README.md)
covers the `skills.list` consumer separately from package installation.
Actual released Skills writers and Cloud readers meet through installed
package metadata and a private MQTT peer, both directions. Fixed install
paths require a fresh network-disabled native container with private tmpfs;
no host lamp state or real account is used. The two explicit native cases
passed in official ARM64
[run 40070585559](https://github.com/autonomous-ai/physical-ai/actions/runs/40070585559)
on `2ad786f91`, with 14 matching child exits and verified container removal.
The linked qualification record retains the exact head, proof and limits.
Different Cloud payloads contain the same provenance parser; this is not
proof of distinct parser versions,
Store signature trust or physical update durability.

### Projection read inputs for a future frozen plan

Head-touch projection now has an internal text/lazy-directory input boundary.
Ordinary wrappers retain their existing filesystem behavior and evaluation
order; a test-only closed reader proves replay without filesystem fallback.
The [read-boundary contract](head-touch-inputs.md) records why drop-in absence,
membership, custom pins and conditional calibration remain dependencies. It
adds no actual collector, authentication, snapshot freshness or writer guard.

### Read-only bounded capture for head-pair policy (#3689)

A separate, unwired collector now supplies that policy with descriptor-anchored,
bounded text and directory observations. It retains regular bytes/metadata,
explicit missing-leaf/ancestor facts, bounded link chains, actual null-mask
metadata and complete directory membership. Evaluator output is returned only
after a fresh comparison; provider errors poison collection even if caught.
Closed replay has no filesystem fallback and offers explicit read-only
revalidation for a future immediately-before-write boundary. Ordinary wrappers,
policy and call order remain unchanged.

Stable trusted root ancestry/ownership, excluded writers, complete evaluation
and candidate/output binding remain caller responsibilities. No file writes,
authentication, admission, helper execution, bootstrap or restoration are added;
this is neither an atomic snapshot nor a whole-round/systemd configuration proof.
The [capture contract](head-touch-capture.md) records compatibility, conservative
collector-only bounds and unverified deployment coverage. The original
`5d866fd9c/992303fc8` full Mac attempt remains failed at **520/8/6 ignored**;
six fixture permission errors and two unchanged World failures are retained,
with the latter causes unestablished. The subsequent explicit-permission source
on `3c9838fea6` remains **530/1/6 ignored**: this Mac filesystem returned `EILSEQ`
while creating a raw-name fixture before the collector ran. The current
`1d97a2c6d0` source keeps portable exact-byte closed replay and real invalid-UTF8
content refusal everywhere, with physical raw-name capture/revalidation in an
explicit Linux subsection that native ARM64 CI must execute before Ready.
No whole test is ignored and production behavior is unchanged. The first
fixture-corrected full Mac gate on `0d1d1f2b94` passed **531/0/6 ignored**, all
52 required controls once, with formatting, strict Update Clippy, source/config
guards and actual/preserved executable hashes closed. The validation prose was
finalized afterward without changing Rust/test bytes; it adds no runtime credit.
Neither failed result is waived or diagnosed by the pass. Mac physical raw-name
capture remains unverified, native ARM64 must run the Linux subsection, and no
device/bootstrap/restore acceptance is claimed here.

### Bounded saved head inputs for restart replay (#3689)

The private [head-input codec](head-touch-codec.md) encodes captured facts and
decodes externally hash/size-bound bytes into a separate closed `HeadInputs`
provider. Decode and replay read no live files; explicit fresh revalidation
remains separate. Typed negative facts, null metadata, raw names/link targets,
witnesses and enumeration order are retained, as are exact accepted future
metadata bytes. Semantic versions, operations, kinds and duplicate known fields
refuse under streaming and whole-document bounds.

This remains unwired data preparation. It adds no storage or durability receipt,
authentication, path authority, executable plan, writer grant, helper refresh or
restore. Ordinary reader policy and native capture equality are unchanged;
current source/native evidence and physical acceptance remain separate.

### Cap projected pins output for the future saved plan (#3689)

A separate private [plan-output path](head-touch-plan-output.md) reuses the
ordinary head-pair evaluator with capped streaming pretty serialization.
New derived pins text is at most 1 MiB including its newline. An owned staged
step vector is returned only on success; serialization or late provider errors
return a fixed refusal and no partial vector. This is a bound on newly derived
output, not on parsing, preexisting text or a complete authenticated plan.

Ordinary callers retain their formatter, read order, diagnostics and bytes.
The new path is unwired and introduces no storage, path authority, writer grant,
helper refresh or restoration. Native/device acceptance remains separate.

### Raw ownership capture for a future writer guard

The unwired `writer_settings` adapter now associates each ordinary setting
with bounded descriptor-observed bytes and the shared existing ownership
decision, including omitted no-ops. It adds no live apply path, helper,
allowlist entry or grant. Its read-only revalidation checks the same bytes,
selected metadata, ancestor identities and explicit absences without
re-planning or enlarging the original byte budget. No mutation boundary is
wired. The [capture contract](writer-settings-capture.md)
separates this raw input from authentication, head-touch projection, effect
admission and independent recovery.

### Read-only agreement of saved Head and ordinary file observations (#3689)

The private [coherence check](head-preimage-coherence.md) compares exact logical
root spelling, each ordinary root identity, represented lexical directory
prefixes, overlapping regular bytes and typed absences. Captured directory
membership is checked where it represents the next ordinary component. Link
resolution and null/device overlap remain conservatively unsupported; unrelated
closed Head facts retain their semantics. No encoding, runtime caller, live
read, admission, writer grant or restoration effect is added. This agreement
is not authentication, freshness, exclusion or an atomic filesystem snapshot.

### Pure ordinary plan preparation (#3689)

The private [preparation API](ordinary-plan-preparation.md) now checks full
signed input/key/context and the independently selected product records against
saved preimages and closed Head facts. It retains every signed row and the
projector's separate order, including an appended PINS no-op becoming a write.
Only the unchanged writer identity and a narrow ordinary-settings shape are
accepted; units, models, image/reset/tmpfiles/skills effects remain refused.
The borrowed-context in-memory result is neither durable nor an apply grant.
There is no State/live-file reader, runtime caller, capability bump, privileged
writer, publication or restoration path.

### When the writer may be refreshed (#3689)

The refresh copies the running lamp-update to the writer's fixed path. That
copy, `lamp-update-back`, is also what puts an unconfirmed lamp-update back.
So it may be replaced only once lamp-update's own switch is settled.
`writer_ready::ready` says yes only when no `self.json` is in the records (one
that can't be read counts as not settled), `update/current` names a build (a
bare 64-hex name, not a path), and that build's `lamp-update` is a regular
file holding exactly the bytes of the lamp-update that runs. A lamp-update
put back while still running, a build changed under its name, or a link to
anything else is refused, with why. It reads the records from the lock held
on them (`records::Lock`, which knows its folder), so a caller can't ask
without holding that lock, and no switch of lamp-update's own begins while
it is held. The refresh (next sections, "The settings writer refreshed")
asks it under the round's lock, held until the copy is placed.

### The writer's one-shot unit (#3689)

A round's sandbox may write `/etc/systemd/system` but not
`/usr/local/lib/pai`, where the fixed settings writer is. So the refresh
runs as a one-shot unit of its own, `lamp-update-writer.service`, whose text
is compiled into lamp-update (`writer_unit::TEXT`). The round writes it and
starts it, and systemd runs `/opt/lampOS/update/current/lamp-update
writer-refresh` as root under that unit's sandbox: `ProtectSystem=strict`,
writable only `/usr/local/lib/pai` and `/var/lib/lampos-update`, the update
key read-only, no network, 120 s. It has no `[Install]` and is never enabled.

`writer_unit::run` writes the text at `/etc/systemd/system/lamp-update-writer.service`
(mode 0644), only when it differs, then reloads systemd. A link at the name
(a masked unit is one) or anything but a regular file is refused and left as
it is. Before the start it reads systemd's own view of the unit (`Id`,
`LoadState`, `FragmentPath`, `DropInPaths`, `UnitFileState`). That view must
be the file written: loaded, from `/etc/systemd/system`, no drop-in, and
static or disabled. A drop-in, a fragment elsewhere, a masked, enabled,
runtime or generated unit, a missing or repeated property, or an unknown one
starts nothing. systemd is asked only for this one unit name, through two
methods of the `Systemd` trait. A systemd that lacks them refuses. A start
that runs past its bound ends only the waiting: systemd's job goes on, so
its result is read from what the command leaves, not from the start.

The recovery writer retains its original sandbox. On an installed lamp
it leaves the original SDK alone, including while a confirmed updater
waits for a product grant. Standalone images without a product target
retain the older writer operation (#7415).

When preparing a graph with Tasks, the migration job stages the embedded
Python SDK at `/usr/local/lib/pai/sdk-python` after stopping writers and
before switching the units. The previous SDK remains available for rollback.
The job checks that the parent directories are trusted and verifies the
installed files before continuing.

Before stopping services, the job rejects an occupied `sdk-python.new` or
`sdk-python.old` and any unexpected SDK contents. The receipt records
whether the SDK and its parent already existed. An exact match stays in
place. Otherwise the job writes the embedded files under `sdk-python.new`
and publishes the directory without replacing an existing name. Undo
checks the files against the embedded SDK, removes only the job’s files
and short writes, and removes newly created directories only when empty.
The same rule applies to `/usr/local/lib/pai/ns-bin` when installing the
Harness hook. Undo checks that directory before the shared SDK parent and
preserves existing directories and unrelated files.

After the switch, a round with a confirmed writer can request an SDK refresh.
The round checks the installed target, migration receipt and fence, then
checks the loaded `pai-sdk-refresh.service` for local overrides. Its
`lamp-update sdk-refresh` command requires the round lock held by another
process and a fresh request for these exact updater bytes. With
`ProtectSystem=strict` only the product helper directory and updater records
are writable. The round checks the files again after the service exits.

The unit has been checked by its tests' reading of the
text and a fake systemd, not by a real systemd: neither `systemd-analyze
verify` nor a start on Bookworm has run.

### Harness's one-shot unit (#5197, `LAMP_HARNESS_AT_ONBOARDING`, on by default on a product lamp)

The same pattern puts Harness on a lamp before its sign-in
(`docs/install.md`, "Harness before the sign-in"). After each `serve` round
that reached the channel, with the switch on (on a product lamp, with it
unset too: the build's `PRODUCT_DEFAULT`, on, #5229) and nothing at
`/usr/local/bin/harness`, the round writes `lamp-update-harness.service`
(`harness_install::TEXT`) beside the writer's, checks systemd's view of it
the same way (`writer_unit::loaded_as`), and starts it with `--no-block`:
the round never waits for Harness's download. Its sandbox differs:
`ProtectSystem=full` with `/usr/local/bin` writable, and since #5978
`/usr/local/lib/pai` when it is there (Hermes's wrapper and its
namespace script), since Harness's home may not exist yet under
`/var/lib`; network on; 3600 s since #5978 (1500 before). It runs
`lamp-update harness-install`, which also installs the pinned Hermes
after Harness, as `pai` (always on, the product owner's decision,
10 Nov; install.md, "Hermes on the lamp"); a round with Harness already
there starts the same unit for Hermes. Hermes's install starts in any
reached round, the first too (`hermes_schedule::window`, the lead's rule,
V2 15:44 on #5978), with no quiet stretch and no night window; only
never while the setup walk is under way on a lamp (a robot whose installed
profile names another id, such as Reachy Mini, is not held:
`walk::holds_agents`, #11537). While it runs, a thread of `serve`
freezes the unit (its own `cgroup.freeze`; `systemctl freeze` is refused for a oneshot still activating) as soon as the voice is not quiet,
thaws it once the voice has rested 5 s, stops it after 40 min frozen in all
(`interrupted`) and stops it at once when the voice's privacy lease is
lost (`privacy_lost`); both are tried in the next round. The unit
has `MemoryHigh=600M` and `CPUQuota=100%` too, so the voice keeps its privacy reading through the `products` stage (lamp-c0a4, 11 Nov: above 1.4 GB available all through). `check-units` compares it with its own text
as "the updater's", and a round never takes it for a part's unit. Its
record, `harness-install.json`, is said on `update/status` as `harness`.
The same unit moves a Harness older than the build's pin to it, when
Harness is not in use (a task worked on waits 6 h at most, #6656), and puts the older one back if the move fails
(#5957; `docs/install.md`, "A newer pin moves an older Harness"); the unit
runs Harness's part whenever a round's ask is there, also when started for
Hermes, so a move's record never stays `installing`, and a move answered
spends its ask (#6275). A moved Harness ends on the pin's own Node: the
move takes away the kept `current-node`, which Harness's installer would
otherwise reuse, so the installer takes the pinned runtime manifest's Node,
checked by its sha256 (#6302).

### A fixed copy, checked (#3689)

`fixed_copy::place` is the step that puts a copy of lamp-update at a fixed
root path, such as `/usr/local/lib/lampos/lamp-update-back`, which no round
can write. The settings writer's refresh needs it, whichever way that is
finished. It writes the new copy beside the fixed path (`.<name>.new`, mode
0755, synced) and runs it once with `writer-probe`, within 20 s, its process
group owned. Only when the copy answers with the SHA-256 of the bytes
written is it renamed over the fixed path and the folder synced. With a kept
path (`lamp-update-back.prev`, say), the copy it replaces is written there
first, with its mode. A kept file already there is used only when it holds
the same bytes as the fixed path: a different one may be the only good copy
left, so nothing is replaced.

A copy that doesn't answer, answers another SHA-256 or another protocol, or
fails, is removed, and the fixed path and kept path are left as they were.
The same bytes already at the fixed path, executable, are left and nothing
is run. A link or a folder at either path is refused before anything is
written, and so is a copy over 64 MiB. A cut at any step leaves the fixed
path whole, old or new. If writing the kept copy or the rename fails, the new
copy is removed too. A folder that can't be synced after the rename is
said in what `place` returns (`Replaced` with `synced: false`): the new
copy is in place, though a power cut could still bring the old one back,
and it is never read as "nothing replaced". The caller keeps other writers out of the folder while it
runs: the copy there is read once and renamed over without being read again.
On Linux `writer-probe` hashes `/proc/self/exe`, the running file itself, so
a file put at its path since it started can't answer for it.

The probe shows that the copy starts on this lamp and that its bytes are the
ones written. It does not show that its `back` or `apply` work: those are
proved by their own first use. `lamp-update writer-refresh` calls it ("The
settings writer refreshed", below). Its tests run real programs as copies:
one that answers as lamp-update does, one that answers another SHA-256, and
one that fails.

### Bounded saved ordinary plans (#3689)

The private [plan container](ordinary-plan-container.md) explicitly encodes a
successfully prepared result and reopens it against an externally protected
plan identity and the original expected context. Exact envelope/preimage/Head
bytes, all signed decisions and projected order remain separate and immutable.
Bounded framing and deterministic replay comparison refuse semantic changes;
accepted nonsemantic metadata stays in the original container bytes. This is
checked data without a State/live-file reader, durable publication, journal
admission, apply grant, executor or restoration.

### Original product facts for closed ordinary replay (#3689)

The private [present-only product projection](ordinary-product-context.md)
retains exact externally hash/size-bound original State bytes and streams only
installed/refused/selected recorded-writing facts for preparation. It preserves
unknown metadata and unselected paths for a later signed release. Missing or
corrupt input never invokes the ordinary loader's fallback. This deliberately
limited projection is not full State validation, authentication, live capture,
immutable publication, admission, execution or recovery acknowledgement.

### The settings writer refreshed (#3689)

A round that applies refreshes the fixed settings writer
(`/usr/local/lib/lampos/lamp-update-back`) from the lamp-update that runs,
before it looks at a build. So the build's settings are written by the
writer of the same build (`writer_swap`). It does so only when the writer is
another copy. A lamp with no writer at all, installed before #1680, is left
as it is: that copy is `install`'s to put there.

- **The round's side** (`writer_swap::ask`), under its records' lock: it asks
  `writer_ready::ready` (no switch of lamp-update's own waiting, and
  `update/current` names the build that runs). Then it writes
  `writer-refresh.request` in the records, naming that build's SHA-256, and
  starts the writer's one-shot unit (above) and waits for it.
- **The unit's side**, `lamp-update writer-refresh`, as root:
  - The round holds the lock, so the program can't take it. It acts only on
    a request naming its own bytes, written within the last 5 minutes.
  - Run by hand with no round at work, it takes the lock and asks `ready`
    itself.
  - Either way it places its own bytes with `fixed_copy::place`, the copy
    there kept as `lamp-update-back.prev`. It removes the request, and keeps
    what it did as `writer-refresh.done` (the build now there, the one
    before, whether the folder was synced).
- **What the round says:** the writer is now this build, or why it is not.
  A unit that can't run takes its request back and leaves the writer as it
  was. A dry round (`check`) and a round given none of its own bytes (every
  test but these) refresh nothing.

**Proved, or put back.** A new writer is proved by its own `back`. The
fallback's timer runs it every 2 minutes, and a `back` that ends well notes
its own bytes' SHA-256 and the time in the records (`writer-back.ok`). A
`back` that found the records' lock held (a round at work) ran no further
than its start, and notes nothing. The writer's unit clears any failed state
`lamp-update-back.service` still shows from the copy before, so a failure
read later is the new writer's. A build put back stays put back through a
later refresh. The unit's start is waited for 150 s, past its own 120 s
bound. Until the refreshed writer is proved:

- **No refresh over it.** A later round looks, and does nothing else with
  the writer.
- **No switch of lamp-update's own begins**, since that `back` is a switch's
  only way back: the round says it waits.
- **Proved:** once a `back` by this writer has ended well since the refresh,
  the round asks the unit to remove `lamp-update-back.prev`
  (`writer_swap::Op::Proven`). A later build of lamp-update may then refresh
  it again.
- **Put back after its own `back` failed:** when `lamp-update-back.service`
  has failed, the round asks the unit to rename `.prev` back over it
  (`Op::PutBack`). The build put back is kept in `writer-refresh.done`
  (`put_back`, with `for_good`) and never asked to be the writer again. A
  round that would write `store.env` or `models.env` then refuses the build
  and says why: `build N carries …, and this lamp-update was put back as
  the settings writer for good: waiting for a newer lamp-update`.
- **Put back after its first `apply` failed** (#5539): the round asks the
  unit to rename `.prev` back over it (`Op::PutBackForApply`). The apply's
  own undo runs first, with the writer that made it, when it wrote
  anything; a writer that failed before its first write is put back all
  the same. The failure is taken as the build's, not the writer's: the
  build is refused for good as any build put back is, and the writer is
  not. Any build put back before is carried forward, with its `for_good`.
  So the next round asks for the writer again, and a later build with
  settings to write is taken. A bad writer can't loop: each try costs a
  build, which is refused for good. Before #5539 this put-back named the
  writer's build as put back for good, so a lamp that climbed and then
  had that round fail (lamp-06c1) refused every later build carrying
  `store.env`, with only a waiting line.
- **A record from before #5539** has no `for_good`, so it can't tell a
  failed `back` from a failed first apply. Its `put_back`, when it names
  the running lamp-update, is asked once more. The refresh that does so
  keeps it as put back, now `for_good`, so a second put-back of it, for
  either reason, is for good.
- **A `.prev` no record pairs with** (lamp-52e6, #5539): the unit's
  refresh finds a `lamp-update-back.prev` that differs from the writer, and
  no `writer-refresh.done` names it as the copy before a refresh not
  proved yet. `fixed_copy::place` refuses such a `.prev`, as it may be the
  only good copy, so nothing ever removed it. The unit removes it only
  when `writer-back.ok` names the writer now in place: that writer's own
  `back` has ended well, so `.prev` isn't the only good copy. Then the
  refresh goes on, and `.prev` holds the writer it replaced. Without that
  note it still refuses: `… holds another copy than …, no refresh in the
  records kept it, and the writer in place has no back noted as ended
  well: it may be the only good copy, so nothing was replaced`. A `.prev`
  an unproven refresh kept is never removed this way.
- **A failed `back` that began before the refresh** is not the new
  writer's. The copy before's `back` may be mid-run when the refresh lands,
  and fail after the unit's `reset-failed`. So a `failed` counts only when
  the back unit's `ExecMainStartTimestamp` is after the refresh's
  `at_unix_ms`. It is read with `systemctl show --timestamp=unix`, in whole
  seconds, and asked only of a `failed` unit. As root, `systemctl` asks
  systemd's own socket, so it answers on a lamp with no D-Bus daemon,
  where `busctl` doesn't (Reviewer-three's P2 on #4199, shown on systemd
  252).
- **The refresh's `at_unix_ms`** is taken once the copy is in place, after
  its writes, its probe (up to 20 s) and the rename. So every `back` that
  began of the copy before began by it (Reviewer-three's P3 on #4190).
- **A failure in the refresh's own second, or before,** is waited past to
  the next `back`, about 2 minutes on, and said (`… back failed in a run
  that began before it was refreshed: the next back judges it`). When
  systemd can't say, it counts (El's P3 on #4178).

**An install that changes the writer** (#5539). `install` writes the
writer from the build it installs, under the records' lock. A refresh's
`lamp-update-back.prev`, `writer-refresh.request` and
`writer-refresh.done` then describe a writer that is gone: a `.prev` left
behind is one `fixed_copy::place` may refuse, and an unproven record would
hold every switch of lamp-update's own waiting. So `writer_swap::forget_writer`
clears them, right after the writer is written (`write_whole`: fsync, rename,
folder synced). It acts only when the install changed the writer's bytes
(missing or unreadable counts as changed), or when `writer-refresh.done`
names another build than the one installed. That second trigger covers an
install cut after it wrote the writer and before it cleared: the next run
finds equal bytes and would otherwise skip. With equal bytes and a record
naming this build, nothing is touched, and a bare `.prev` with no record is
left to the refresh's own check (above). The order:

1. `.prev` removed (missing is fine), its folder synced.
2. The request removed (missing is fine).
3. The record last, its folder synced. It is removed, unless it names a
   build put back: then a fresh record replaces it, for the installed build,
   proven, with no build before, and `put_back` and `for_good` carried as
   they are (a record from before #5539, with `for_good` unset, stays so).
   That build is still never asked, and nothing is left unproven.

Because the record goes last, a cut anywhere leaves it naming the old
build, so the next install clears again; a rerun after the clear changes
nothing. A remove or sync that fails stops install with the path and the
error. `writer-back.ok` is left: it names the old build, and nothing
matches it to the new one. A `back` holds the records' lock while it works,
so it can't be mid-run here (install then says another lamp-update is
running); an unproven writer is replaced as install has always replaced it
since #1680, and its `.prev` with it.

`installed_units` leaves out the writer's unit, as it leaves out
lamp-update's own. It starts `update/current` too, and taken for a part it
would move that link as a part's switch, outside the self-switch and its way
back. A test pins that. Not shown on a real systemd or a 7071 lamp: the tests
run the unit's program in-process, and a writer's failed `back` is a fake
systemd's failed state.

The [developer kit product lifecycle](developer-kit-product.md) describes the shared developer setting, updater level 14 and failure recovery.

### Developer kit updater floor (#9438)

The current updater level is 17. A build carrying `pai-bridge.service` requires
`manifest::DEVELOPER_KIT_UPDATER` (14), so a level-13 updater climbs before
installing the kit unit and reconciling developer mode. The skill parts check requires
level 16 (`manifest::SKILL_PARTS_UPDATER`). The renamed product requires level 17. Connect SDK defaults to
On after a fresh setup. The migration from 21233 or 21434 treats a missing
legacy developer flag as Off, because both releases deleted the file when
the owner disabled access. This also covers a lamp that never enabled it.
The migration receipt records ownership of the new explicit Off flag.
The job checks the installed choice before activation and during Health.
On return it removes only the matching flag. A changed choice stops undo.
An existing legacy On flag returns with its original inode. Failed kit recovery retains its debt and attempts closure, but does not
block fetching and applying a fixing build; closure errors are logged. Its
lifecycle and reset behavior are in
[developer-kit-product.md](developer-kit-product.md).

Before an optional return, the updater checks the presence and exact bytes
of both the developer access and Local Agent flags under its lock. A change
or a pending developer transition leaves the kept receipt, current product
and owner settings in place. Recovery of an already active return still
allows partially withdrawn files. Setup waits up to eight seconds for
the same lock to enable Local Agent, even for an existing account. It
rechecks developer access, prepares the account and writes the drop-in
before releasing the lock. Control restarts separately after the reply.
Turning Local Agent off takes the lock before checking whether its file exists, even when there is nothing to remove.

## Robot part conditions (#10751)

The running updater has read-only access to `/etc/pai`. An ordinary
channel update can deliver new units to a legacy lamp with neither
`robot.toml` nor `ROBOT.md`.
Such a lamp keeps all hardware until an explicit install provisions the
profile pair and markers together. The installer writes markers before units.
Each hardware unit therefore accepts either a missing `/etc/pai/robot.toml`
or the corresponding `/etc/pai/parts/<part>` marker. These are the only
two systemd trigger conditions in each unit. Setup, privacy and any other
ordinary conditions still apply. A round leaves inactive units alone. The
existing restart rule still accepts a condition skip only when the previous
unit had the same conditions. Install the profile and units together before
starting a new robot.

Voice includes name and phonon, eyes includes the camera socket, camera
service and seen, body includes the motor port, light controls waking,
and air includes the sensor clock. Ears, expression and controls each have
their own marker. Shared services such as actions and policy still run.
Health reads the same hardware choices when it starts. Install a robot profile
before starting the product. A condition does not stop a running service.

## The signed 21233 product transaction

When the confirmed updater sees a signed rename on stable, applying
`serve` selects by the installed product receipt. Products below 21233
take the signed 21233 product first. Exact 21233 and 21434 baselines skip
that install. An unknown newer baseline stops. The updater keeps its own
confirmed sequence throughout.

The updater saves the verified installer and envelope under the records
lock, then writes `legacy-21233-intent.json` with the source build. After
a restart it can recover a matching journal from those files offline,
even when the product receipt already reads 21233. Recovery ends the
round. A subsequent attempt requires fresh authorization.

After the switch the updater checks the feed, grant, installed baseline
and service health again before scheduling a separate systemd migration
job. Stable requires a live stable allocation. A pinned GitHub gate feed
requires the exact confirmed sequence and a live grant naming the lamp.
A clean gate baseline without step-up intent still needs the manual
gate procedure. The manual commands never accept a stable grant.

A kept switch (`migration-kept.json`), a pending updater (`self.json`) or
a reversal after the fence (`migration-reversed.json` from Stopping, Graph,
Settings or Switch) stops automatic migration for good. A reversal before
the fence (Programs or Parking) moved nothing: no unit was stopped and no
store renamed. Its cause is usually brief: a grant fetch, or an agent switched on while programs were staged.
Automatic migration tries again 6 hours after that record's time
(`switch::retry_allowed`). A clock behind the record's time waits.

One reversal after the fence is tried again too: a return whose one failed
check is a Body that was live before the switch and does not run now. The
return starts everything else, confirms it against the baseline without
Body (`Before::without_body`), queues Body and finishes as a reversal
marked `body_only` (`switch::body_only_return`). Voice and the rest run on
the old product, `migration-active.json` is gone and normal rounds resume:
a lamp never waits in updater-only rounds for its Body. Automatic migration
tries again once the old product's Body runs and 6 hours have passed. That
forward is marked `after_body_only`. A second Body-only return, or a
person's own return from a kept switch (`chosen_return`), stops automatic
migration for good, so a build that kills Body cannot loop. Any other
failure after the fence stays as it was.

Once a return has proven the files back (the stores, settings and texts)
and started the old product's units, the old product's own start never
holds it (the same rule as a kept move, #9961). A health part that has not
reported again within the wait, a restart count above zero, or a unit not
started within the wait is one line each (`lamp-update: returned; the old
OS did not confirm: ...`), and the return finishes as returned
(`switch::back`): no second reversal, no isolation and no
`migration-held.json`. Only the new product still running refuses there.
The files or stores not proven back, or the mounts check, refuse before it,
as above.

Each applying check records the verified revision for its audience before
acting on the rollout decision. A pause therefore survives a restart or
a change of mirror. Only a higher revision can resume that release.
Manual gate inspection and grants for the wrong audience leave the
receipt unchanged.

The intermediate installer accepts the pinned GitHub 21233 envelope and
its 9,602,800-byte lamp-update after verification against the lamp's key.
The caller supplies both inputs again for offline recovery. The installer
checks the newer confirmed updater before and after the transaction.
It runs the old product installer once with self-update disabled and
settings enabled. Only the envelope comes from the local staging folder.
The signed manifest names the release assets.

Before a fresh installation, the updater keeps the previous product
receipt in `legacy-21233-before.json` and prepares the fixed settings
writer through its locked refresh and probe. It releases the records lock
for the old transaction. A pending 21233 journal takes the recovery path
without refreshing the writer. If the cut followed the new receipt write,
recovery first restores the prior product fields so the receipt matches
the files after rollback. A different journal, an unfinished rollback or
a held result cannot authorize the rename. The caller must separately
check health and current authorization.

## Private verification for the product rename

The migration inventory includes the robot file pair, the sysstat opt-in and the factory Store public key. A missing half of the pair blocks migration. Without an explicit robot, a first install reads the legacy pair before defaulting to Lamp, regenerates part markers and carries the opt-in before sysstat cleanup. Later installs leave the backup alone. For a single legacy `LAMP_SKILLS_STORE=off`, migration moves the file unchanged and journals off defaults for both Cloud and the skills helper. Commit requires both drop-ins. The guest reboot check requires the canonical Cloud override only for legacy off and checks both files byte for byte. A later explicit new setting in the file takes precedence. Conflicting or unrecognized settings stop migration. An explicit `PAI_SKILLS_STORE=off` survives the copy. Direct first installation stops before product writes for either off spelling or conflicting assignments. It checks the factory Store public key under the install lock, carries it without replacing a different key and ignores the old backup on subsequent installs.

The migration carries the lamp's own `controls/controls.json`, `controls/controls-pins.json` and `expression/expression.json` from `/etc/lampOS/` into `/etc/pai/`, in place of the build's defaults. The build's pins are the v1 board's, so a HAT v2 lamp would otherwise read its privacy slide backwards, and every lamp would lose its factory head calibration (`head_pads`, `head_rest`). The old files stay untouched, and a return removes only the new copies. `records.json` names paths, so it stays the build's. A HAT v2 lamp's carried pins gain `button_chip` by the same rule a round uses (`hatv2_buttons::given_text`, #9865), unless a unit that is not the kit's own sits at `/etc/systemd/system/lamp-hatv2-reset.service`. When the carried pins then read BT_3, the switch stops the kit's reset stand-in and sets its unit aside by digest as `lamp-hatv2-reset.service.before-pai`, leaving its enablement link, so the renamed Controls reads the reset straight after the switch. Every return puts the unit back byte for byte and starts it again, because the old Controls cannot read BT_3.

A lamp the hardware kit gave lamp body v2 on 21233 has one drop-in on `lamp-body`, `zz-hw-body-v2.conf`, that runs the kit's own v2 `lamp-body` on the low stand in `/opt/hw-first/body-v2/stand.env`; the kit never changes `lamp.env`. The switch sets every `*.conf` in `lamp-body.service.d` aside by its actual digest as `<name>.before-pai`, with Body stopped, and gives each back byte for byte on a return; none is judged or refused. `lamp-body.service` becomes an alias of `pai-body.service`, and systemd loads an alias's drop-ins, so a file left there would run the new Body with the old start line. Only its pinned `exit-note.conf` is checked by bytes, as on every old unit. A drop-in there that is not a plain file, or whose `.before-pai` name is already taken, is left as found, as on every old unit (#11562); only the kit's own `zz-hw-body-v2.conf.before-pai` already taken stops the capture by its path. The migration then recognises exactly the kit (`migration/host/body_v2.rs`): the drop-in byte for byte as the kit writes it for this lamp's name and 21233's `lamp-body` start line, the stand file as the kit derives it from this lamp's `lamp.env` (pitch 994 under home, shoulder 431 and elbow 1 over the fold, its own roll and yaw), and the kit's binary by its digest. For that lamp, once the move is committed, the switch also keeps the moved `/etc/pai/body/lamp.env` beside as `lamp.env.before-pai` and writes in its place the same file with the kit's stand and `--body v2` on its poses line, under one comment line: the form a v2 lamp has on this product ([body.md](body.md), "The low stand"), so the renamed Body stands as low and lets go at rest. A return withdraws that file and puts the lamp's own `lamp.env` and the drop-in back byte for byte before the old product starts, so the kit's `lamp-body` runs again. A `lamp.env` changed since the switch refuses an optional return, as a changed robot profile does. Anything at the drop-in's path that is not exactly the kit's is set aside the same way but not carried: that lamp's Body runs the poses its own `lamp.env` has, the same servos on the default stand. The carried `lamp.env` needs a Body with lamp body v2, so this rides in the same build as it.

After startup a restore can lose later writes or revive deleted records.
The offline restore refuses to replace changed stores. It reports which
fixed roots were created, changed, missing or could not be verified.
Dynamic app stores share one label. No app identifiers, record names or
contents are logged. Even after an interrupted withdrawal, a new store
blocks retry. Keep both copies and the writer fence in place. A fresh
comparison and verified reconciliation are required before recovery.
Matching person counts alone never authorize rollback.

Historical helper-only drill, excluded from S6.

On a fresh disposable committed clone before writers start, run
`guest-forward restore-cut`. Require exit 86 after both boot rule renames,
the fence still armed and the candidate still recorded. Run
`guest-forward restore` twice as separate processes with the same helper
and pin. Verify the original state, rules, enabled units and person proofs,
then reboot into the original product. This tests process interruption.
Any other exit at the cut is a failed drill. Never bypass a changed store.

The forward guest checks local systemd overrides under /etc and /run before copying. An edited Store drop-in or an extra override on either name, a template instance, dash prefix or unit type stops the switch. Drop-ins the image itself laid down pass and stay in place, by exact path and bytes from the shipped image catalog (`deploy/image/shipped.json`), such as Voice's `lamp-fault-keep.conf` on every 21233 lamp. Post-switch health accepts the same files, including the new product's own `pai-voice.service.d/pai-fault-keep.conf`, which a new-product round leaves on a lamp that then returned. Without it, the lamp's next migration would return on its own. Changed bytes are still a local override. Drop-ins that are classified private stores pass too, because the store move carries them. Every `*.conf` in `lamp-body.service.d` passes too, because the switch sets each aside by its actual digest and gives it back on a return (the hardware kit's lamp body v2 above, carried only when it is exactly the kit's). A store that cannot be sealed is named by its fixed path in the refusal, never by an inner path or link target. `migrate --check` reads every store, even after one refuses, and lists each refused store once per kind of entry it refuses, with a count when there is more than one (`cannot seal private store (symlink, Other; 2 entries) in /var/lib/lampos-tasks`), so one check finds every finding. The switch's own read of the stores says the same before it stops; only a copy stops at its first refusal. On a running lamp an agent can write its store while `migrate --check` reads it. The check then reads that store up to three times, a second apart. If it changes on every read, the check reads `/proc` to see who can write it: any process running as the store's owner, or with its folder or an open file inside it. If the switch's own fence stops every one of them (each runs in a unit that fence holds, or an instance of one of its templates, as the check computes the switch's graph), the check prints `live writes in /var/lib/lampos-hermes on 3 reads; the switch seals it again after stopping writers` and does not count it as a refusal. If any writer runs outside the fence, such as under a lingering user's manager, it stays a refusal and names only the kind of writer: `… in /var/lib/lampos-hermes, written live by the user manager, which the switch does not stop`. A `--root` snapshot that changes is refused as it is. A store's own shape, such as a link, socket or hard link, is still refused on the first read. The switch itself seals every store strictly, after stopping writers. The journal preserves the original store.conf when present. Only the new template reads /etc/pai/skills/store.env after switching. Restore withdraws the new drop-in and returns the original inode or its prior absence.

The offline copy and verification routines in `crates/update/src/migration`
are library code. They do not yet change a running update. They require stopped
writers and a private staging parent. A copy must have independent files and
match the original bytes, owners, modes and extended attributes. An unexpected
link, special file or incomplete copy blocks use of the destination.

The verifier reads the existing memory database without initializing it.
It checks individual scopes, tier ownership, forget keys and face bindings.
Only counts and keyed digests belong in the private receipt. Keep the original
store intact. Never print a person's name, an entry, face data or key material.

During recovery, `private_stores::valid_pair` accepts only exact relative
source and destination strings from the inventory or matching private app
names. It needs neither tree to exist. Check the filesystem separately
before reading or publishing any store.

With writers stopped, `private_stores::Plan::inspect` seals the existing
private roots and counts reminder items, spoken history and late drops by
person. Unassigned records stay separate. The caller budgets the returned
copy size plus staging parents, recovery space and reserve, then creates
private parents for the relative destination paths. `duplicate` refuses
occupied destinations. `verify` compares both copies with the original plan,
including missing roots, memory, face associations and private app data.
Recreate public app aliases through systemd. Keep the key local and reuse it
for this transaction only. This library does not activate a migration.

### Preparing and reversing private state

New jobs use version 2 of the private journal. The updater checks for two
4 MiB receipt writes, four free inodes and the requested reserve. Moving
stores on one mount preserves their inodes. Keeper actions and locks,
the factory self-test and speaker calibration are included. Unclassified
settings still block preparation. Version 1 recovery alone handles old
copies and their cleanup during reset.

Before switching services that require the new accounts, the updater locks
`/etc/.pwd.lock` and checks the local name sources. It records a keyed check
of the original passwd, group, shadow and gshadow files without recording
their contents. It preserves numeric owners, modes and group memberships.
After a cut, each whole file must match the old or new spelling of that
same snapshot. A local edit blocks both directions until resolved. Rollback
restores the original names before releasing the service barrier.

During factory reset, detached setup runs `lamp-update retire-rename`
after stopping writers and removing the setup marker, before its normal
wipe. Under the update lock the command checks the matching reset journal,
removes retained originals after commit and retires staged and withdrawn
copies. After reversal the originals are live and belong to the normal
wipe. The migration receipt, including its private verification key, goes
last. An incomplete reset must keep its journal and retry before enrolment.

Before restarting the original services after rollback, the updater removes
withdrawn private copies and clears the verification key and personal proofs.
The previous setup program can then reset its original stores on its own.
A cleanup failure keeps the services stopped for recovery.

The updater maps 61 static unit names in `migration/original-units.txt`.
Factory images can carry different versions of the same unit. The job
reads only regular, root-owned files of 1 to 65,536 bytes that neither
group nor others can write. It records names and SHA-256 digests in the
receipt, checks them again before staging,
and preserves the original files for return. Only packaged replacements
enter the new table. Generated gateways keep their separate byte checks.
The manifest must match the running updater and all product attachments.
Targets and slices come from that same binary. The original updater and
its slice hierarchy stay in place.

The unit switch stages the reviewed files, old-name aliases and previously
enabled links under a private directory on the systemd volume. It publishes
the index before changing any live unit. Recovery checks file identities and
digests before each rename. A damaged index or a direction that conflicts
with the private data decision keeps both sets of services stopped.

The move waits for no quiet moment (the owner's order, #9961). Once the
programs are staged it stops the old Voice with the other old parts and goes
on. A turn in progress at that moment ends with the stop. Recovery and
return do not wait for quiet either.

After the wait the job checks the grant and health again. It places a
persistent condition on both names of each supplied product unit and reloads
systemd. It checks Voice again before any stop. If a turn began meanwhile,
the job unwinds without stopping the product. Otherwise it stops Voice first
because stopping `lampos.target` also stops Voice. It then stops triggers
before the remaining services and verifies inactivity before moving stores.
An interrupted stop can be cancelled before the
first move. Once moving starts, recovery must finish or undo the transaction
before removing the barrier. The updater and its fallback stay outside it.

With writers stopped and the update lock held, the migration library inventories
private stores under `/var/lib`, `/etc` and `/opt`. The journal checks the
same inventory on recovery, including reminder ownership, private app
directories and `/etc/lampOS/body/lamp.env`. It moves only setup completion
and first-update markers from the setup state directory. It keeps `lampos-update` at its installed
path. A folder under `/var/lib/lampos-*` or `/var/lib/lampOS/` that no store
names is the old OS's, or one made by hand: it is left where it is, never
moved or refused, and counted in one log line without its name (#9961).
Unclassified links and unresolved DynamicUser state prevent preparation.

Before the first rename, the updater saves the complete Moving plan in
`rename-data.json` with absences, parent identities, source device and
inode, keyed seals and person proofs. Each rename refuses replacement
and syncs both parents. Replay accepts exactly one matching name per
present root and neither name for an absence. Ambiguity stops recovery. A deleted app must also have neither
public alias, including dangling links. Check this again on replay.
After each folder's or file's rename, the updater leaves its old name as a link to the
new one (`lampos-hermes` → `pai-hermes`, the old data folder's `voice` → `../pai/voice`),
made by root in the root-owned parent (#9961). Paths written as text inside
the person's files, such as an agent's launcher naming its old home, keep
working; nothing inside a store is edited. Every moved folder and file gets
one, apps' private state and each single settings file under `/etc/lampOS`
included (the Lead's rule: every old name points at the new one); a unit
drop-in gets none, since a link there would load into the renamed unit a
second time. Each check that reads an old name (the robot profile pair, the
Store setting, the held profile re-pin) reads exactly that link as the file
moved; any other link at an old name is still refused. The agent namespace, which hides `/var/lib`,
links the old top folder of each folder it shows (`lampos-agents` →
`pai-agents` for an agent's nested home). Replay and the reset take exactly that link as the old
name's absence. A return removes the links before renaming back.
The job saves Switch with skill staging owned, commits the data, installs
skills, saves Switch without ownership, then saves state before release.

Undo stops writers and checks the graph. When needed it records ownership
again before restoring signed files. A fresh Restoring plan captures live
writes, added stores and deletions. Replay skips skill restoration after
that decision. Missing parents are staged and pinned before publication.
Withdrawing returns the current stores. Legacy reader checks precede
release. Retirement clears the key and proofs and removes only empty
parent staging. A version 2 reset leaves live stores to normal setup.

An old lamp's agent scripts under `/usr/local/lib/lampos` and
`/usr/local/bin` are kept from whichever build installed its agent: an
ordinary round never rewrites them. The migration accepts a script only
when its exact digest is in `migration/host/helpers/scripts.txt`, which
also gives the flags (skills, tasks, one run path) to regenerate it. That
list holds every text the generators produced at every commit reachable from
main and the published `lampos-lamp-voice-*` builds.
`os/tools/agent-script-history.py` builds it by running each commit's
generators for every flag combination; nothing is picked by hand. An
OpenClaw namespace from the 12–16 Nov builds reads the same with the one run
path on and off, so its line ends in `w`. The migration takes that flag from
the lamp's own OpenClaw wrapper, whose text always tells the two apart. Without
a recognized wrapper, the namespace takes the build's one path. An old script
is the old OS's, so none stops migration (#9961): one matching none of the
lines gets the build's own text, for the agents as the product ships them
(`preinstall::wanted`), with one `skipped old-OS agent script` log line. The
new OS's first round writes it again for any switch the lamp has turned. A
return puts the old bytes back. A wrapper without its namespace did not run on
the old OS either, and is logged, not refused.
`skill-start` is not on the list. It is replaced by the build's signed
`pai-tasks`, and the original is kept for return. The three generated
units (`migration/host/generated.rs`) must match the bytes 21233 and 21434
write. No published build wrote another skill-start unit. A 21233 round
rewrites the OpenClaw gateway unit while OpenClaw is on, and takes it out once
OpenClaw is off. No 21233 round writes the Hermes gateway unit, so a lamp keeps
whatever its last writer left. Builds 17269 to 21434 wrote the recognized text.
A unit written by a build from 16022 to 17262 (25 Nov to 1 Dec) and never
rewritten since, or any other text, gets the build's own unit for its name,
still enabled as it was, with one log line; a return puts the old one back. A
unit that is not a plain text file, or an enablement link naming no carried
unit, is left in place and not carried. An enabled gateway without its agent's
entry points did not run on the old OS either: it is carried, logged, and the
new OS's first round installs what the agent asks for.

## Signed product waves

A renamed product requires level 17, a carried `lamp-update` and signed
`rollout_bps=1000`. Old readers can take the updater alone. A dry check can
confirm that updater before the product wave opens. Product admission requires
a separate signed `lampos-rollout.json` for the exact release. The grant binds
both mirror hashes and one revision. Both feeds use the same assignment.
A missing or expired grant, a pause, a changed identity or an older revision
leaves the product waiting. Admission is checked again before switching.

### A single Gate authorization for a pinned build

Run `lampos-gate-grant.yml` manually on `main` only after bench clearance.
Give the successful ARM64 push run ID, sequence **above 21525**, SHA-256 of
the signed `lampos-manifest.json` bytes, an absolute Unix expiry in seconds
within six hours of dispatch, and 1–32 distinct comma-separated lowercase
hashes. Each hash is SHA-256 of ASCII `lampos-rollout/1`, one zero byte and
the exact lamp hostname. Never enter hostnames. Before dispatch, the release
operator checks the hashes against the bench list and verifies the build
and expiry. Dispatch authorizes publication. After the offline tests and
preview pass, signing proceeds without a second approval.

The job uses the same protected `lampos-update-publish` environment as
promotion and its existing key with `LAMPOS_UPDATE_PUBLISH=on`. It rechecks the
signed build and uploads revision 1 beside the pinned manifest. The build's push
run counts once it has succeeded, or once sign and publish and every other job
have passed but the pull requests' cache renewal, still running or passed, and
the development lamps' feed grant, in any state: neither changes what the build
is, the renewal can take 20 minutes, and a feed grant that failed or was
cancelled never stops a build's grant. Both hash
slots bind the same envelope bytes. Only the listed lamps get 10,000 bps.
The manifest stays at 1,000 bps. No Stable or CDN write occurs.

Reruns are refused. A build that already has a grant takes a later one only
to widen its gate. The live grant must verify with the same key and bind the
same envelope. The new list must keep every lamp the live one admits and add at
least one, or, once the live grant has expired, name the same lamps again to
renew it for a move that could not finish in its window. The new grant takes the next revision, which lamps accept over the
one they hold. It goes up beside the live grant, the live one is renamed aside
to `lampos-rollout-r<N>.json` (kept, never deleted), and the new one is renamed
to `lampos-rollout.json`. Between the two renames lamps find no grant, so
dispatch a later grant only while no listed lamp is mid-switch: each phase of
the migration job checks its admission again. If upload verification fails,
inspect the pinned asset before any further action. Expiry closes admission.
This workflow cannot renew a grant, start migration or promote a release.

### The development lamps' feed

The development lamps follow the rolling `lampos-lamp-voice` release, not a
grant per build. Repo variable `LAMPOS_DEV_LAMPS` names them by hostname
(1–32, e.g. `lamp-dbda,lamp-361f`); empty, nothing is granted. Right after a
push run publishes a build, its `dev-feed` job signs a Gate grant for that
release's head, for exactly those lamps, from that moment for six hours, with
the same environment and key as publish. `lampos-dev-feed.yml` runs hourly
and renews it once under 90 minutes are left, or grants a head the push run
did not reach. Both run `lampos-dev-feed.py`.

Before signing it checks that the head's manifest is byte for byte its
pinned build's (`lampos-lamp-voice-<seq>`, above 21525), that the build's
main push run published it, and the build's policy, as the Gate grant
does. Only the rolling release is written: the new grant goes up as
`lampos-rollout-<seq>-r<N>.json`, the live one is renamed to its own
`lampos-rollout-<seq>-r<N>.json` and the new one to `lampos-rollout.json`.
The newest four earlier grants are kept and older ones deleted: each has
expired or names another build. A grant for the same build only renews or
widens the list, never narrows it, and a grant for a newer build is never
replaced by an older head's. Taking a lamp out of `LAMPOS_DEV_LAMPS`
refuses every renewal for the current build: its live grant lapses within six
hours, and the next build's grant has the shorter list. A lamp leaves the feed
by removing its own drop-in. A run cut off after its upload or between its
renames is finished by the next: a grant left under the new name is deleted and
uploaded again, and with none in place the revision follows the newest kept.
The push run's `dev-feed` job never fails the run (`continue-on-error`).
Stable, the CDN, pinned releases and their grants are untouched.

A lamp joins after its first move, once, with a drop-in that changes only
the `--channel-url` of `lamp-update.service`'s own `ExecStart` (as
`systemctl cat lamp-update.service` shows it) to
`https://github.com/autonomous-ai/physical-ai/releases/download/lampos-lamp-voice/`,
in `/etc/systemd/system/lamp-update.service.d/zzzz-dev-feed.conf` (an empty
`ExecStart=` line first), then `systemctl daemon-reload` and a restart of
`lamp-update`. Its name sorts after the CDN drop-ins, so it wins over them.
Removing it puts the lamp back on the feed it had. On this feed the Harness
hold is lifted, as on every canary lamp. A lamp still on the old OS takes
its first move by hand, as before.

### Disposable guest only

After signing the fresh bench manifest, run
`.github/scripts/lampos-gate-grant-bench.py` on the isolated signer.
Pass `--build /opt/pai-bench/build --lamp lamp-f3a7`, the bench
`--key-file` and `--public-file`, the reviewed `--commit` and `--sequence`
above 21525, and `--digest` with the signed envelope SHA-256. Keep the
private key outside the export. Only the public key and signed build go
to the guest. Both commands use `file:///opt/pai-bench/build/`. The grant
is valid for six hours for that synthetic hostname alone. This command
does not contact GitHub or run the migration.

### Two product layouts

Install reads both `PAI_ZONE` and `LAMP_ZONE` from `/etc/pai/zone.env`, preferring `PAI_ZONE`. A matching file stays byte-for-byte unchanged. New or refreshed files use `PAI_ZONE` and `PAI_UTC_OFFSET_MINUTES`.

The original `lamp-update-apply.service` keeps its shipped permissions.
After cutover, `pai-settings-stage.service` runs the same fixed executable
and request protocol with `/var/lib/pai` writable in place of
`/var/lib/lampOS`. Both protect the update key. The round verifies the loaded
unit before staging a request. The writer checks the signed product names
or the undo record against the installed target and refuses either operation
while migration is unsettled.

The agent templates and wrappers use `PAI_NS_*`, the `pai` account and
the same `/var/lib/pai-*` homes and `/run/pai-*` sockets as Tasks. The
Harness installer prepares `/usr/local/lib/pai` for scripts. The fixed SDK writer still uses its original path.
The updater still reads `LAMP_HERMES_GATEWAY` from its own settings.

With writers stopped, the switch retargets the installed public link
`/usr/local/bin/harness` from `/var/lib/lampos-tasks/.local/bin/harness` to
`/var/lib/pai-tasks/.local/bin/harness`. A missing link stays absent. A
different target or an unexpected file blocks the switch. The private job
receipt saves the original launcher (at most 64 KiB). After verifying the
move, the updater rewrites absolute Tasks paths before starting Tasks.
Even a version probe can rewrite the launcher. Undo restores its saved bytes
before sealing the reverse inventory and restores the original link. Other
Tasks writes survive and a deleted launcher stays absent.
Factory reset keeps the Harness executable because it is installed software.
The Tasks home moves as a unit, so the old launcher target and the new one
refer to the same program. The reset plan wipes the owner's authentication,
connections, computer ID, CLI data, messages, hook routes and logs under
`/var/lib/pai-tasks/.harness`.

The job reserves `.pai-migration-launcher` beside the script. Before
sealing a return it clears only a checked partial or complete write at that
name. The installer’s own `.harness.lampos-pin` stays untouched.

Install checks the new Controls pins against all four shipped readers
before writing anything. Ordinary updates select the reader family from
Controls and keep its pins, drop-ins, bus defaults and calibration paths
together. A local override that can change touch delivery blocks the switch.

The installer writes the setup page and reset plan under `/etc/pai/setup`.
Both use `/var/lib/pai-setup/done`. Reset stops `pai.target` before wiping
the renamed stores. During cutover the updater checks both setup journals.
Each journal is paired only with the completion marker in its own directory.

A fresh install uses the filenames embedded with its unit texts. The image creates
`pai` and `pai-memory`, installs `pai.conf` and keeps both original updater
slices. The manifest reader checks settings, reset plans and models against
the release’s product names. Only the installed layout is writable by the
settings writer. The update channel, keys, records and updater paths stay put.

The writer selects one set of paths from the signed program and unit names.
Its undo record keeps that choice. Older records use the original paths.
Model links and their rollback copies use the store under the same product
root as the model.

Before requesting a grant, run the candidate updater from a temporary
path with `migrate --check` as root. This checks the installed layout,
unit and helper files, activation links, settings, identities, store inventory,
runtime paths, recovery, updater mounts and current product health. It reports
the build's missing destinations as `will install`, including product
programs and models, units, the SDK, settings, part markers and the profile
pair when both originals are absent. Only files the migration consumes or
restores must already exist. A partial pair or conflicting destination
still blocks the switch. The command lists independent refusals together and exits unsuccessfully if any check fails.
It does not install files, take a write lock, stop services, request a grant
or repair records. Check a private stock test image with
`migrate --check --root DIR`. This form reads the mounted filesystem and
skips the live manager, dynamic identities, process mounts and bus checks.
Keep personal data on the lamp. A changing live store may need a second
inspection. The real switch still verifies the signed release and grant,
checks the stores' layout again under the writer fence.

The updater requires 3 GB (3,000,000,000 available bytes) on the volume
holding the update records. On the live lamp, `migrate --check` reports
low space alongside other failures. A snapshot check skips this measurement.
Forward migration measures again before taking the lock. If space is low
or cannot be measured, it leaves the lamp
unchanged and checks again on the next attempt. Recovery and return
remain available below this threshold.

On a gate lamp, run the confirmed updater through
`/opt/lampOS/update/current/lamp-update migration-check --channel-url URL --release-sha256 HEX`.
Use the pinned folder and the SHA256 of its reviewed signed envelope. The
check takes the update lock, uses the installed public key and hostname,
and requires a completed setup, independent recovery, the exact confirmed
updater and a live gate grant naming this lamp. A lamp with the HAT v2
factory kit is refused until its handoff to the renamed Controls is part of
the switch (#9865): any unit at `/etc/systemd/system/lamp-hatv2-reset.service`
(the kit's reset stand-in, which reads BT_3 through the old setup paths the
switch moves), or the kit's older dev drop-in `zz-hatv2-dev.conf` in
`lamp-controls.service.d` or `pai-controls.service.d` (which copies the
kit's pins over Controls' at each start). A stable grant cannot
substitute. The command neither switches the product nor saves approval.

The gate operator starts the independent job as root outside
`lamp-update.service` using the same executable and arguments with
`migrate` in place of `migration-check`. A check is never an approval.
The job takes the lock again and checks the signed grant before staging,
before stopping writers and before committing. It verifies signed program
bytes in private staging. It records the original settings and service
inventory, stops both sets of writers, moves the stores under the barrier,
checks each person's data, installs the settings and switches the service
graph. The updater must restart with the expected mount permissions.

The first switch requires all 22 model and notice files in the signed
catalog (244,495,855 bytes). After downloading the programs and before
stopping services, the job checks free space on the `/opt/pai` volume for
all programs, companions, models and the configured reserve. It checks
each file under `/opt/lampOS` against
its signed size and SHA-256 as it copies. The only source link it accepts
is Voice's `current`, pointing to a reviewed version on 21233 or 21434.
It opens that directory directly. Three files go beside the candidate
Voice executable in its digest directory. The other 19 keep their paths
under the corresponding part in `/opt/pai`. The files use mode 0644.
A source must be the updater's own file at mode 0644, but it may have
more than one link: 21233's round hard-links an unchanged model from the
build before and keeps it in the model store by a link too. A model
outside a part may be the relative link 21233 writes to its store entry
(`../…/models/<sha256>`): only that exact text, for that path and the
signed digest, owned by the updater. The job then reads the entry from
the store folder without following the link. Any other layout at the old
path (another link, Voice's `current` naming another version, no file) is the
old OS's own and is never judged (#9961): the job reads the same model from
the store folder by its signed digest, with one log line. Only bytes that are
not the signed ones, at both places, refuse. Each copy has exactly one
link. `migrate --check` reads every legacy model the same way and hashes
it, writing nothing, so a lamp it passes also gets through the Programs
step. A refusal names the legacy path.

Each part and its models share one publication and one inode inventory.
The job checks the staged files before publication and verifies the
installed files again before activation. It records model digests with
installed settings. Missing or changed sources stop staging. Undo checks
identities before withdrawing the candidate and leaves the old models and
Voice link in place. This step does not fetch models from the network.

The job checks the size and digest of the signed product skill bundle.
While writers remain stopped, it compares each file in the moved store
with its receipt under `/var/lib/lampOS/skills`. A conflicting local edit
or recorded deletion stops the switch. The job saves undo data, installs
the signed files and checks every file and its new `/var/lib/pai/skills`
digest before saving state and releasing writers. Undo runs before sealing the live inventory. It restores only files that still match what the job wrote,
so later edits and deletions survive. The job records ownership of staging
files separately so a retry cannot remove another writer's file.

The signed Store public key at `/var/lib/pai/skills/store-key.pub` is a
separate setting. After the move commits, the job writes a missing key
at `0644` or rotates a key matching its old receipt. An identical key
keeps its inode. The new settings receipt records the signed digest.
Before sealing a return, undo removes a newly installed key or restores
the previous key only if the file still matches what the job installed.

On the stock Orange Pi image, only `/usr`, `/usr/local`, `/usr/local/bin`
and `/opt` may pass the parent check with group write permission. The
updater requires exactly mode `0775`, UID and GID 0, no access or default
ACL, local account sources (with systemd on a running lamp), and root as
the only member of group 0. It checks the opened directory against the
observed inode. The same rule applies to launcher paths, program staging
and reversal. SDK staging and refresh use the same checks for `/usr` and `/usr/local`.
Both `/usr/local/lib` and `/usr/local/lib/pai` must reject group and other
writes. The updater leaves the image permissions unchanged.

The first switch downloads each program and the skill bundle into an
anonymous file on the updater volume. Linux must support `O_TMPFILE` there.
The updater verifies the signed size and digest before staging and again
during installation. A process exit or reboot releases the downloads even
before the first Programs receipt. Retry leaves unrelated `.gate-*` folders
alone. Failure to open anonymous storage stops the job before fencing.

Preflight and the switch require active `lampos.target` and
`lamp-health.service` with `pai.target` inactive. The job checks again
after staging, before it stops writers. This avoids waking an idle product
or starting a switch that cannot publish fresh health.
Admission checks the runtime paths of both profiles without changing them.
It repeats this check after staging, before stopping the legacy product.
The old agent folder `/run/lampos-agent` becomes one link to `/run/pai-agent`
(#9961), replacing the old folder only when it holds nothing but Control's
old socket or an earlier product's link at `agent.sock`; any other entry
there blocks the switch even when the optional agent is off, and stays
untouched. The check accepts the link, and a return makes the old profile's
folder again.

For installed Store apps, the move accepts only the installer's
`<app>/current` and `<app>/.current.new` links to an existing sibling
version directory. The version must have three numeric components.
Absolute paths, nested links and links to another app stop the move.

If both `/etc/lampOS/robot.toml` and `/etc/lampOS/ROBOT.md` are absent,
migration derives the part markers from the lamp profile embedded in the
signed updater. After Committed it publishes both files under `/etc/pai`
with the new catalogue and pin paths. A return verifies and removes the
generated pair before taking the reverse inventory, leaving both old paths
absent. A complete legacy pair moves with the private stores. An incomplete,
linked or invalid pair stops admission.

Before moving stores the job parks `lampos.conf` outside the boot-time
tmpfiles glob. The old OS's boot rules and its pinned drop-ins (the exit
notes, the Store drop-in, developer access and the local agent drop-in) are
never judged: whatever bytes are there are parked as found, by their digest,
with one log line when they are not a shipped text, and a return puts them
back byte for byte. Absent boot rules park nothing and come back absent.
Developer access is the person's choice either way: a `developer.conf` there
turns it on in the new product. Only reviewed rules project the old
profile's `/run` entries on a return; for other rules the old OS's own
tmpfiles makes them at its next boot. It publishes `pai.conf` only after Committed,
so a reboot at Switch cannot change the sealed inventory. It withdraws
`pai.conf` before moving stores
back. The old state receipt precedes Reversed, but the original rules
return only after Reversed is durable, while writers are still fenced. This keeps
a reboot during either move from recreating empty directories for Voice,
consent, development skills or light on the side just vacated.

Before releasing the writer fence, the job applies only the reviewed
runtime directory rules under `/run`. It sets `/run/lampos-bus` to
`root:pai` mode 2770, links `/run/pai-bus` to it and points the legacy
agent socket name at `/run/pai-agent/agent.sock`. It leaves sealed stores
and user settings untouched. On reversal, including isolated recovery,
the job restores the legacy runtime directories after restoring accounts
and removes the two matching links before restarting legacy services.
A failed runtime check keeps the fence in place.

A reboot can leave the new product first to declare a shared bus topic.
For unchanged topic paths on either product bus root, the declaration file
uses the legacy spelling of mapped message types. This allows the stock
publisher to restart in the same boot on return. For example, the file for
`speaker/state` says `lamp_msgs/SpeakerState`. The new reader still reports
`pai_msgs/SpeakerState`. Message headers and payloads are unchanged.

During reversal, once writers and triggers are stopped, the job clears
systemd failures for installed candidate units by their exact names before
removing their files. It verifies each reset unit is inactive with no main
process. Legacy failures remain untouched.

The job preserves enablement links and starts the enabled product units,
their transitive `Wants=` dependencies and independently running units in
both directions. Failed or restarting units still get a start request with
`--no-block`. A disabled, idle gateway stays off. The original systemd
conditions and the owner's bridge setting still apply. Only an enabled
gateway must have its live entry points (the agent's wrapper, its namespace
and the harness hook). Older images stepped up to 21233 leave a disabled
`lamp-hermes-gateway.service` with none of them. It is carried as is, never
started, and returns byte for byte.

Installed images keep the journal timer, shutdown helper and fault hook
on their original names. Their journal stays at `/var/lib/lamp-journal`
through the switch and undo. The image helper continues the 72-hour expiry
there. Voice forget and factory reset write the boot marker there even
before the first log exists. A second journal root blocks admission.
Fresh images use `/var/lib/pai-journal`. Bridge cannot access either path.

Systemd also loads the original Voice fault logger through the legacy
alias. The live check accepts it only for `pai-voice.service` at
`/etc/systemd/system/lamp-voice.service.d/lamp-fault-keep.conf` with the
exact bytes shipped on 21233 and 21434. A changed file or symlink fails
verification. The switch leaves this image file in place.

If a regular file changes before the first service stop, cancellation
restores any parked boot rules and leaves the edit in place. A separate
receipt marks the interval when services can stop and stores can move
but the graph cannot publish a unit yet. On cancellation the job returns
the stores, checks ownership, permissions, names and activation again,
then resumes the old services. A changed activation link must fit the
packaged activation plan. The link survives cancellation while the saved
service intent determines what restarts. Once publication is authorized the original
digests remain mandatory through return.

Some factory images lack `lampos.slice`, `lamp-region.path` or both.
The switch installs the complete new table, including `pai.slice`. If
the old watch was absent, the job enables and starts `pai-region.path`
and checks that it is active. An existing disabled watch stays disabled.
A dangling activation link or a mask still blocks the switch. Return
removes the additions and verifies the original files and links against
the inventory recorded on that lamp.

Just before fencing, the job saves the names of live units, proven clean
completions and healthy parts from the real legacy `lamp/health` report.
It reads that physical topic directly before the bus rename. The new
`robot/health` report must be fresh and published after the fence. Each
previously healthy diagnostic and product unit is checked again within two
minutes, including the generated skill-start directory and any previously
live gateway's readiness probe. **Once the new OS has started, the move is
kept, whatever health or units say (the owner's ruling, #9961, 18 Dec).**
The new OS has started when the writer barrier is released, after the
stores and the account are renamed and the build is installed. Every unit
is then queued without a wait. A unit that fails to start, a degraded or
missing part, the updater's mounts and Harness at boot are each one
journal line, `lamp-update: the move is kept; <unit or part>: <why>`, and
never a return. Only a failure before that point (stores or account not
renamed, build not installed) puts the old OS back. The job saves a
`Started` phase as soon as the barrier is released, so a power cut or
crash during the start or the two-minute health wait is finished as kept
at the next recovery, and a `migrate-back` of such a job keeps it and
refuses. A chosen return from a kept move is recorded before anything
moves back, so a return cut partway is resumed as a return, never kept
with its stores half back. The return itself still waits for every unit that ran before. Pre-existing
missing, warning or failed parts and unrelated host services do not block
the switch. A missing or invalid report cannot establish a baseline or
prove recovery. The age of a selftest is the time since the last run. An OK
selftest stays valid in a fresh report even after five seconds.

The updater and the new Health publisher both use the system monotonic
clock for the switch boundary and the `robot/health` header. The first and
subsequent reports must be newer than that boundary, unexpired and no
later than the time of the check.

The fixed updater keeps `lampos-parts.slice` and its parent `lampos.slice`
active. Each health sample checks the old cgroup v2 subtree. Only the updater
PID verified during the mount check may remain, in its own service group.
An active but empty voice slice is harmless. Other processes, unreadable
membership or a live legacy product service or trigger block acceptance.

Before stopping the product, the job allocates 48 MiB and 256 spare inodes
under the private updater records directory on the same volume as the
systemd units and stores. Two separate 8 KiB files support guard
restarts on a full volume. Each failed allocation can release one file.
The first PID publication may consume the first inode, so the next
daemon needs the second to replace it atomically. Neither attempt
uses the 256 recovery inodes. The reserve survives process interruption.
The job renames the active receipt and syncs the records directory before
freeing the reserve on success. After a cut in cleanup, the daemon retries
cleanup on startup under the updater lock only if a terminal receipt exists
and there is no active job. Cleanup cannot reverse a kept decision.
If undo fails with fewer than 256 free inodes or 48 MiB available and the
reserve still exists, the job frees it and retries verified reversal once.
A version 2 move in Restoring or Withdrawing uses its saved live inventory
and rechecks the seals under the writer fence. It cannot take a new inventory.
If replay fails, the current journal determines whether isolation is still
possible. A saved isolation decision, a Committed return or a version 1
return eligible for isolation skips the retry and frees the reserve before
writing isolation decisions, service conditions and the held receipt.

A requested reversal checks journal capacity before stopping the
serving product and again under the writer fence. If reversal fails after
commit, the job pins the isolation decision, restores the reviewed legacy
graph and accounts, and checks each store against its receipt and both paths. Unverified stores stay on disk. Persistent systemd conditions
hold their programs and service mount restrictions hide both paths from
other readers. Memory and eyes share a person proof. With eyes held, voice
runs in private-room mode without the owner voice print. Voice sessions
use temporary storage if their store is held. The service mounts private
0700 directories for sessions, mute and onboarding inside that temporary
root. The released voice creates only the last session directory. Recovery
waits up to 20 seconds for activating legacy workers before checking their
running processes and ring progress. Unverified required inputs
such as the voice provider configuration or body calibration block startup.

Only after isolation is durable can the global barrier open. Recovery
checks the legacy target is active, the candidate is inactive and held
programs are stopped. In this exceptional path, the job also starts legacy
voice, expression and body even if previously idle. On a physical lamp,
Body must be in the switch's activation plan. The switch waits for Body to
run only when the saved baseline shows Body live, or shows no live Health.
A lamp whose Body was already down, such as one with an unplugged
controller, has Body queued without waiting. The switch cannot raise a Body
the old product could not, and waiting for it would only reverse the
switch. Only a VM confirmed by `systemd-detect-virt --vm` with no
`/dev/ttyACM0` and a saved baseline showing live Health and no live Body
may leave Body out of the plan. A failed VM check keeps it in. A return gives back the lamp as
it was: it waits for Body only when the saved baseline shows Body live,
and otherwise queues Body without waiting. A lamp whose Body was already
down before the switch, such as one with an unplugged controller, then
finishes its return with Voice running. The hold itself still stops
further updates until it is cleared. A
missing baseline keeps the three-worker requirement. Before recording a hold, the same required
processes must span two fresh `light/state` reports from the same ring
publisher with increasing sequence and timestamp. It checks every
250 ms for up to 20 seconds. An off light is valid. The check sends no
command to the ring. An incomplete cleanup can also leave the verified
legacy product running. Both outcomes are failures. The private
`/var/lib/lampos-update/migration-held.json` blocks further migration and
ordinary maintenance without scheduling another reversal. The command
`lamp-update migration-health` exits 1 and prints a JSON report with
`status` set to `held`, `held_units`, `automatic_retry` set to false and a
nonprivate `failure` description. Never publish the full job receipt.
If safe startup cannot be confirmed, the active receipt remains for recovery.

Before the first private move, the job records which parent directories are absent under `/opt/pai`, `/etc/pai`, `/var/lib/pai` and `/var/lib/pai-setup`, including those roots. It creates the missing directories, keeping setup state private (0700). It also records absent systemd drop-in and activation directories for both generations. After withdrawing the temporary conditions and activation links, recovery checks the same unit list and removes only empty directories recorded as absent. A symbolic link in a parent stops the job.

An active `migration-active.json` blocks ordinary maintenance. On failure
the job attempts to restore the original product. The updater checks for abandonment every two seconds during the
wait between rounds. A held lock consumes no attempt. It can request
independent offline recovery up to three times per service lifetime,
at least 30 seconds apart. To reverse a kept gate switch, use the same executable with
`migrate-back --release-sha256 HEX`. Before withdrawal, even on retry, the job checks that the updater service’s current process holds a live lock outside ordinary maintenance. If the job dies before restarting the daemon, the daemon detects the active receipt between rounds and replaces itself to enter recovery. It verifies the recorded signed
envelope offline. Never remove the receipt to retry.

After commit, both health failure and an authorized reversal stop both
generations before reading the current stores. For a v2 journal the job
records a fresh inventory under the writer fence, including new stores
and empty directories. It moves each live root back to its old name
without replacement and checks the returned data and per-person proofs.
Deleted stores and their public aliases stay absent. Replay requires the
recorded inode on exactly one side and a matching seal.

The unit archive tracks the two shared sysstat rules independently.
Before Region runs, the switch saves each original `lampos.conf` for
`sysstat-collect.service` and `sysstat-summary.service` and installs the
condition for `/etc/pai/sysstat-on`. Return restores the original files
and their `/etc/lampOS/sysstat-on` condition before systemd reloads.
A rule absent before the switch returns to absent. The legacy boot guard
keeps Region from rewriting the restored conditions. The opt-in file
itself follows the live settings, including any change after the switch.

New receipts also record which maintenance units were absent before the
switch. With both generations stopped, return removes generated OpenClaw,
Hermes and skill-start services and their exact enablement links, even
dangling links added after commit. The original graph handles indexed
entries. Return removes newly installed settings, SDK, writer and Harness
services and restores the prior Harness unit if replaced. An unexpected
unit or link blocks cleanup. A fresh return refuses an occupied Harness
unit scratch path before stopping services. Only interrupted recovery can
resume a verified partial restore. Older receipts grant no extra removal rights.
The verified recovery archive and personal stores, including the Tasks
home, survive return.

After replay, normal reversal waits up to two minutes for the legacy
target alone, previously live units and wanted completions, and all
previously healthy diagnostics. A completed job may skip a consumed
condition. A failed or queued job and a held Body cannot prove readiness.
The old Health publisher measures time from process start. The updater
therefore waits for a different publisher or a higher sequence after
replay. Without confirmation it keeps recovery visible instead of
writing a reversed receipt.

Only a v1 journal uses staged copies for changed data. Recovery parks the
retained roots, publishes the copies under the old names and checks both
inventories. Interrupted copies restart from the pinned source.
A store first created after the switch may need an old parent directory.
The journal pins each missing parent before publishing it, parent first,
with mode 0755 (0700 for `/var/lib/lampos-setup`). Retry checks its identity
and mode. Existing parents retain their permissions.
An unreadable database,
insufficient space or a changed source during replay keeps the affected stores fenced.
The job never substitutes an unverified backup. The offline comparison
drill still requires an exact match to the original receipt.

While the old product target is installed, the new updater can confirm
itself and take a later signed updater. For older switch records without a
sequence, the signed release must match the running updater and current
link. A newer signed release with identical updater bytes advances the
sequence without restarting the updater. It keeps its confirmed sequence in
`self-confirmed-sequence` beside its own switch record. It leaves the
product receipt, units, launchers and agent install records alone. The
service skips startup and background maintenance, including Harness.
Product one-shots wait too. The recovery timer stays available. Only the
separate migration job can make the first product switch.

A standalone developer image can use a managed updater while pinning
`lamp-voice` under `/opt/lampOS/releases/<hash>/`. That layout has neither
product target, old target links nor the old slice. A missing target on a
product with linked voice does not exempt it from the migration guard.

An unfinished data receipt or a migration barrier stops the ordinary round
before writer refresh. A first rename cannot count as an empty update.
Ordinary renamed releases require a regular `pai.target` and, if present,
the exact old alias. A staged switch checks the grant again before writing settings or
switching parts.

The part reader accepts the original `/opt/lampOS/<part>/…/lamp-*` and the
renamed `/opt/pai/<part>/…/pai-*` paths. An updater program stays under
`/opt/lampOS/update`. A trigger and its owner must use the same layout.
Startup dependencies recognize the old and new spelling of one owner, and
reject a graph containing both owners or a cycle across their names.

### S1–S7 through the installed updater

Run only inside a fresh isolated ARM64 systemd VM with synthetic stores. Keep
the private key on the offline signer. Before the normal updater climb, set
the guest hostname and /etc/hostname to `lamp-f3a7`, install the disposable
public key at `/etc/lampOS/update/key.pub` and complete setup. Confirm the
new updater and recovery timer. Mount the bench build with its signed
`lampos-manifest.json` and single-guest Gate `lampos-rollout.json` under
`/opt/pai-bench/build/`. Never use a customer image, release key or 21525.

Put both Python files from `os/tools` on the read-only seed. In check.sh as
root outside the updater service, use the independently reviewed envelope
SHA-256 as PIN. Run one leg per fresh guest. Stop on any failure.

```sh
set -eu
printf '%s\n' 'synthetic stores only' > /run/pai-guest-rollback
python3 /media/seed/guest_migration.py "$LEG" --channel-url file:///opt/pai-bench/build/ --release-sha256 "$PIN"
```

The runner calls `migration-check` then `migrate` on the installed updater
with identical arguments. It checks the production receipt and prints only
build metadata. Keep the output with the leg results. A commit alone does
not pass a leg. Preserve independent before and after checks.

For each fault case, the host must verify the cut, clone identity and full
restored inventory before rebooting the same guest for retry. Include
`guest_retry.py` beside `guest_migration.py` on the seed. Recreate the
synthetic marker and mount the same signed build. Run
`python3 /media/seed/guest_retry.py "$BASELINE" "$PIN" "$CASE_ID"`.
Use 21233 or 21434 and a lowercase case ID with letters, digits or hyphens.
Keep stdout separate from diagnostics on stderr. Accept one matching JSON
receipt with `ok` true only after a zero exit. A missing reversal or a changed
state blocks retry. If a data journal exists, require the final
`Reversed` write with the private copy receipts cleared. The first
`Reversed` write precedes cleanup. Keep the host evidence alongside the receipt.

- S1 compares matched reboot health, agents and mount permissions.
- S2 seeds people first and compares per-person digests, counts and face links in both trees.
- S3 uses a kept clone. On the offline signer run
  `python3 os/tools/guest_s3.py build S1_DIR "$PIN" GUEST_KEY lamp-f3a7 NEW_DIR LAMP_UPDATE`.
  Mount NEW_DIR at `/opt/pai-bench/s3`. Run
  `python3 /media/seed/guest_s3.py guest "$PIN" "$SECOND_PIN"` on the clone
  for the ordinary second update. Use the new envelope digest as SECOND_PIN.
- S4 uses independent clones for reset and selective forget. Check both copies and retry.
- S5 seeds links and apps before switching and compares launches and retained files.
- S6 runs `python3 /media/seed/guest_migration.py S6-back --release-sha256 "$PIN"`
  offline on the switched guest. Check restored data after reboot. Use separate
  clones for interruption and later writes. A refusal leaves recovery open.
- S7 records the stock climb and restart. Run **every** leg from both 21233
  with both agents installed and 21434. Keep the four older baseline checks
  separate. Missing, expired, mismatched and unlisted grants must fail in
  the updater itself. Capture its exit and diagnostic. A runner error proves
  nothing. Repeat after success and compare the unchanged installed state.

The examples below are historical diagnostics only. Never substitute them
for a failed production entry or count them as S1–S7 evidence.

### Forced rollback in the disposable ARM64 guest

The `guest-rollback` Cargo example is a bench tool. It is never installed by
the updater. Build it with `GUEST_ENVELOPE_SHA256` set to the independently
reviewed digest of the signed local envelope. Use a fresh, isolated
`m3-trusted-test` systemd guest with synthetic stores, the recovery timer
armed, the updater already climbed and running, and the guest release and
public key under `/opt/pai-bench`. Only in that guest, mark
`/run/pai-guest-rollback` with `synthetic stores only`. Run the example
outside the updater service. It waits up to 110 seconds for the lock.
The old skills directory and its state directory must exist as they do
after the first skills start. Graph diagnostics name the operation and
service or grant path without exposing store contents. It checks the signed grant under the update
lock, prepares the fenced graph and copies, checks per-person proofs and
the updater's mount permissions, then forces withdrawal before commit.
Discard the guest after each attempt. This does not test product startup,
a successful commit, or a customer rollout.

### Kept switch and verified restore on the bench

Build the separate `guest-forward` example with the same envelope pin and
synthetic guest restrictions as above. Use a fresh completed 21233 setup,
with the old target enabled and the old skills state directory present.
The guest stays isolated. The signed release disk must be mounted again
after reboot, and the volatile guest marker recreated.

* `keep` verifies the climbed updater, stages signed programs and their
  companion files, copies the private roots under the barrier, and commits
  the graph and boot rules. A private baseline records the original
  enablement, build, per-person proof and boot ID. Clone here for independent
  tests. Failure during preparation can leave this disposable guest fenced.
* After reboot, `verify` checks the new boot ID, installed build, executables,
  mount permissions, original and copied data, service identities and live
  health. A guest without the hardware or model payloads may fail health.
  A successful commit alone proves no part healthy.
* On an untouched committed clone, `restore` fences both names, checks the
  original and copied stores and account records, and restores the old
  graph, identities, boot rules and build record. A changed store blocks
  withdrawal. Restart to test the old build. The updater remains at level 17.
  The restore never authorizes an ordinary downgrade or a reset. Inactive
  staged programs and settings can remain on the disposable disk.

For an older starting version, retain evidence of its signed build and
updater level, the ordinary climb and the refused product switch before
running the same commands. A synthetic version number cannot establish
which updater is oldest in the fleet.

The factory 17946 and team 20631 fixtures check the exact release commit,
level-14 recovery binary and 60 or 61 static unit digests respectively
against their `lampos-lamp-voice-<sequence>` tags. Both predate robot files.
They get the embedded lamp profile only when both files are absent in both
layouts. A partial profile stops the run. On 17946 alone, the graph adds
Phonon and its activation link to empty slots and withdraws them on restore.

Run `guest-forward preflight` on the original 17946 or 20631 guest before
the climb. After confirmation, both current and recovery must match the
signed candidate updater. On reboot, report live SQLite byte changes
separately because opening memory can rewrite the search index and global
settings. Database presence, integrity, per-person receipts, tiers, face
links and real product health must still pass. The retained backup, copy,
commit and withdrawal checks still require byte equality.

For 8474 (level 8, 40 static units) and 9980 (level 10, 41), also run
`preflight` before self-update. The guest derives missing units from the
pinned inventories. It adds activation links only for new units enabled
by the installer, rejects collisions and preserves prior enablement.
Slice parents remain real. Record self-update and product switch separately.

On a guest without a prior profile, create the default robot pair and
markers after the exact private copy commits and before releasing the
service barrier. A profile write failure leaves the guest fenced. Discard
that clone. Restore evidence from 21233 does not cover these older images.

For a fresh guest run, journal the reserved product `exit-note.conf`
files alongside their units. systemd also loads overrides from aliases.
Retire only the pinned old hook and install the new one under the canonical
unit. Rollback returns the original. Leave updater and recovery hooks alone.

### Comparing the two guest boots

Use matched, isolated ARM64 clones, one running stock 21233 before any
switch and one rebooted after the signed 21436 switch. At the same uptime
on each (60 s and 90 s), run `guest-forward capture > baseline.json` on
21233 and `guest-forward compare < baseline.json` on its twin. Transfer
only the matching snapshot. Keep the guest marker, signed release pin
and synthetic data restrictions above. The snapshot contains no status
messages, environment values or proof secrets.

Read each row as old unit and state, new unit and state, then verdict.
The runtime fields are load, active, substate, result, condition and exit
status. Templates have file checks only. The comparison covers the 61
renamed units and the four fixed updater units. A matching failure such as
a guest's unsupported unit setting may persist if both fragments match
their own build and systemd needs no reload. A missing twin, a new failure,
more restarts or a lost diagnostic fails the comparison. The original
backup and per-person checks still run. Use `verify` for absolute health.
A guest comparison cannot replace the physical lamp check.

The 21233 guest must have the four face models used by Eyes. During
`keep`, copy them separately from the executable bundle, along with the
other catalogued eye models if installed. Check sizes and SHA-256 against
the compiled product catalog and reject any conflicting signed entry.
Only regular files and exact product store links are valid sources. The
originals stay in place. Use a fresh clone for this rehearsal.

For the hourly Records service, an inactive successful exit and a job
waiting for its first trigger are both healthy. The latter requires the
expected configuration bytes, a loaded and waiting timer, no restarts,
and zero condition evaluation and start timestamps. A failed condition
after an actual evaluation still blocks the comparison.

### Checks for moving stores (#10966)

Engine and Hermes stores can contain several hard links to one regular
file. The scan counts every name within a single store and checks that
the count matches the inode's link count. The seal covers which names
share the file. An alias outside that store blocks the move.

**The owner's rule (#9961): the migration is the new OS plus the person's
data, nothing else.** Only the person's data not copying right may stop a
move. `migration/scope.rs` is the one place that says which store is
which. The old OS's own stores (locks, peek, cloud, services, bridge, apps
staging, the Hermes and OpenClaw generations, the Hermes gateway, selftest,
the store and decision keys, the backend file and the factory drop-ins) are moved with the rest but never sealed, verified or
refused: `copy::seal_of` gives each a fixed seal that is the same both ways.
Every other store holds the person's data and keeps its checks. When it's
unclear, a store counts as data.

Every `*.conf` in an old unit's drop-in folder (`lamp-*` or `lampos*`, `.d`)
that no build shipped, such as the hardware kit's, is parked by its digest at
the switch like a pinned one, with one skip line. The old unit becomes an
alias of the new one, so a drop-in left there would load into the new
product. A return puts it back as found. An old robot profile pair the new OS
cannot use (half there, linked, unreadable, or not a lamp's with every part)
is left where it is, out of the move, with one skip line, and the build's
pair is used.

The way back keeps the old OS as it is on the disk and does not check it. On
a return, a restored unit, generated unit, setting, SDK file or agent helper
that differs from what the move captured is one line,
`lamp-update: skipped old-OS restored …: differs from the capture; the way
back is not checked`, never a refusal or a held return. The person's stores
keep their own return checks (the tree, people and formats below).

Inside every store, only files and folders are data. Sockets (which the
engines, Hermes and the Harness CLI daemon, leave in their homes, also after
they stop), pipes and devices are left out of the seal, the size and a copy;
a move carries them unchanged. A link is never followed: where the store
rewrites its links (Engine, Hermes, apps) it is checked as below, and in any
other store it is left out of the seal and the copy. A hard-linked file in a
store without link groups, or a store that is itself a hard-linked file, is
sealed and copied as a file. What is left out is counted in one log line,
`lamp-update: skipped old-OS entries: …`, with no path.

**A move by rename walks no store (#9961).** A rename in place cannot change
a file's bytes, so a v2 move neither seals nor sizes any store, forward or
back: `Plan::layout` lists which stores are here and counts the people and
reminders, and `inventory::preflight_layout` checks the stores' names and
locations, both without opening a store's contents. Edits made after the
plan go with their store. Seals stay only where they guard something:
the robot's profile (`etc/lampOS/robot.toml`), which a held return compares,
and the copies of v1 jobs. `migrate --check` still reads every store, so a
check says what a copy would refuse.

Under the writer lock, just before the stores are sealed in either
direction, the move finishes two leftovers that their own writers would
remove (`migration/scratch.rs`):
- A skill make's folder, `make-*`, in the tasks store's make work folder
  (`harnesses/lamp-tasks/lamp`, or `harnesses/pai-tasks/lamp` on return).
  Its home links into the Hermes store, which the seal refuses. lamp-tasks
  sweeps these folders only when it starts again, and the fence may stop it
  in the middle of a make. Only real folders go, never a link, and only when
  every folder from the store down is a real folder.
- `body/lamp.env.new` when it is `lamp.env`'s second name. The first stand
  links `lamp.env.new` to `lamp.env` and then removes it, so a power cut
  between the two leaves a hard link that the seal refuses, and the first
  stand never runs again. Any other `lamp.env.new`, or a third name, stays.

`migrate --check` does not write, so it still lists either leftover.

Under the writer lock, the move plan records absolute links confined to the
old Hermes folder, and to each old engine folder that has such links (the
journal's `engine_links`, written only when one does). An absolute link to
any other place points into the old OS: it is left out of the plan and the
seal and moves with its store unchanged, never refused (the owner's rule).
A link that escapes its store still blocks the move. Before moving a folder, replace those
links with relative links.
On return, restore the original spelling only for surviving, unchanged links
after moving the folder back. After the switch, an engine's runtime may spell
new links with the renamed root (`/var/lib/pai-tasks/…`). The return journals
those as `back_links`, makes them relative at the renamed root before moving
the folder back, and leaves them relative, because the renamed root is gone
after the return. Each name owns only its own root: an original store never
names its renamed path, and a renamed store never names its original.
A retry checks any staged link before using it.
Compare the returned tree and people against the live inventory taken under
the lock. Before releasing old readers, check the memory and gallery formats
and read the schedule and task snapshots directly from the stored bytes.
The guard checks required state fields, identifiers, counters, task audit
metadata and schema versions. It rejects duplicate known state fields and
allows unfamiliar rows and retry receipts. The services retain responsibility
for individual row semantics. The guard never starts them or repairs a store.

From the checkout, run `python3 os/tools/return-readers/check.py` with the
21233 and 21434 commits available locally and Cargo dependencies cached.
The test runs the same valid and malformed snapshots used by the guard tests
through each release's reader in a temporary worktree. It then seeds two
synthetic people, moves the stores, forgets one person and adds a memory
for the other. The current programs also create a reminder and prepare a
task without launching it. After moving back, the test checks file hashes
and opens each store twice with the released code. It uses local directory
renames. The native guest test covers the updater journal and service starts.

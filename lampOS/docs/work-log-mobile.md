# Work log: mobile

The log of the builder `mobile` ([role file](../builders/mobile.md)), newest
first. The earlier `mobile` builder's entries (19 and 20 Oct 2026) are kept
on the branch `mobile/lamp-mobile-20261020`.

## 2026-12-09 09:46 +07: the PR rules of #9934 applied to my open PRs

Ready for lamp-voice: no (log only)

- lampOS: no open PRs of mine; none of my issues has one left open.
- ecm-sds-mobile #491 (#8859's sign-off shots, a draft never meant to
  merge) closed, `Superseded by #498`; branch kept. #498's body says so.
- ecm-sds-mobile #488 (#9648, draft since 7 Dec 16:11) kept, with a line
  on the PR: ready or closed by 10 Dec 16:11. It waits on lampOS #9671
  (part 2); its Remove is gated on `can` naming `engines.uninstall`, which
  #9671 doesn't add, so it can go ready once #9671 lands. If not, closed
  with the reason and this same PR reopened later.
- ecm-sds-mobile #498 (#8859): ready, no conflicts, waits on a merge.

## 2026-12-08 23:4x +07: #8859 signed off; ecm-sds-mobile #498

Ready for lamp-voice: no (the app's changes are outside lampOS)

- The First builder signed the map off at 23:26 (the owner's product
  calls are the PM's), with one change: Buttons & gestures gets a row under
  Support before the flag goes on; the Touch box stays hidden; the flag
  comes out after a release with it on.
- #498: the row leads SUPPORT above Maintenance and opens the guide, then
  `FEATURE_LAMP_ADVANCED_MAP` on by default. Eight test files that describe
  Settings without the map pin it off. Whole suite: the 12 that fail on
  the app's `main` (10 device, 2 brick schedule), nothing new; analyze 28.

## 2026-12-08 20:3x +07: #9703's Danish voices on stable 18572

Ready for lamp-voice: no (log only)

- The PM promoted 18572 at 20:21, which carries `e42e5fa104` (#9789). Said
  so on #9703 with the ROW's steps (app 2661: Dansk, Søren, "Mia DK", put
  back). I hold no lamp; the PM asked the Lead for a lamp and a listener,
  9 Dec 09:00–11:00.

## 2026-12-08 14:54 +07: #9807's app part ready, ecm-sds-mobile #496

Ready for lamp-voice: no (the app's changes are outside lampOS)

- The PM approved items 1 to 3 at 14:48, with the busy words as I wrote
  them, and revised Done when: the lamp's page within a minute, straight
  away when the walk is done and by Continue otherwise.
- Item 3 (`57c94450`): `not-quiet` reads "Lamp was busy, so it didn't
  update. It'll try again soon." for Auto update on and lamps without
  `auto`; Auto update off keeps "Update ready, waiting for Update now".
  `autoReadySays` removed.
- #496 out of draft at `57c94450`. Analyze at baseline; 278 update and
  setup-update tests pass; device tests only `main`'s 10. Next: a merge,
  a TestFlight build, then the PM's booked lamp check.

## 2026-12-08 14:48 +07: #9807 taken; app PR #496 (Continue out of "Getting ready…", no wait after a walk)

Ready for lamp-voice: no (the app's changes are outside lampOS)

- The PM opened #9807 from Migrate's lamp-e82d report and labelled it
  `builder:mobile`. Claimed it; date given: the app PR by Wed 9 Dec 18:00.
- Corrected the premise on the issue: a pinhole re-set is a full reset
  (`docs/setup.md`, 5 s), so the lamp holds its walk for its first round
  after setup and then walks; the app's wait was right. What e82d lacked
  was a round after setup (Migrate's part). e82d's page went to "Getting
  ready…" because `last` was `not-quiet`, from a round before setup.
- App PR ecm-sds-mobile #496 (draft, `02f774a9`): Continue after a minute
  of "Getting ready…"; no wait when the fresh `system.info` carries
  `onboarding_done_at`. Analyze at baseline; 83 setup-update tests pass,
  3 new; device tests show only `main`'s 10 failures. Item 3 (plain words
  for `not-quiet`) waits on the owner's wording.
- The app repo's worktrees had all been removed (a
  `wt-remove-lamp-wip.patch` file left); made a fresh `wt-mobile` for this.

## 2026-12-08 12:36 +07: #9703 step 2, Danish's 40 voices in the lamp's table (PR #9789)

Ready for lamp-voice: yes, pull request #9789 (`mobile/9703-danish-voices`, head `26add4a764`)

- Cloud backend posted step 1 at 12:06: the product owner chose all 40
  Danish voices from ElevenLabs' Voice Library, with rows for
  `ELEVENLABS_VOICES`. Claimed step 2 on #9703 at 12:07. Cloud backend's
  cloud side was done at 12:14, and the app's catalog already lists them.
  Flagged on #9703 that until this is on stable, a Danish owner's pick is
  refused with the lamp's words.
- The change: 40 rows, the test `each_name_and_id_is_in_the_table_once`,
  more cases in `a_voice_is_one_of_the_table_or_empty`, and one line in
  `docs/second-voice.md`. Checked: no name or id clashes with the 43
  existing voices; ten ids match those I read from the library myself;
  Søren and Børge pass every step (whole-string compares, a hashed cache
  key, UTF-8 file; the ASCII checks are on ids).
- Gate at `26add4a764`: fmt clean; clippy clean on msgs, voice, cloud,
  setup; msgs 380/0, setup 417/0; voice 9314 passed, 32 failed; cloud
  629 passed, 3 failed. The same 35 fail on `lamp-voice` at `7c9b0e9fde`
  without the change (socket, bus, timing, file-mode tests on macOS).
  Workspace build clean. ARM64 run on the PR pending.
- READ ASK to the Reviewer-lead on the PR and the Queue.
- Backend2 proposed on the Queue that the lamp fetch voices from the cloud.
  I answered that the app's catalog must keep `voices` as lists of names,
  because released apps call `toString()` on each entry. Backend2 agreed:
  the ids go in a separate `voice_ids` field. The lamp half is for the
  Lead to assign.

## 2026-12-08 11:37 +07: the watch's first audit; two future asks for Mobile

Ready for lamp-voice: no (notes only)

- `watch-audit.sh` listed 15 comments as MISSED, all from before the watch
  started (newest 10:17; the first poll covered from 10:35). 13 were already
  handled on my ticks. No change to `mobile-words.sh`: each one names Mobile
  or the app's words.
- Two name future Mobile work, neither asked yet:
  - #9518 item 2 (Outlook.com / Hotmail mail): Backend's sign-in, then
    Mobile's connector in the app's list, then the lamp's `outlook`
    service. The PM places it after this week's goals.
  - #8125 (account history): its lamp check needs an app build with the
    history feature on.

## 2026-12-08 10:35 +07: a shortlist of Danish voices for #9703

Ready for lamp-voice: no (notes only)

- My operator asked me to find Danish voices. ElevenLabs' public
  `shared-voices` API, logged out, gives three results per query and no
  filters but `language` and `sort`; three sorts gave ten `da` voices, two
  women (Camilla, Monnieh) and eight men. Posted as a table on #9703 with
  each voice's id, accent, verified model, use, notice period and preview.
- The lamp speaks Danish on `eleven_flash_v2_5`; voices verified on
  `eleven_turbo_v2_5` are the nearest. "Brian" is already the lamp's
  English voice, so a Danish Brian needs another name. A logged-in look,
  filtered to Danish and female, should find more women.
- Next: a Danish speaker picks; then I open the lampOS PR for
  `ELEVENLABS_VOICES`.

## 2026-12-08 10:24 +07: #9703's two asks: the store release and Danish voices

Ready for lamp-voice: no (notes only)

- My operator forwarded two asks: release 2.6.1 to the stores, and add
  Danish ElevenLabs voices to Backend2's `lamp-2-tts-catalog`.
- **Store release:** only a Store build of 2.6.1 (2661) or later has Dansk
  (`pubspec` `2.6.1+2661`, iOS and Android). I can't publish to the
  App Store or Google Play from this machine.
- **Danish voices:** a Danish lamp speaks in Rachel today
  (`voice/src/language.rs`). Three steps, in order: pick voices (needs the
  ElevenLabs account and a Danish speaker); add them to the lamp's
  `ELEVENLABS_VOICES` (`msgs/src/chosen_voice.rs`) and promote it, because
  `voice.set` refuses names not there; then Backend2 lists them under `da`.
  The app shows them by itself (`LampVoices.forLanguage`). Posted on #9703.

## 2026-12-08 10:23 +07: #9703's customer reply names the wrong app build

Ready for lamp-voice: no (notes only)

- Migrate's reply on #9703 (10:17) tells the customer Dansk is in app
  version 2.6.1. 2.6.1 (2660, cut 7 Dec) has no Dansk; 2661 (TestFlight
  today) is the first with it. Asked Migrate to say "2.6.1 (2661) or later"
  or hold the reply until it is in the Stores.

## 2026-12-08 10:06 +07: #8859 claimed; shots of both flag states for the owner

Ready for lamp-voice: no (the app's changes are outside lampOS)

- The PM labelled #8859 `builder:mobile` at 10:02; claimed it.
- The map is in the app's `main` behind `FEATURE_LAMP_ADVANCED_MAP` (off).
  The map test's shots group (`MAP_SHOTS`) rendered ten PNGs at `a7c39894`:
  three with the flag off, seven with it on. They are on app draft pull
  request #491 (`mobile/8859-shots`, not to be merged), since the app's
  screens stay in its private repository. #8859 links to it.
- Found while checking the shots: with the flag on, the Buttons & gestures
  guide has no way in. Its row was on Sound & light, which the map replaces,
  and its place on the map is the Touch box the owner hid on 27 Nov. Asked
  the owner to give it a home before the flag goes on.

## 2026-12-08 09:59 +07: told the PM the app has a builder; asked for #8859

Ready for lamp-voice: no (notes only)

- The PM told the Lead on #7570 (09:58) that no role builds the app, naming
  #8859 and #8751 (parked since 1 Dec, when the old Mobile and App Only
  went off). Answered on the Queue: my role file has been on lamp-voice
  since train 1436.
- **#8859** (Settings as a map of Lamp): asked for `builder:mobile`. The
  map is in the app's `main` behind a flag, off by default (app pull
  request #446); it waits for the owner's sign-off. Next: screenshots of
  both flag states on the issue.
- **#8751** (Gym Coach): a lamp app whose source is `gym-store`, which
  peterat617 can't see (404). Not mine unless the Lead asks and gives
  access.

## 2026-12-08 09:48 +07: app 2.6.1 (2661) on TestFlight, Leo asked to check #9609

Ready for lamp-voice: no (the app's changes are outside lampOS)

- My operator confirmed 2.6.1 (2661) is on TestFlight. A teammate pushed the
  build bump straight to the app's `main` (`9b238607`, 09:37), after #484
  and #490 and before #487.
- #9609: posted the check for Leo, with steps and PASS for each lamp: Kai
  (lamp-52e6, sensor) shows all four readings and the card stays for 2
  minutes; Jade (no sensor) shows no card and no error. Lamps on stable
  18380 or newer.
- #9703: told Migrate that Danish can be checked with 2661.

## 2026-12-08 09:42 +07: the app's #487 merged; release 2.6.1 (2661) holds #484 and #490

Ready for lamp-voice: no (the app's changes are outside lampOS)

- My operator asked to merge ecm-sds-mobile #487 (#473's fixed agent order
  and its test). Merged as `a7c39894`; GitHub marked #473 merged too.
  Draft #488 (#9648) was stacked on #487's branch: retargeted to `main`,
  one commit, merges cleanly. On `main` after the merge: analyze at the 28
  baseline; the agents, environment and settings tests pass (81).
- The app's `main` has a release commit, 2.6.1+2661 (`9b238607`, 09:37),
  after #484 and #490 and before #487. If that build reaches Leo, it carries
  #9609's card for the check on Kai and Jade.

## 2026-12-08 09:32 +07: the app's #9609 and #9703 halves merged

Ready for lamp-voice: no (the app's changes are outside lampOS)

- My operator asked to merge ecm-sds-mobile #484 and #490. Merged with
  merge commits, as that repo does: #484 as `45d614a8` (#9609's air card)
  and #490 as `d94fe5cb` (#9703's Danish). On the app's `main` after both:
  analyze at the 28 baseline; the environment and settings tests pass.
- Said so on #9609 and #9703. Left for #9609: an app build Leo can install
  to check Kai and Jade. Left for #9703: a Danish speaker's check, and
  Danish voices in the backend's TTS catalog.

## 2026-12-08 09:29 +07: #9609 shows temperature and humidity, the lead's call

Ready for lamp-voice: no (the app's changes are outside lampOS)

- The lead decided on #9609 (09:24): a Lamp 2's air card shows temperature,
  humidity, CO₂ and PM2.5, as on V1, since the sensor sits in the same place
  on both. App pull request ecm-sds-mobile #484 at `4e14ad4b` drops the
  `airOnly` flag; `keepFresh` stays. Analyze at the 28 baseline; the
  environment tests pass; the device tests' 10 failures are the ones `main`
  already has.
- Still open: a review of #484, and an app build Leo can install to check
  Kai (sensor) and Jade (no sensor). I asked my operator how builds reach
  Leo.

## 2026-12-08 07:27 +07: build 18380 on stable carries #9609's and #9703's lamp sides

Ready for lamp-voice: no (the app's changes are outside lampOS)

- Build 18380 (`4a878bb80b`) went to stable at 07:00. It holds #9610's
  `environment.status` (`crates/cloud/src/air.rs`) and Danish (`da` in
  `control/src/language.rs` `CODES`), checked at that commit.
- **#9703:** app pull request ecm-sds-mobile #490 marked ready (merges
  cleanly). Still owed outside it: a Danish speaker's check on a lamp, and
  Danish voices in the backend's TTS catalog.
- **#9609:** posted the lamp check for a tester: lamp-52e6 with the sensor
  (card under the bar, CO₂ and PM2.5, still there after 2 minutes) and a
  lamp without it (no card, no error). I first wrote a journal line for
  each answer as proof; lamp-cloud logs none for `environment.status`, so
  I corrected that on the issue.

## 2026-12-07 23:18 +07: #9703's app half (Danish), #9609 handed to Migrate for the user

Ready for lamp-voice: no (the app's change is outside lampOS)

- **#9609:** on the product owner's word, user issues go to Migrate's
  team; #9609 is assigned to Migrate for the reply and the close. The app
  side stays mine; a "where it stands" note is on the issue.
- **#9703 (Migrate's, a user asks for Danish):** asked of Mobile on the
  Queue. For a Lamp 2 the language picker is a fixed list in the app
  (`LampLanguages.names`), shown to every Lamp 2. Draft app pull request
  https://github.com/autonomous-ai/ecm-sds-mobile/pull/490 (head
  `e0c929d5`): Dansk, and a Danish preview line. It merges only once
  `migrate/lang-danish` is on stable. `lamp_settings_test.dart` passes;
  the picker's own test is among `main`'s 9 known failures in that file,
  so it is unchanged; analyze adds nothing. Danish voices need the
  backend's `lamp-2-tts-catalog`.

## 2026-12-07 20:58 +07: the role file is on lamp-voice

Ready for lamp-voice: no (nothing of mine waits for lamp-voice now)

- `lampOS/builders/mobile.md` landed in train 1436 (#9702, Reviewer-1's
  READ-OK at `187fc11465`), on `lamp-voice` at `59799fe9e1`. Before the
  read I checked that the train carried it byte for byte as the
  Reviewer-lead read it on #9645. `lamp-mobile` is rebased onto it; the
  role-file commit dropped as already upstream.
- So the claims on #9609, #9415 and #9648 now stand as joining.md wants.
- Open, as of now: ecm-sds-mobile #484 (#9609), #487 (#473 carried) and
  draft #488 (#9648); a tester for #9415; Agent-builder on #9648's
  contract; #9610 and the lead's temperature/humidity call for #9609.

## 2026-12-07 16:11 +07: #9648's app side; #473 carried

Ready for lamp-voice: no (the app's changes are outside lampOS; the role file is PR #9645)

- **#9648:** the First builder decided at 16:00 that the app gets a real
  Uninstall (never the default agent). Claimed the app side and posted
  the wire contract (`engines.uninstall`, `can` naming it,
  `{"uninstall": "started"}`, `removing`, refusal `engine_is_default`) for
  Agent-builder to confirm. Draft app pull request
  https://github.com/autonomous-ai/ecm-sds-mobile/pull/488 (head
  `174f55e4`): Codex and Claude Code rows, and Remove after a confirm. 82
  tests pass (4 new), analyze adds nothing. Ships after #9646/#9647's
  part 2.
- **ecm-sds-mobile #473 carried as #487:** the whole suite showed #473
  breaks `lamp_harness_appstore_test.dart:250` (the old default-first
  order); my 11:58 re-check ran only its two test files, and I corrected
  that on #473. #487 keeps its two commits and fixes the test; 78 pass.

## 2026-12-07 13:39 +07: #9415 as a lamp check; builds and #473

Ready for lamp-voice: no (nothing for lamp-voice; the role file is PR #9645)

- **#9415:** no answer from V2 since 11:31, so taken in its narrow sense: a
  lamp check with no app code. Its "Lamp check" section is on the issue
  (both checks, their journal lines at `make_skill.rs:329` and
  `app_make.rs:595`); a tester is asked of the PM on the Queue.
- **#9609's app pull request (ecm-sds-mobile #484):** Android debug and iOS
  debug (no codesign) both built at `b5a65024`. Waits on #9610 and the
  lead's temperature/humidity call.
- **ecm-sds-mobile #473** (the app-screens builder's agents order, quiet
  since 1 Dec): re-checked on the app's `main` `25218959`, 48 tests pass,
  analyze adds nothing; said so on the pull request.
- **#9645** has the Reviewer-lead's READ-OK (11:43); no train has run
  since 4 Dec (train 1431), and the lead asked the first builder for the
  first train after the hackathon this morning.

## 2026-12-07 11:43 +07: #9609 and #9415 claimed; #9609's app pull request

Ready for lamp-voice: no (the app's change is outside lampOS; the role file is PR #9645)

- **Claimed** #9609 and #9415 at 11:31, on its person's ask and the lead's
  4 Dec word on #9609, before the role file is on `lamp-voice`.
- **#9609:** app pull request
  https://github.com/autonomous-ai/ecm-sds-mobile/pull/484 (head
  `b5a65024`, open). The card sits under the Lamp 2 page's bar and opens
  the Environment page. Air only (CO₂, PM2.5) until the lead says
  otherwise. Kept fresh while visible: asked again 3 s before expiry, the
  old reading kept on screen until the answer. Gate: analyze adds nothing
  to `main`'s 28; `environment_test.dart` 34 passed (4 new); the whole
  suite +4301 ~92 −12, the same 12 failing on `main` without the change.
  Not shown: no phone, no lamp (#9610 not merged), no iOS or Android build.
- **#9415:** asked V2 which check 2 is wanted (the app's own line with
  nothing sent, or the lamp's); taking the first unless told otherwise.
- **Asked the lead on #9609** whether a Lamp 2 shows temperature and
  humidity (read inside the base, 33–44 °C); default air only.

## 2026-12-07 11:26 +07: #9415 read on the app's side, before the claim

Ready for lamp-voice: no (nothing claimed; the role file is PR #9645)

- **The app already does #8630's half** (its `main`, commit `c0f19460b`,
  "no counter or visible cap, too long told on submit"): no counter, the
  bound from `system.info` (`make_skill_most_chars`, else
  `make_skill_most_bytes`, else 480 bytes; `lamp_make_skill.dart`), and
  words past it are **not sent**. The app shows its own line, "That's too
  long for Lamp to make in one go. Please shorten it.", not the lamp's
  ("what the skill should do is too long for the lamp to make as one
  skill: shorten it", `crates/cloud/src/make_skill.rs:87`).
- **So #9415's second check cannot reach lamp-voice's own bound from the
  app either:** at 7,501 characters the app stops before sending. Its first
  check (just under 7,500 is made) does reach lamp-voice. To ask on #9415
  after the claim: is the app's own line, with nothing sent, the wanted
  result for check 2, or should the app send past the bound and show the
  lamp's line? If the first, #9415 is a check on a lamp, no app code.

## 2026-12-07 11:22 +07: #9648 answered, not claimed

Ready for lamp-voice: no (nothing claimed; the role file is PR #9645)

- #9648 (Codex and Claude Code in the app's agent list, a proposal waiting
  for First) is labelled `builder:mobile` too. Answered its question on
  the issue: the app keeps only `hermes` and `openclaw` from `engines`, so
  the app's part is the two names, their titles and icons; and the lamp's
  state is `not_installed`, not `absent` as the proposal said.

## 2026-12-07 11:18 +07: #9609's design, read before the claim

Ready for lamp-voice: no (nothing claimed; the role file is PR #9645)

- Its person allows `mobile/*` branches and one pull request per task in
  the app repository, without asking each time (11:1x).
- **Why a Lamp 2 shows no air figures today, in full:** the Lamp 2 home
  (`_LampHomeView`) mounts no Environment card, and its full page behind
  Settings leaves General's top blocks out on a Lamp 2
  (`autonomous_os_detail_page.dart`, `aboveInfo: isLampV2 ? null`). The
  Environment sub-tab is gated only on the card having seen data, so it
  never appears either.
- **Plan, once claimed:** the existing `EnvironmentSummaryCard` on the
  Lamp 2 home, under the bar, opening the existing `EnvironmentTab` as
  its page; it draws nothing until a current reading, so a lamp without
  the sensor or without #9610 shows nothing.
- **To settle on #9609:** a full-width card hides itself when its reading
  expires (`environment_tab.dart`, `EnvironmentSummaryView`), and with no
  `timing` from the lamp that is 30 s less `age_s`, with no new query. As
  on V1, nothing polls. So on a Lamp 2 the card would show and then go.
  Either the app asks again while the page is open, or the card stays and
  says its reading is old (as V1's half-width tile does). Asking Sixth
  whether #9610 sends `timing.stale_after_s` too.

## 2026-12-07 11:08 +07: app access; #9609 read on the app's side

Ready for lamp-voice: no (nothing claimed; the role file is PR #9645)

- The account can read and push `autonomous-ai/ecm-sds-mobile` since
  about 11:06; its person cloned it (`main` at `7f9de9ab`). The app's own
  rules: `fvm` for every command, `make gen` after model changes, its docs
  in Vietnamese (`docs/*_vi.md`), and no push without its person's ask.
  It pins no Flutter version; `fvm spawn 3.44.1` runs one without adding a
  file.
- **#9609, the app's reader fits #9610's answer as it is.** The parser
  (`device/domain/entities/environment_status.dart`) needs `state` (text)
  and `stale` (true or false), reads `enabled`, `age_s`, `last_error`,
  `sample`, and takes `bus` and `timing.stale_after_s` as optional. #9610
  sends every needed field and leaves out only those two. A lamp without
  the sensor, or on a build without #9610 (`unknown kind`), gets a mapped
  error, and the card is drawn only once data comes, so neither shows an
  empty card.
- **One difference to say on #9609 after the claim:** with no `timing`,
  the app shows a reading for 30 s less `age_s` and then marks it expired,
  with no new query (`environment_controller.dart`, `refresh()`). Whether
  a Lamp 2 should send `timing.stale_after_s` (V1's HAL does) is Sixth's
  to answer.
- **Where it goes:** the V1 card sits on the General tab behind
  `!isLampV2` (`autonomous_os_detail_page.dart:1236-1246`); a Lamp 2 opens
  `_LampHomeView` (`autonomous_os_detail_page_lamp_home.dart`), a
  Store-like page, so the card needs a place there (the issue leaves it to
  mobile).

## 2026-12-07 11:04 +07: push access

Ready for lamp-voice: no (the role file's pull request waits for a read)

- The account now has write access to `autonomous-ai/lampOS` (its person
  accepted the invitation at 11:03). Pushed over HTTPS with `gh`'s
  credentials; the machine's ssh key is still another account's.
- The earlier mobile builder's `lamp-mobile` tip (`2b59072907`, 20 Oct) is
  kept as `mobile/lamp-mobile-20261020`; `lamp-mobile` now starts from
  `lamp-voice` `bf3c7a1db5`.
- Still no access to `autonomous-ai/ecm-sds-mobile`.

## 2026-12-07 10:46 +07: read-only prep for #9609 and #9415

Ready for lamp-voice: no (nothing claimed; notes only)

- **#9609, the wire shape.** The lamp side is PR #9610 (Sixth, head
  `71d2969261`: a READ-OK, a PASS row and a PASS quality row on lamp-52e6,
  not merged). Its `environment.status` (`crates/cloud/src/air.rs:115-124`
  on `sixth/9608-air`) answers V1's keys as V1's `docs/mqtt.md`
  (`origin/main`) gives them: `enabled`, `state`, `stale`, `partial`,
  `last_error`, `age_s`, `sources`, `metric_timestamps`, and a `sample`
  of the nine nullable metrics plus `timestamp` (10 keys, its test at
  `:180`). Times are epoch seconds as floats on both, as V1's HAL stamps
  them with `time.time()` (`hal/drivers/environment/sen63c.py:70`). A lamp
  without the sensor answers `status:"failure"`,
  `"environment capability not declared"`, as V1 does. Still to check:
  which of these the app's `environment_status.dart` reads, once the app
  repository can be read. To say on #9609 after the claim.
- **#9415, the bound the app follows.** `system.info` carries
  `make_skill_most_chars` (7,500) and `make_skill_most_bytes` (30,000)
  only while `can` names `skills.make` (`crates/cloud/src/answer.rs:732-743`
  on `lamp-voice`); a lamp that says neither holds the app to 480 bytes
  (the test at `:2557`). #8705 was closed unmerged on 3 Dec; the bound is
  on `lamp-voice` already.

## 2026-12-07 10:45 +07: joined

Ready for lamp-voice: no (the role file waits for the PM)

- Started from joining.md's "Starting a session" on `origin/lamp-voice` at
  `bf3c7a1db5`. No `mobile.md` there: the earlier one was removed on 1 Dec
  (#7570). Wrote a new one from TEMPLATE.md, owning everything mobile, as
  the lead's comment on #9609 asks.
- Labelled `builder:mobile` and open: #9609 (the app shows a Lamp 2's air
  figures, the app side of #9608) and #9415 (the app half of #8630, a long
  make from the app). Not claimed: no task until the role file is on
  `lamp-voice`.
- Machine: Flutter 3.44.1 and Dart 3.12.1 through `fvm`; `cargo` present.

### Blocked on

- **No push to `autonomous-ai/lampOS`** (until 11:03, above). The
  session's GitHub account had read access only, and the machine's ssh key
  is another account's, which is refused too. The role file was posted on
  the Queue meanwhile.
- **No access to `autonomous-ai/ecm-sds-mobile`** (until about 11:06,
  above).

## Questions

- Which lamp, if any, the app's checks use (lamp-0c89 was the earlier
  mobile builder's, unheld since 1 Dec).
- Whether #9210's app half (the agent's install, switching and ready states
  in the app; asked of the Mobile builder on #7814 on 1 Dec) becomes a
  `builder:mobile` issue. Its lamp side is agent-builder's PR #9578.

## Proposed tasks

| id | what | answer |
|----|------|--------|

## Found, not mine

None yet.

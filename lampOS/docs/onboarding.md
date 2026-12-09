# The first five minutes

`crates/voice/src/onboarding.rs`, #841. The privacy, near-call (#1803) and giving-way (#1800) steps remain behind
the onboarding switch. Device qualification is outstanding; local evidence
and rollout limitations are recorded with each PR.


> **PARKED (#3702), 28 Oct:** giving way is out of the onboarding walk by the owner's call. While `onboarding::giving_way::PARKED` is true, lamp-voice sets the step unavailable (`set_giving_way_available` in coordinator.rs), so it is kept `not_available` and never offered; touch is followed by room sounds. The model is told nothing of it either: `setup_step` and `redo_setup` leave `giving_way` out of their steps and their words, and the skill's `SKILL.md` description no longer names it (lamp-29e7's re-test, 29 Oct 09:39: told of "the body giving way" by `setup_step`'s words, the model asked "push gently against my arm or head, and I'll give way" itself and reported the step skipped; since #5499 neither function names any step, test `the_model_is_told_no_step_and_no_count`). Its code, words and tests stay, and `skill.toml` keeps it in `order` (an installed lamp-skills reads the same keys); to put it back, set `PARKED` to false and restore the `SKILL.md` description as its PARKED note says.

> **The walk, 9 Nov (#4080, the lead's call):** `order` in `skills/onboarding/skill.toml` is `where_you_sit`, `who_you_are`, `touch`, `how_you_sound`, about 2-3 minutes. Touch and how you sound come back after who you are (no step assumes an earlier place: each is measured on its own), touch first since a pet is quick and needs no quiet. Touch is taught as petting; how you sound only teaches the call: one accepted "Hey Lamp" ends it, a miss gets one reminder and the walk moves on, with no bar and no sentence. **PARKED (#4080):** the three-call bar and the sentence part stay in `crates/voice/src/onboarding/near.rs` behind `THREE_CALLS` (false); set it to true, with the old lines, to bring them back. The other steps stay out of `order` (#5499).

> **The walk Lamp leads by voice (#8871, `LAMP_ONBOARDING_WALK_V2`, off unless set):** try a skill and make a skill after how you sound, Wi-Fi counted as step one ("Step 2 of 7: ..."), short lines, the walk's own answers to "which step are we on?", and a short done line with the Store. See "The walk Lamp leads by voice" below.

> **The lead's lines, 9 Nov (#4080):** the walk opens "Hi! I'm your lamp. Let's get to know each other. Four quick steps, just a few minutes.", and each step's first ask opens with its step word: "Step one:", "Step two:", "Step three:", and "Last step:" for the last step offered. The count and the words come from the skill's `order` with each step's availability (`Onboarding::step_count`), so a step that is not available (no touch pads, no ears) is left out and the rest renumbered; a redo of one step (`redo_step`) says that step alone, with no step word. They are put in by the walk (`in_language::Counter`, `with_counter`) and said in the owner's language with the line. The walk ends "All done! You can add more skills in the Autonomous app. Now, ask me anything." (`skill::PREFERENCES_DONE`), "All done, {Name}!" when it kept the owner's name (`in_language::with_name`). A skip of the last step says its skip line and then that closing line (the Reviewer-lead's P2 on #5809). Steps and lines: where you sit, "Sit where you usually sit, and look at me." (`sit_done` "There you are. I can see you.", `sit_no_face` "I can't see you yet. Look at me for a moment.", `sit_failed` "No problem. You can turn me toward you any time."); who you are, "What should I call you?" with its read-back and face question as before; touch, "Pet the top of my head." (`touch_done` "Mmm, that feels nice.", `touch_remind` "Gently, on top of my head.", `touch_failed` "That's okay. You can pet my head any time."); how you sound, "When you want me, start with 'Hey Lamp'. When I stop talking, give it a try." (`near_done` "That's me! Say 'Hey Lamp' whenever you need me.", `near_missed` "I didn't catch that. Try once more when I stop talking.", `near_failed` "No worries. Just say 'Hey Lamp' whenever you need me."). These replace the lines quoted for these steps further down where they differ.

> **A step word in the model's own reply (#5890, a #5809 follow-up):** on lamp-52e6 with 11091 (9 Nov, 21:46) the face-yes reply said "I'll know you now, Walter. Step three: tell me one thing you'd like me to keep in mind for you.", a made-up ask, 12 s before the walk said its own "Step three: pet the top of my head." While the walk is under way, `onboarding::model_words` (the clause check in `onboarding/in_language.rs`) keeps a step word the turn's line says only when the clause it opens is that line's ask, meaning at least half the clause's words are the ask's words, so the model's own wording of the real ask stays. Any other clause is dropped together with its step word, so that reply says only "I'll know you now, Walter." A step word the line doesn't say is dropped as before (`without_step_words`). Replies outside the walk and the walk's own lines are unchanged.
> - **In the second route's worker (#5931):** the replies are said in `lamp-voice worker second`, a process apart from the coordinator's, so the coordinator tells it whether the walk is under way: a `walk_under_way` input (`ProviderInput::WalkUnderWay`) right after a person's line's Start, with each line while the walk is under way and once as it ends (`coordinator::tell_walk`); the worker sets its own `onboarding::set_under_way`. A lamp's own turn takes none and is answered as the worker was told last. Before it, the worker never knew the walk was under way, and nothing was dropped on a lamp (11264, 10 Nov 12:17:49: "Step three: let me see your face…", 8 s before the walk's own).
> - **The cost:** a reply opening with a step word, or with a start that may still become one ("S", "Step th", "Bước"), is held from the early first-piece cut (`onboarding::may_open_a_step`, judged again on the text so far), so the whole ask is read before it is said or dropped. An opening waits while it remains a possible step word's start: "Sure…" or "Stephen…" stops matching after its first letters and is cut early again as before. Once a whole step word is there, the opening waits through its first sentence, and the walk's own step lines take that same short wait.
> - **The limits:** the match is word overlap, not meaning, so a made-up ask that shares half its words with the line's ask stays. And a made-up ask split across two speech pieces drops only its first piece. Tonight's was one piece.
> - **Tests:** `onboarding::model_words_tests::a_made_up_ask_under_the_walks_next_step_word_is_dropped_with_it` and, through the real piece path, `second_provider::tests::a_step_word_opening_a_reply_in_the_walk_is_held_to_its_clause`.

## What it is for

A new lamp knows nothing: not where its person sits, not their name or
face, not what they would rather it did. On lamp-4ace a person had to guide
it for twenty minutes. Here the lamp leads that itself, by voice, right
after setup (#806), one short step at a time. It should feel like meeting a
new creature, not filling in a form.

## The steps

The installed core skill (`skills/onboarding/skill.toml`) owns the step order,
first and repeat notes, re-offer interval, nudge notes and answer counts, and
completion and coaching notes. The voice's coordinator owns the physical
checks, cancellation and interaction timing. Every line is the model's: each step begins as a written note in place of speech
(`ProviderInput::Written`, as the hello in [speaking-first.md](speaking-first.md)),
and only when the lamp is at rest (nothing heard, nothing owed, a provider
ready, not paused) and a face is in front of it.

| # | Step | The lamp | Ends when | Kept |
|---|---|---|---|---|
| 1 | `where_you_sit` | before its first ask, while it waits for a face, the lamp rises and looks for 80 s from the voice's first tick (`Onboarding::rising`, the same listening the step's own look uses), and with no face at all 20 s in it says once per voice start "Hi! I'm your lamp. Come sit in front of me, and we'll get to know each other." (`INVITE`, the walk's own line, said as it is with no chat asked (`own_line`); an `onboarding_invite` record; #5931: after a reset and app setup on lamp-52e6, 10 Nov, the lead was out of the camera's view and the walk waited silent for "Hey Lamp"); then it first opens the walk (its greeting and the count of steps, "Hi! I'm your lamp. Let's get to know each other. Four quick steps, just a few minutes."), then asks them to sit where they usually sit and look at it; that intro is said once a walk, and every later ask of the step (nobody there for 30 s, the pause, a restart mid-step) says only the step's short `reoffer` line. The intro counts as said only when its turn was heard: the coordinator reports how it played, as it does an invitation's, and only whole (or played through with a gap) keeps `opened`; cut, or never said, the next ask says the intro again, and after three such asks it is kept as said anyway, so it is never repeated forever (`onboarding_opener` record, the Reviewer-lead's P3 on #4095). Never said (none of it played), the step is asked again at once, with the intro, while it goes on, as how you sound and giving way offer an unsaid invitation again; cut, the first cut only, it is asked again fresh, with the intro, once what cut it is known, words or not, and said again once, after the answer: the walk is told the turn was cut at the moment it is, before any words, so it waits for the voice's own verdict. Cut by a sound with no words (lamp-52e6, build 11372, 10 Nov: a wordless cut-in stopped the intro after 100 ms and the step ended on the face, so nobody heard the count of steps), that is the voice's fixed line for the cut-in ("Um, excuse me, did anyone say something?", `LAMP_CUT_IN_WORDLESS_ASKS`; `Onboarding::lamp_words`, an `onboarding_opener` record with `"cut_wordless":true`). Cut by words (someone spoke over it, or a noise heard as words: on lamp-52e6, build 11696, "And you're late." was answered and the step ended on the face, #6217), that is the person's line, heard after the cut or already before it (`Onboarding::heard_line`, a record with `"cut_words":true`). Either way the fresh ask waits for a face and 3 s of quiet like any step start, so the chat's answer plays first, then the intro; the re-said intro cut again is never said a third time (`"asked_again"` in the record, jarvis's P3 on #4120). A touch stop or a privacy change gets neither: the step goes on from what the eyes see, and the intro waits for the step's next ask (the Reviewer-lead's P2 on #6043). A redo of the whole setup is a new walk, so it opens with the intro again; a redo of this step alone says the short line | the eyes' largest fresh face (`humans/faces/tracked`) is at least 0.14 of the picture's height with its centre within 0.35 of the middle (the lead's chair at about 1 m, row 10 on lamp-52e6 on 21 October, gave size 0.15, x 0.05, y -0.26: a seated person is a little high in a lamp's picture), held 3 s while the head is still and no hand is on the lamp (every head joint, `base_yaw`, `head_pitch`, `head_roll` on `body/joint_states`, within 6 counts of its goal and slower than 25 counts a second, or trailing the body's own move of those goals (within a second of the goal's last change, between where the move began and the goal give or take 6 counts, and not turning away from it): its own gaze ramps the goals while it listens and speaks, and that is the lamp looking, not someone moving it; a joint past the goal, behind where the move began or turning away is moved by something else (8080 on lamp-52e6 failed the step at 60 s in 2 of 5 walks with a good face held, #4034); `body/hand` not pushed; each reading fresh, within 0.7 s; any motion, or a reading stale or missing once there is any sign of a body, starts the 3 s again, and a hand not freshly released counts as still there. Any sign stays: either topic present at all (fresh, stale, unparseable, or a read that failed) or any `body/` topic or declaration on the bus. Only a lamp with no body at all goes without that gate): done, and the lamp says so. While the step is led the voice tells the body it listens between turns (`Onboarding::looking`), so the body's gaze turns the head to the face in small corrections, as a creature looks at someone, before anything is asked of the person. Short of that, after 8 s of quiet, one note (only one, ever) says what is missing: no face, or "move me closer to you" / "turn my head toward you until I'm facing you", each with "or stay as you are". "Turn me" waits until a face big enough has been in view, looked at, for 5 s: the lamp asks to be moved only when its own look still has the person off the middle. After that note any face held 3 s the same way is done where it is, its framing kept: a person sitting beside the lamp (row 10 on lamp-52e6, the face at x 0.12, y -0.63) would just say "there's fine". After 60 s: failed, and the lamp says they can turn it toward them any time | the framing (size, centre) |
| 2 | `who_you_are` | asks what to call them; after a clear yes, `remember_my_face` ([eyes.md](eyes.md)) when the voice has it (`LAMP_EYES_WHO_SOCKET`, and eyes that recognise); without it, the name only, never `remember` | a name heard ("call me …", "my name is …", "I'm …", "I am …", "it's …", "that's …" when the next word is written with a capital, so "That's Walter." is a name and "That's awful." or "That's close, it's Wally." (Wally, by its "it's") are not, or a name alone, one or two words and no question) and then a yes ("yes", "that's fine", …, and "no problem", "I don't mind", "of course", "go ahead", whose no word is no no, when the phrase leads the line or the line is four words or fewer, so "I'll go ahead and sit down" is no yes; #3883, a tester's 7071 lamp took 5 minutes on 27 October) heard after it, a yes being only a short, firm answer that asks nothing, as the hello's is (four words at most, or led by a firm "yes", "yeah", "yep", "yup", "sure" or a yes phrase; never a line with "?", one asking to hear it again, or one that puts it off: on a tester's lamp-0c4e on 3 November "okay" in a question was taken as the face's yes and no face was kept, #5139; test `with_a_face_to_keep_a_question_is_no_yes_to_the_face`): the walk ends the step itself, but only on a lamp that keeps no face (no `LAMP_EYES_WHO_SOCKET`); with a face to keep, that yes is most often the face question's, and the step ends when the face is saved (below), by the model's report, or with no yes at all 30 s after the name or the latest words either side said since (`NAME_WAIT_US`: a face already known is never asked or saved, so no save comes; lamp-52e6 on 6 Nov 13:45, a redo, waited silent; test `a_redo_with_a_face_already_known_ends_on_the_name_and_says_the_last_line`), or 15 s after the latest yes with no face saved, once the room has been quiet 3 s (`FACE_SAVE_WAIT_US`, timed from the latest yes since the first is often the name's "Marie, right?", or from the lamp's own latest words when they came after it, so its "Shall I?" is never cut off before it is answered: on lamp-0c4e on 3 November the wait ran out while it was, #5139, test `with_a_face_to_keep_the_wait_runs_from_the_lamps_latest_words`; `START_QUIET_US`: a refused save, the eyes away), done with the name only; with a face to keep, a no after the name never ends the step or takes the name back: like a yes it restarts that 15 s wait, so a no to "Marie, right?" waits for the new name (a line that names someone, "No, it's Mary.", corrects it), and the face's no, of any length, ends it done with the name only once the wait and the quiet are over (lamp-29e7, 28 Oct, ended on the yes with no face kept; the Reviewer-lead's P2s on #3992) (`onboarding_heard`; row 10 on lamp-52e6, 21 October: named and agreed, never reported). The read-back is the exception (#5669): with a face to keep, the walk reads the lamp's own words since the person's last line (`Onboarding::lamp_words`, in memory only, never recorded), and when they read back the latest name the person told (`is_read_back`): a question holding that name, as said or spelled, that asks whether it is right, in whatever words the model uses ("Walter, did I get that right?", "Did I get that right, Walter?", "Is it Walter?", "Is that the name you want me to know you by?"), read in the asking sentence itself (a ':' or ';' ends a sentence too, so "Let me say it right away, Walter: is that short for anything?" is no read-back): "get", "got", "hear" or "say" then "right" (never "right here", "there", "now", "away" or "back": "Walter, I got you right here, shall we start?" is no read-back) or "correctly" straight after, with only "that", "it", "you", "me", "the/my/your name" or the name between ("Got it, Walter, are you sitting right in front of me?" and "let me get this right: …" are no read-back, Jarvis's P2 at `d76f2960`), "is that right" or "is that correct", a last "right" or "correct" but never "all right", "the name you", or "is it" and the name (`asks_if_right`). A cue word elsewhere in the line ("All right, Walter! Is that short for anything?", "are you sitting right in front of me?", "Is that the name of someone in your family?", "what's the correct way to say it?") is no read-back (Jarvis's P2 at `651c9dba` on #5677), and not the face question (`known_faces::said_back`, the rule the setup face save's read-back uses), only a yes to it, the same short, firm yes as above, confirms the name. The name is only ever the person's own, never a word of the lamp's, so "Walter. Sorry, did I get it right?" or the letters read back keep Walter. A no to it ("No. That's not right.") takes the name back, its ids too, and lets the face wait go; a line that names someone ("No, it's Mary."), or spells a name ("W a l t e r.", read as the word it spells, #5564, by the one reader the spelled-name note below uses, `spelled_name_in`, so the name the note dictates is the name its yes confirms: "It's W, A, L, T, E, R.", "It's spelled W A L T E R.", "Sorry, it's W A L T E R.", "No, it's W A L T E R." and "Walter, W A L T E R." are Walter, "Jane, J A Y N E." is Jayne; letters alone it refuses, a digit among them or more than 20, are no name; Jarvis's P1 on #5695), is a new name, read back afresh and confirmed by its yes; any other answer, or none at all, leaves it unconfirmed (tests `the_read_back_is_any_question_asking_if_the_name_is_right`, `a_spelled_name_after_a_no_read_back_and_yes_keeps_the_name`, `a_spelled_name_read_back_in_any_words_is_the_one_kept`, `the_note_and_the_read_back_read_one_spelled_name`). A question holding the name that asks something else ("Walter, lovely! Is that short for anything?") is no read-back: a no to it takes nothing back, and the name ends as one never read back (test `a_question_holding_the_name_is_not_the_read_back`; the Reviewer's, the Reviewer-lead's and Jarvis's P2s on #5677). A step that then ends by the waits, the 90 s give-up or the model's `done`, with no face saved, ends `later`, not done: the walk's later line ("No problem, we'll try that one later."), nothing about the name, no `face_again`, and the whole step offered again after the walk ("Earlier we didn't get to your name. Let's try it now.") by the `later` rules (`onboarding_heard` with `"name_confirmed": false`). A name never read back ends as before. Played on a lamp before (#5669), "My name is Walter.", "Walter, did I get that right?" and "No. That's not right." still ended it done with the then "Got your name" line (tests `a_no_to_the_read_back_takes_the_name_back`, `a_read_back_never_answered_is_no_name_known`, `a_yes_to_the_read_back_keeps_the_name`). On a lamp that keeps faces, an end done with the name only (that wait, the 90 s give-up with a name heard, or the model's `done` with no face saved, each only with the name confirmed or never read back) says one line of the walk's own at once, before the next step: "Thanks. I'll remember your name, and things for you, once I've seen your face." (`skill::NAME_ONLY`; it was "Got your name. …" until #5669, a claim not done, as with no face saved no owner is set and the record says `"name_kept": false`), since a conversation with nobody known in view keeps nothing, and the face is asked for once more after the walk ("The face asked for once more", below; #5139). The word after "I'm" and the others is no name when it is fine, good, okay, ok, not, sure, here, ready, sorry, just, back, busy, tired, that's, you, it, did, got, me, my, the, what, one, great, cool, nice, lovely, awesome, the lamp's name ("lamp") or a yes or no word (yes words include "yup", "exactly", "perfect", "uh-huh", "mm-hmm" and "mhm", and "you got it", "that's it", "you did" and "that's me" are a yes to the read-back alone, never a consent nor any other step's yes, so "That's it, forget it." is no yes to face expressions (test `the_read_backs_yes_phrases_are_no_consent_to_face_expressions`, the first builder's P2 on #5677), "you got it" and "you did" only as the whole answer, after yes words alone ("Yep, you did.") or followed by "right" or "exactly", so "You got it backwards." and "You got it mixed up." are neither yes nor no, so the common answers to the read-back confirm the name and are never kept as one: test `the_common_answers_to_the_read_back_confirm_the_name`, the first builder's P2 on #5677; "wrong", "incorrect", "uh-uh", "mm-mm" and "nuh-uh" are no words, so "You got it wrong." and "You did it wrong." stay a no, the Reviewer-lead's P2 on #5677, while "You didn't." and "That isn't it." are neither and leave it unconfirmed; to the read-back alone any "…n't" (also written without its apostrophe: isnt, wasnt, didnt, doesnt, arent, dont), "not" or "nah" is a no wherever a yes word sits, so "That isn't right.", "Yeah, that isn't it.", "That isnt right." and "Nah, isn't." take the name back, "Yes, you didn't miss a letter." asks again, and "I didn't catch that." still only asks to hear it again; a "…n't" word is never a name, the Reviewer-lead's P2s and P3s on #5768); a name alone also never is what, huh, hmm, um, uh, hey, hi or hello. Without a face to keep, a no after a name takes it back. The model's `setup_step` call is a second way in, as soon as the name (and the face, if asked) is settled. Each `setup_step` call is a journal line with its step, outcome and answer ("lamp-voice: onboarding: setup_step step … outcome …: noted" or "refused (…)"), and a report the walk does not take says which step is led; a name heard and a no that takes it back are journal lines too, without the name (#3883). A face `remember_my_face` saves while this step is led is a third: the eyes' `ok` ends it as done through the same mailbox, so a chat that saves the face never leaves the step without an outcome (#3740, a tester's 7071 lamp on 27 October); a refused save changes nothing. With names checked, the first save in this step needs the name said back and a plain yes to it, or the name spelled after the lamp asked them to spell it, and a name not heard is kept as they spell it then ([eyes.md](eyes.md), #5140); a save refused for that changes nothing either. A face saved before this step is asked (while an earlier step is led, as on that 7071 lamp, where the name was told and the face kept while `where_you_sit` was asked) ends it as done when it comes up, without asking it, and the record says `"before_asked": true` (#3640). That is the evidence the HOLDs on #3640 asked for: no heard words do it, so a short answer to an earlier step ("Like this", "My desk", "I'm sitting") never counts as a name. The walk keeps only a flag, in memory, never the name; a face `forget_my_face` forgets, or a "forget everything" that forgot the face too, a redo of the walk or of this step, or a voice restart lets it go, and the step is then asked as before. Nobody is known yet in this step, so every save there is the room's: a visitor's "remember my face" during it ends the step too, which the scope can't tell apart (the Reviewer-lead on #3746). The walk's record names it (`onboarding_face_saved`), and with the nudge on its `onboarding_nudge` line says `"reported": false`, since the model made no `setup_step` call. A name heard with no yes is done, not failed, at the 90 s give-up, unless it was read back and got no yes (above: `later`). The walk keeps no name itself: its record says `"name_kept": false`, as the model's own call keeps none. A face saved while the walk has not yet ended this step (it has no outcome in the onboarding file) keeps the name it was saved under in that person's own memory, "Their name is X." (`remember::keep_name_with_face`, [memory.md](memory.md); the onboarding forgets report, 30 Oct), forgotten as any kept thing of theirs. Once the step has any outcome (done, skipped, failed, `later`, not available), the file stays but the walk is past it, so a `remember_my_face` after that, by anyone, keeps no name (the Reviewer-lead's P3 on #4530); a `later` step offered again after the walk keeps none either. A lamp that keeps no face keeps no name. This reading is for the nudge off: with the nudge on (`LAMP_ONBOARDING_NUDGE`), the step ends only through the nudge's own path, where the name is asked back and kept on a yes (`onboarding_nudge`, `"name_confirmed": true`). The two never both end it (the first builder on #2526) | the face in the eyes' people file, when asked and agreed; and the name saved with the face that ended this step, as `owner` in the onboarding file (#4118: who set the lamp up, named by default with `LAMP_PERSON_NAME_BY_DEFAULT` on a lamp with no typed name), gone on any face forgotten by voice, within 10 s once the eyes no longer know them (the app's face removal too), a whole redo or a reset, and moved to the new name when the person renames that face by voice (`replace`, `onboarding::owner_renamed`, [second-voice.md](second-voice.md)), only when the eyes answer that the face they replaced was exactly the owner's (`"replaced"`, [eyes.md](eyes.md); eyes without it move nothing); and, with a face saved, "Their name is X." kept in that person's own memory until they forget it; otherwise nothing |
| 3 | `how_you_sound` | the core onboarding skill requests a short prompt, exactly "When you want me, start with 'Hey Lamp'. When I stop talking, give it a try." (#4080); after a miss, one reminder, "I didn't catch that. Try once more when I stop talking." | teaching (#4080, `THREE_CALLS` false): one accepted call (heard by lamp-name at 0.95 or more, or by speech to text as the name alone, #3923) is done, said with `near_done`; two prompts with none accepted, a call missed or none heard: failed, said with `near_failed` (the lead's rule, 9 Nov: one reminder, then the walk moves on, never `later`); no bar is written (an old one is removed, so the near rule keeps its default) and no sentence is asked. PARKED (`THREE_CALLS` true): the name part: three accepted calls (each heard by lamp-name at 0.95 or more, or by speech to text as the name alone, #3923) make a bar and its file is written; five prompts can't reach three, or the calls spread over 10 dB: no bar. Then the sentence part, whose outcome is the step's: a line heard with words, said close, its words covering it: done; short of that, coached once ("a little louder" or "a little closer"), then done or failed | the prompts and accepted tries (`rise_db`, `score` when lamp-name heard it, `heard_by`: `name` or `text`); the bar in `/var/lib/lampOS/voice/near-call.json`; the sentence's prompt count only |
| 4 | `touch` | says exactly "Pet the top of my head." (see "Exact lines" below), then stays quiet | a head-pad touch from Controls (`controls/touch`, `lamp_msgs/TouchEvent` from `controls`, `source: head`, enabled; `lamp-controls --touch`; a pet's first contact is one) after the ask: done, said "Mmm, that feels nice.", and for 6 s after the latest touch felt (`PET_RESPONSE_US`) the walk steps aside: `onboarding/pending` says `walk: false` and the next step waits, so Head pat wiggle plays its pet response (#4080). Short of that, after 8 s of quiet, one reminder, "Gently, on top of my head."; a reminder not yet said 20 s after the ask (`TOUCH_REMIND_BY_US`) is said after 3 s of quiet, since room noise can keep 8 s from ever coming (lamp-52e6, 9 Nov); 60 s after the ask with no touch felt, once the reminder has been said and heard out 8 s (`TOUCH_REMIND_HEARD_US`; no reminder is said after 62 s), or at 70 s (`TOUCH_REMIND_GRACE_US`) if it never could be: failed, said with `touch_failed`, and the walk moves on (#4080, the lead's rule, 9 Nov; it was `later`, #3996); the rest of this cell is the rule before #4080: 60 s after the ask with no touch felt: `later`, said with the `later` line (#3996). Either end is said (`touch_done`, or the `later` line) before the next step is asked. The model may only skip it. Not available without the voice's bus (`LAMP_BUS=on`) or the subscription to `controls/touch`; the base strip stays off (#1891) | the outcome only |
| 5 | `privacy` | led first, before step 1, whenever it is available (see "Physical privacy step" below); the core onboarding skill requests a short invitation naming the verified switch location | an invitation begun, a fresh physical close (even while it is said), the voice's verified microphone cleanup, then a fresh same-source open and normal readiness; with eyes that give receipts on the bus, also their receipt that the camera closed for this close (#1802) | bounded attempt evidence and completion identity |
| 6 | `giving_way` | the core onboarding skill requests a short invitation, exactly "Hold my base with one hand. With the other, tilt my head gently to one side. Let go when I say so."; a second try's is `give_again`, "I didn't feel my head move. …" (#1800, below). A push is answered at once ("That's it, now let go."), and a minute with none a few seconds in is prompted once (#3702) | from the invitation's start to a minute after its playback, the body says a hand pushed it, a head joint moved more than the body's `HAND_MOVED` (15 counts) from where it was asked to be with its goal held there, and then the hand let go: done; two invitations without that: failed if the body felt a push, `later` if it felt none (#3996); no body, or the keeper's pause while it is led: `not_available` | the outcome only |
| 6½ | `room_sounds` | only on a lamp with no privacy slide (`LAMP_PRIVACY_CONTROLS=no-slide`, exactly): asks exactly "May I notice music and laughter in the room? Nothing is recorded. Just say yes or no." (see "Room sounds" below); elsewhere `not_available`, unspoken | the model calls `setup_step`: `done` only after a clear yes, `skipped` for a no; never reported, `failed` after 90 s as any step | a yes alone, as `/var/lib/lampOS/consent/room-sounds.json` |
| 6¾ | `face_expressions` | only with `LAMP_FACE_EXPRESSIONS_ASK=on` (a lamp whose eyes read how a face seems): asks exactly "May I notice when people look happy or upset, so I can answer more warmly? A yes covers everyone at this lamp. I never say it aloud and keep no pictures. Just say yes or no." (see "Face expressions" below); elsewhere `not_available`, unspoken | `done` only after a clear yes, `skipped` for a no, `failed` after 90 s; a plain yes or no heard once the question was handed out ends the step by the walk itself (`onboarding_heard`, below), the model's `setup_step` a second way in | a yes alone, as `/var/lib/lampOS/consent/face-expressions.json` |
| 7 | `preferences` | asks about quiet hours and whether it may say hello, one at a time; keeps each as a rule with `keep_rule` (#813) when the provider worker has both `LAMP_MEMORY_DAYS=on` and `LAMP_MEMORY_RULES=on` ([memory.md](memory.md), "What a person teaches and corrects"); without either, or with the legacy memory, there is no `keep_rule` and the model keeps them with `remember` if it has a memory at all and says that is everything | both answers heard: the quiet hours (the first line with words after the question that is no hello answer and either names the hours, even asked or after a greeting ("Can you be quiet at night?", "Hi, quiet after ten at night please."), or is no greeting, no question and no request to hear it again or have it explained ("repeat", "pardon", "again", "catch", "explain", or a line led by "what"), whatever its words, so "Only when I'm sleeping." and "From ten to six." count; the question's own words, "quiet" and "hours", name no hours, so "What are quiet hours?" owes nothing and the real answer after it owes the hello; "No, please." is a no, not a yes, so it is the quiet hours' answer (none) and the hello follows (lamp-e82d, 29 October, #3530); or later a time, a part of the day but not one right after "good", so "Good evening, Lamp." is a greeting, "after"/"before", or any no word, "no idea" included, which counts as "none"; for the quiet hours only, an hour said as a word, "two" to "twelve", is a time too when a time cue is beside it (before it "from", "until", "till", "til", "to", "at", "around", "by", "between" or "past"; after it "o'clock", "am", "pm" or "thirty", words no question uses after a number, so "Which two to pick?", "What, two and three?" and "Can you say the two in the middle again?" owe nothing, while "Ten to six." counts by "to six"), so a line with one counts even with "again" in it, or as a question or after a greeting: "Quiet from ten until I wake up again." and "Can you be quiet from eleven?" owe the hello, while "Can you say that one more time?" doesn't, since "one" is no hour word (the hour one comes with "am", "pm" or "o'clock"), nor do "Which two questions?" and "What, ten?", whose number has no cue, nor a bare hour said again or after a greeting ("Ten again.", "Hi, ten please."), which the step's re-ask asks for again; and "Yes, any time from seven." still answers the hello (Reviewer-three's P2s on #4346 and #4384, Fourth's P3 on #4384)) and the hello (a line with "hello", "hellos", "hi" or "greet" and a yes or a no in it, "Yes, say hello", "Please don't greet me"; or a yes or a no once the walk's hello question has been handed out to be said, in a line that names no hours, where a line that greets takes only a plain yes, so "That's fine." answers and "Hi, I'm fine." doesn't; never a line with "?" or a request to hear it again or have it explained, so "Sorry, can you repeat that please" and "Please explain what you mean." leave the hello unanswered and the answer after them answers it (Fourth, on #4469's read; test `asking_again_after_the_hello_is_no_answer`). Nor a line that puts it off (`puts_off_the_hello`: "wait", "hold", "moment", "second", "minute", "slower", "first", "more", "check", "later", "maybe", "perhaps", "unsure" or "dunno"; "let me", "not sure", "don't know", "no idea" or "think about" together; or "what" with "mean": "Okay, let me think.", "No, tell me more first.", "Yeah, I don't know."), while "No, I don't think so." and "Yes, I mean it." answer; "please" alone is no yes, and "Please do." is one; once asked, the hello's yes or no comes from a short answer (four words at most: "That's fine.", "Okay.", "No thanks.") or from a longer one that opens with a firm "yes", "yeah", "yep", "yup", "sure", "no", "nope" or "nah", or a yes phrase ("Yes, any time from seven.", "Sure, until I tell you to stop.", "Of course, any time you like."), so "Okay, what does that mean." and "Please tell me more." leave it to the model (Reviewer-three's P2 on #4480; test `a_short_answer_or_one_naming_the_hello_answers_it`). On lamp-52e6 on 29 October room speech gave the quiet hours, the person's "Please stay quiet after 10PM each day." then took its "please" as the hello's yes, and the step ended with the hello never asked. A greeting or an opener, "Hello, Lamp.", "Hi, how are you?", is someone saying hello, not an answer: on lamp-52e6 on 27 October "Hello, Lamp." ended the step and the lamp asked again); the walk ends the step itself (`onboarding_heard`). Or the model calls `setup_step` as soon as it has heard the hello answer, before it says anything else (row 10 on lamp-52e6: asked and answered, never reported). The model asks only the quiet hours and answers each line in at most five words, never with a question: the hello question and the done line are the walk's own, owed lines said as soon as the lamp may speak (its answer over, nothing queued), never waiting for the person to speak again. The hello is owed once, after that first answer to the quiet hours with no hello answer yet, whatever its words, since the model never asks it (Reviewer-two's P2 on #4326: "Only when I'm sleeping." left the lamp silent until the give-up), and the step never ends on what is heard before its answer. It is handed out once the model's answer has come (its words), or 5 s after the line if it says nothing (`HELLO_WAIT_US`), so it follows the person's line within 8 s (the lead, after lamp-52e6 on 29 October: a long answer about a full rule list, then the hello ~15 s after the line). The hello said again because its turn played none of it waits for 3 s of quiet only when the person, not the lamp, spoke last; the done line whenever the step ends done, by its answers or by `setup_step` (lamp-29e7, 29 October, 8545: the quiet hours met a rule already kept, the model said "Already set — I'll keep quiet from ten each night on." and asked nothing more, and the lamp was silent until the person spoke again, the step ending done on that unrelated line with no done line) | the rules, in memory |

A placeholder is the step of a part another builder owns. It is recorded as
`not_available` and passed over without a word: repeated "that isn't ready
yet" in a row would
sound like a machine. Each is marked `PLACEHOLDER (#841)` in the code.

A step the model leads ends with `setup_step {step, outcome}`, outcome
`done`, `skipped` (they asked to skip it) or `failed` (it could not be
done; the model then tells them what to try later). `step` is optional:
left out, the report is for the step led now. Only the step being led is
taken, and only a step in the skill's `order` is ever led, so a report of
any other is refused and recorded (`onboarding_report_refused`), and
`redo_setup` of a step out of the `order` changes nothing and tells the
model so (#5499); the order it answers by is the installed skill's, read
once as the provider worker starts (`installed_order`), never on each redo.
`where_you_sit` is done only by what the
eyes measure, `touch` only by what Controls feels, and `how_you_sound`,
`privacy` and `giving_way` only by their measured evidence: the model may
only skip them, and the worker refuses any other
outcome with words it can say. Neither function names a step or a number
of steps, in its words or in an enum (#5499: on lamp-52e6 on 6 Nov, told
the walk's steps, the model asked two steps out of the walk at 13:12 and
said "Step one is done: I know where you sit. Now the second step" at
13:26). The model learns a step only from the line the runner gives it
for the step led now; a step whose note calls `setup_step` names itself
there. `setup_step`'s words tell the model that the runner says each line
itself and counts every try: it never names, numbers, announces, explains
or asks a step itself, never says what is done or what comes next, and
never counts calls (lamp-29e7's re-test, 29 Oct: with the runner's calls
unheard, the model said "That's twice now", "that's three", and led a
"touch" step of its own while how you sound was still led; test
`onboarding::tests::the_model_is_told_no_step_and_no_count`,
`tools::tests::the_worker_tells_the_model_of_no_step`).
`setup_step` for `preferences` answers the model that it was the last
question: at most five words, never a question, since the walk says the
done line (`preferences_reported_tells_the_model_no_more_questions`); the
five-word cap on every preferences answer is in that step's own note.
Never reported, a step is failed after 90 s once the room has been quiet
for 20 s, and the walk goes on.

**`later`: a step nobody tried (#3996, the first builder's yes).** A first-time
person who says nothing usually didn't understand, so a step that ends with
**no attempt** is `later`, not `failed`, and the lamp says one exact line,
the skill's `later`: "No problem, we'll try that one later." `failed` stays
for a step that was tried and didn't work, and still says what to try. Only
the voice's evidence decides it, never the model (`setup_step` takes no
`later`):

| Step | No attempt means |
|---|---|
| `who_you_are`, `preferences` | no line with words heard in any of its asks (`Onboarding::heard`, `heard_line`) |
| `how_you_sound` | no name heard in any call prompt, by the detector or by speech to text alone (#3923), no sentence line, and no call already kept. The name part's end says nothing; a name part short of a bar says `near_failed` at the step's end, after the sentence's `sentence_done` or `sentence_failed`, and never when the step ends `later`, so a silent step says only the `later` line (Seventh's P3s on #4192, the Reviewer-lead's P2 on #4269) |
| `touch` | no touch felt: its 60 s give-up was `later`; since #4080 it is failed, said with `touch_failed` (as is `how_you_sound` with no call heard) |
| `giving_way` | no push said by the body (`body/hand` pushed) in either try, while the step is led, inside a try's minute or not |
| `privacy` | no switch close seen in either invitation (it was `skipped`) |

`where_you_sit` is unchanged (a face held in view is an attempt), and so are
`room_sounds` and `face_expressions`, where silence is a no that leaves each
off. The attempts seen are kept in `progress.json`'s `tried` (step names, until
the step ends), so a voice restarted after a push or words still ends that
step `failed`, never `later`; an older voice ignores the field. **On file, an older build still reads it:** a build from before `later`
has no such outcome, and its storage refuses a file it can't parse, so a
lamp the updater put back (#2810) would never go on with onboarding until a
redo. A `later` step is written as the outcome that build gave such a step
(`skipped` for privacy, `failed` for every other), with `"later": true`
beside it, which that build reads past; this build reads the pair back as
`later` (`onboarding::steps_file`). Its `later_offers` and
`offered_at_unix_s` are read past or defaulted the same way. **Offered again:** once the walk is over, never inside another step,
with someone in front and the room quiet, as a `not_available` step is: first
`later_after_s` (1800 s, the same sitting) after the walk's last outcome, then
once more `reoffer_after_s` after that offer. Each is counted in the step's
`later_offers` in `progress.json`, kept through an offer that ends
`not_available` (an invitation left unsaid). Such a step's next offer, as a
`not_available` step's is, counts too, and past two it is never asked again
(the first builder's P2 on #4012), so the cap holds. The re-offer
opens with one exact line naming the step, the step's `later_reoffer` ("Earlier
we skipped saying 'Hey Lamp'. Let's try it now.", the first builder's P2 on
#4012), then its `reoffer` note, in one go with no yes or no to judge; a file
without a `later_reoffer` says only the `reoffer`. Its own tries are given back (giving way's two, privacy's
two invitations, and how you sound's prompts). A re-offer that is tried and
done is `done`. One left silent again stays `later` with its count and says
the `later` line; the last one's silent end says instead "That's fine, you can
redo the setup later. Just ask me to redo the setup." (`skill::LAST_LATER`, in
code: a new key would be refused by an older build reading the file), since
it promises no later. A re-offer dropped by the keeper's pause or by nobody
there for 30 s **before it was asked** (only its naming line out, or not
even that), with nothing tried in it, is given back
(`Onboarding::drop_led`, Seventh's P3 4 on #4192): its count goes back to
what it was, and its date stays the drop's, so it comes back at its usual
spacing from then (`later_after_s` for the first, `reoffer_after_s` for the
second), never at once and never spent on an offer nobody had. Once asked
it stays spent: walking away from an ask is an answer, and giving that back
would re-ask every `later_after_s` with no cap (the Reviewer-lead's P2 on
#4311). After two
re-offers it stays `later` for good, so it never nags. "Redo the setup"
still redoes everything. **A `later` step counts as not done** in #3530's rows
and the onboarding quality row. Nobody in front of the lamp for 30 s: the step being led is dropped and
asked again when someone is back. The keeper's pause
([keeper.md](keeper.md)) stops it the same way: nothing is begun while
paused, and the step being led is asked again afterwards.

**An owed line whose turn played none of it is said again.** Every line the
walk owes (how a step ended: the `later` line, the last offer's line,
`touch_done`, `sit_done`/`sit_failed`, the call's and the sentence's ends,
privacy's and giving way's results, `preferences`' hello question and done
line; a re-offer's `later_reoffer` and `reoffer`) is bound to its turn as the intro is (`Onboarding::bind_opener`),
and its delivery comes back through `invitation_finished`. Ended with none
of it played (`Unsaid`: never said, or a sound took the turn before its
audio began; on lamp-52e6 on 29 October a room sound took a re-offer's
`later` line 0.46 s in, and the walk said no closing line), it is owed
again and said once the room has been quiet `START_QUIET_US` (3 s), or at
once when it is `preferences`' hello and the lamp, not the person, spoke last (`lamp_spoke_last`), at most
`MOST_UNSAID` (2) times in a row (`onboarding_note_unsaid` record,
`said_again`). Not when any of it played (cut or whole), not over a newer
owed line, and not once the walk has moved on: a step's own line only while
that step is still led as it was, a line between asks only while nothing
has been asked since (`Onboarding::still_owed`).

**A step's first note never said is asked again at once.** Every step's
first note (its ask: "What should I call you?" and the rest, not only
`where_you_sit`'s intro) is bound to its turn the same way. Ended `Unsaid`
(lamp-52e6, build 10507, 14:57:20: `who_you_are` asked, its turn retired by
a room line heard as no words, and the walk waited the 90 s give-up in
silence before asking again; stable 10467 did too), the step is asked again
as soon as the lamp may speak and the room has been quiet `START_QUIET_US`,
`MOST_UNSAID` (2) times at most, only while that same ask is led and
no words have been heard since that ask, even with nudging off
(`Onboarding::first_note_finished`, `onboarding_note_unsaid` with
`"first": true`). A line with any letter or number counts; an empty or
punctuation-only line does not. Words already heard go through the normal
answer path, without a re-ask claiming nobody has spoken. Any of the note
played, it is not asked again; the step gate and the 90 s give-up of a heard
ask are as before.

## Installed walk data

Voice reads `/var/lib/lampOS/skills/onboarding/skill.toml` once when its service
invocation begins, before opening audio. The same immutable definition is used
by every walk and mute/reopen cycle in that invocation; conversation turns do
not read the file. A later skill-only install, edit, or restored missing file
needs an operator-managed Voice restart to activate it. The updater installs
product skill files before restarting changed binaries, so the initial binary
and data rollout has the data in place first; a skill-only update deliberately
does not restart Voice.

The manifest must be a regular file, not a link, at most 65,536 bytes; a FIFO
never waits for a writer. It must be enabled and `kind = "core"`, with the
`onboarding` core grant and checked `[onboarding]` data. Missing, unreadable,
disabled or invalid data disables this service's automatic walk and invitations and emits one fixed
journal diagnostic. There is no built-in word or order fallback. Physical
privacy waiting, microphone cleanup and the onboarding storage owner still
run. Existing `setup_step` and `redo_setup` provider tools still follow
`LAMP_ONBOARDING` and its file setting; they are not removed by this failure.
Repair the file and restart Voice to recover the automatic walk.

With `LAMP_SECOND_WHILE_THEY_APPLY=on` (#6218, off unless set), the second
route offers `setup_step` only while the walk is under way, as the
coordinator tells the worker with each turn; `redo_setup` is offered as
before, and a late `setup_step` still reaches the walk's runner by its name
([switches.md](switches.md)).

`order` names the walk's steps, each a stable step ID at most once, and must
hold `where_you_sit` and `who_you_are` (the shipped order is just those two,
#5499); `steps` provides `first` and `reoffer` notes for all nine IDs. The
walk follows `order` alone: adding a step back means adding it there. When
the last step in `order` ends, each step out of it with no outcome yet is
kept `not_available` (journal `"why":"parked"`), so lamp-update's and
the journal keep's (`lamp-journal-keep`) check of all nine, not just the
`order`, sees the walk over, old updaters too. The same is done as the
progress is loaded, so a lamp that ended every step in `order` on a build
without it is filled at the next start (test
`a_two_step_walk_ended_before_parking_is_filled_at_load`). Re-offers search
only `order`, so none is offered again (test
`a_two_step_walk_ended_keeps_all_nine_and_offers_no_parked_step`). `reoffer_after_s` is 1 to 31,536,000
(the shipped value is 86,400), and so is `later_after_s` (shipped 1,800). Only `who_you_are` and `preferences` may have a
`nudge`, with `words` and `after_answers` from 1 to 8. `where_you_sit`,
`how_you_sound`, `touch` and `giving_way`, and no other step, may have a
`skipped` line (#3769, "Exact lines" below); without one, as in an older
updater's built-in file, the skip is said by nobody. Every note is 1 to 900
bytes with no control characters. Only the privacy step's notes have one
`{location}` slot, and only `words.who_confirm` has one `{name}` slot; other
notes have no slots. Consent remains a code-checked mechanism: both `first`
and `reoffer` for `who_you_are` must retain the exact clause
`only after a clear yes call remember_my_face`; both notes for `room_sounds`
and for `face_expressions` must retain `done only after a clear yes`. Voice's installed-file loader and
Skills loading/packaging reject a missing or altered clause. Surrounding
words remain editable. The shipped notes are unchanged. The privacy notes
fit a 1,024-byte written turn with the
verified location's maximum 160 Unicode characters. An expanded name
confirmation over 1,024 bytes is omitted, without cutting the name or claiming
it was confirmed. Filled data is never interpreted as another slot.

`[onboarding.words]` requires `sit_no_face`, `sit_closer`, `sit_turn`,
`sit_done`, `sit_failed`, `who_again`, `touch_remind`, `touch_done`,
`touch_failed`, `later`, `privacy_done`,
`privacy_done_camera`, `privacy_failed`, `near_again`, `near_missed`, `near_done`,
`near_failed`, `sentence_first`, `sentence_louder`, `sentence_closer`,
`sentence_again`, `sentence_done`, `sentence_failed`, `give_again`,
`give_done`, `give_failed` and `who_confirm`. Unknown or missing data fields are refused,
except #3769's `touch_done`, `touch_failed` and `give_again`, #3702's `near_missed`,
`give_felt`, `give_prompt` and `give_more`, and #3996's `later` and
`later_after_s` (1800 s without it), which are optional: an
older updater's `install` writes its own built-in onboarding file without them,
and the walk still runs, saying what it said before (no line at a touch's end,
the first invitation again on a second try; Reviewer-two's P2 on #3781).

Skills uses the same validator when loading or packaging this core skill.
Changing order or words cannot add a mechanism, grant physical authority,
remove privacy's priority or change proof, timeout and cancellation rules.
The shipped data reproduces the previous notes byte for byte (the order is
the two-step walk since #5499), except the measured steps' lines, which are exact sentences since #3769
("Exact lines" below); `onboarding/legacy_words.rs` is a test-only oracle,
absent from production.

### Exact lines (#3769)

Where you sit, how they sound (the call and the sentence), touch, privacy's
result and giving way say lines written once in the skill, each note
`(Say only this, nothing before or after it: "…")`, so the model never words
them itself (how they sound's sentence prompts are said by the route,
never the model, below); the steps the model leads (who you are, room sounds, face
expressions, preferences) give it each line to say exactly, in the step's own
note, so no new skill key is needed. No line says the arm or another step's
words (`no_step_says_another_steps_words`). Each
step has what to do, what to do when it didn't work, and that it worked,
said before the next step's invitation:

| Step | What to do | Didn't work | Worked | Gave up |
|---|---|---|---|---|
| `touch` | `first`: "Pet the top of my head." (`reoffer`: "Pet the top of my head.") | `touch_remind`: "Gently, on top of my head." | `touch_done`: "Mmm, that feels nice." | `touch_failed`: "That's okay. You can pet my head any time." |
| `where_you_sit` | `first`: "Sit where you usually sit, and look at me.", which the walk opens, the first ask of a walk only, with its intro and step word: "Hi! I'm your lamp. Let's get to know each other. Four quick steps, just a few minutes. Step one: sit where you usually sit, and look at me." (`in_language::Counter`); `reoffer`, any later ask in the walk (the intro is said once a walk, kept as `opened` in the progress file so a restart doesn't replay it; a redo of the whole setup clears it): "Sit where you usually sit, and look at me."; `later_reoffer`, said in its place on a later visit (the step is never `later`): "One more thing: sit where you usually sit, and look at me." | `sit_no_face`: "I can't see you yet. Look at me for a moment."; `sit_closer`: "You're a little far. Move me closer to you, or stay as you are."; `sit_turn`: "I can see you at the edge of my view. Turn my head toward you until I'm facing you, or stay as you are." | `sit_done`: "There you are. I can see you." | `sit_failed`: "No problem. You can turn me toward you any time." |
| `how_you_sound`, the call | `first`/`reoffer`: "When you want me, start with 'Hey Lamp'. When I stop talking, give it a try."; `near_again`, the prompt after an accepted call, PARKED with the three calls (#3702): "Got it. Say 'Hey Lamp' once more." | `near_missed`, the one reminder after a call not caught (#3702, #4080): "I didn't catch that. Try once more when I stop talking." | `near_done`: "That's me! Say 'Hey Lamp' whenever you need me." | `near_failed`, at the step's end: "No worries. Just say 'Hey Lamp' whenever you need me." |
| `how_you_sound`, the sentence (PARKED, #4080) | `sentence_first`: "Now say any sentence to me, the way you'd talk to me." | `sentence_louder`, `sentence_closer`, `sentence_again`: "Say another sentence from your seat, a little louder." and the like | `sentence_done`: "Got it, I hear you well from there." | `sentence_failed`: "I couldn't hear you well enough this time. I'll get used to your voice as we talk." |
| `privacy`, its result | (its invitation: "Find my privacy switch {location}. Close it, then open it again.") | (a second invitation) | `privacy_done`: "Got it, the switch closes my microphones." (`privacy_done_camera`: "… and my camera.") | `privacy_failed`: "The switch check didn't finish. You can try it again later by redoing the setup. Just ask me to redo the setup." |
| `giving_way` | `first`/`reoffer`: "Hold my base with one hand. With the other, tilt my head gently to one side. Let go when I say so."; `give_felt`, at once on a try's first push: "That's it, now let go." | `give_again`, the second try's invitation within the walk (a re-offer later opens as the first): "I didn't feel my head move. Hold my base with one hand. With the other, tilt my head gently to one side. Let go when I say so."; `give_prompt`, once, 8 s into a minute with nothing felt: "Hold my base with one hand. With the other, tilt my head gently to one side, then let go." (it ends like `give_more`: `give_felt` plays once a try, so a push after this prompt gets no "now let go") | `give_done`: "Got it, my head moved with your hand."; `give_more`, each push let go too soon: "A little more, then let go." | `give_failed`: "I didn't feel my head move this time. That's fine, you can redo the setup later. Just ask me to redo the setup." |
| `who_you_are`, led by the model | `first`/`reoffer`: "What should I call you?" (then the name said back on its own for a yes, and, with `remember_my_face`, "May I remember your face, so I know you next time?") | `who_again`: "Sorry, what should I call you?" | no fixed line: the model greets them by name itself, and a fixed one would be a third greeting (#4151) | skipped or failed: "That's fine. You can tell me your name any time." |
| `room_sounds`, led by the model | `first`/`reoffer`: "May I notice music and laughter in the room? Nothing is recorded. Just say yes or no." | an answer it can't tell, asked once: "Sorry, was that a yes or a no?" | after its `setup_step`: "Got it, I'll notice music and laughter." after a yes, "Okay, I won't." otherwise | (90 s, `failed`, unsaid) |
| `face_expressions`, led by the model | `first`/`reoffer`: "May I notice when people look happy or upset, …? … Just say yes or no." | as `room_sounds`: "Sorry, was that a yes or a no?" | a plain yes or no is the walk's: the note tells the model to say nothing and call nothing, and the walk says "Got it, I'll notice how people look." or "Okay, I won't." (`FACE_EXPRESSIONS_YES`, `FACE_EXPRESSIONS_NO`, in the code, said by the route, never the model), so the line is said once; for any other answer the model calls `setup_step` and says the same words | (90 s, `failed`, unsaid) |
| `preferences`, led by the model | `first`/`reoffer`: "Are there hours when I should keep quiet? …"; then the walk's own "May I say hello when you sit down?" (`PREFERENCES_HELLO`, in the code), once the quiet hours are first answered | none: any first answer is the quiet hours' answer, so the model never re-asks and the hello follows its few words (the Reviewer-lead's P2 on #4346) | the walk's own, once the step is done (its answers heard or the model's `setup_step`): "All done! You can add more skills in the Autonomous app. Now, ask me anything." (`PREFERENCES_DONE`, in the code), "All done, {Name}!" when the walk kept the owner's name (#4080). With `LAMP_ONBOARDING_FIRST_TRIES=on`, the first time only, it goes on to name a few things to try (`PREFERENCES_DONE_TRIES`, #5316; "The walk's last words name a few things to try" below) | (90 s, `failed`, unsaid) |

Giving way's lines never mention sleep: the step never puts the lamp to
sleep (#3747).

The done line (`PREFERENCES_DONE`, and `PREFERENCES_DONE_TRIES` with first
tries on) is the walk's last line: said when `preferences` ends done, or
when the last step in `order` ends done, skipped or failed (#5499, Thirteen's
P2 on #5504: with `who_you_are` last, a no to the name or the face still
hears it). After a name-only end it follows `NAME_ONLY`.

**The walk's end is dated once, for the app** (#5812). The first done line,
once it has finished playing or been cut (#6353, the app went on while the
lamp still spoke), keeps when, in Unix ms, in the progress file
(`Progress::done_at_unix_ms`); until then `Progress::done_waits_closing`
says it waits. A done line never said (a turn never begun, a restart, a
redo, or said again too often) dates it at once. A redo of one step or of
the whole walk keeps it (`Progress::redone`), so a later done line never dates it again; a
factory reset wipes it with the file, so a new owner's walk is dated anew. A
walk set up before it was dated, or not yet ended, has none.
`onboarding/pending` carries what is committed on disk as `done_at_unix_ms`
(left out while unknown), and lamp-cloud tells the app once from it
(`onboarding.done`, [cloud.md](cloud.md), "Setup done, told to the app").
Tests: `onboarding::tests::the_walks_end_is_dated_once_and_kept`,
`the_walks_end_is_dated_once_its_closing_has_played`,
`a_cut_closing_ends_the_walk_at_the_cut`.

**Each walk step's end is dated, for the app** (#5979). A walk takes an id,
`Progress::walk_id`, the Unix ms its first step is asked. A redo of one step
keeps it; a redo of the whole walk clears it (`Progress::redone`), and its
first step asked sets a new one. A re-offer after the walk never sets one, so
a lamp whose walk ended before this build has none. Each step's end keeps
when, in Unix ms, beside its outcome (`Kept::ended_at_unix_ms`); a step parked
out of the walk's order has none. `onboarding/pending` carries the committed
`walk_id` and `steps_ended`: `[{step, outcome, at}]` of the four walk steps
(`where_you_sit`, `who_you_are`, `touch`, `how_you_sound`) that ended, in the
order they ended, with the walk's own outcome (`done`, `skipped`, `failed` or
`not_available`; never `later`, which is offered again). No names, no words.
lamp-cloud tells the app each end once (`onboarding.step`, [cloud.md](cloud.md),
"Each setup step, told to the app"). After the walk, the app's own pages (Try,
Add, Create, done) each get one line from the lamp (#6076, #6353,
`onboarding.page` and `onboarding.page_done`, [cloud.md](cloud.md), "The app's
onboarding pages, done on the lamp"). Test:
`onboarding::tests::the_walks_steps_end_in_order_under_one_walk_id`.

**A fixed line is said even when the chat is late.** These lines still go to
the model as a written turn, and on the second route a turn whose chat has
not begun in time used to end unanswered, the walk's line unsaid (lamp-52e6,
28 Oct 16:42, `how_you_sound`: three lines ended `chat round 1 had not begun
in 3000 ms; the turn ends unanswered`). Now a written turn whose note is the
fixed form, `(Say only this, nothing before or after it: "…")` with nothing
after the quote but `)` or a trailer that only forbids (` Do not …)`,
privacy's), says the quoted words as they are through the route's own speech
when its first round has not begun within the bound (journal: `the
onboarding line's own words are said`; `onboarding::fixed_words`), or when
that round fails before any word, whatever the error (lamp-52e6, 29 Oct
07:35: the model service out of credit answered HTTP 402 in 0.9 s, and
every `how_you_sound` prompt ended with nothing said; journal: `chat round 1
failed; the onboarding line's own words are said`). It is an
ordinary spoken reply to the coordinator, so the invitation's delivery
(`Whole`, `Gapped`, `Cut`, `Unsaid`), the yield to a person speaking and
the turn's bookkeeping are as for any reply. A line that asks the model to do
more (`who_you_are`, preferences, a confirm: "Ask exactly this … When they
have answered …") keeps the model path and ends unanswered (or failed) as before; so do
a person's line, a look and an add-on's quoted line.

**How you sound's sentence prompts are the walk's own, never the model's**
(#3769, lamp-52e6, 30 Oct 08:22, stable 8670: given the sentence prompt as a
note, the model said "The mornings are getting cooler now, wouldn't you
say?" in place of "Now say any sentence to me, the way you'd talk to me.",
and the voice still logged `how_you_sound prompt 1 played whole (sentence)`,
so the person was never asked for a sentence). Each sentence prompt
(`sentence_first`, `sentence_louder`, `sentence_closer`, `sentence_again`)
of the fixed form is marked as the walk's own when it is handed out
(`onboarding::own_line`, the note behind `(The lamp says this itself.) `).
The second route says a marked line's quoted words as they are and asks no
chat at all (`onboarding::own_words`; journal: `is the onboarding walk's own
line; its words are said, no chat asked`), told as `OwnWordsSaid`, so its
completion ends no refusal. Its delivery is that line's own playback: the
prompt counts as played, and its try window opens, only on its words played
whole or with a gap; one cut or unsaid is offered again with the same words
and spends nothing, as before. The Live route's model still reads the fixed
note after the mark. An older file's words not of the fixed form are not
marked and stay the model's. Tests:
`onboarding::near_flow_tests::the_sentence_prompts_are_the_walks_own_lines`,
`second_provider::tests::a_walk_owned_onboarding_line_is_said_in_its_words_and_never_asked_of_the_model`,
`onboarding::skill::tests::a_walk_owned_line_carries_its_exact_words_and_only_a_fixed_line_is_marked`.

**Every fixed line the walk begins is its own** (#5999: on lamp-52e6 the
model reworded or refused the walk's lines, and scene A's face question was
not said word for word). The coordinator begins the walk's notes through
`Onboarding::tick_line`, which marks every note of the fixed form
(`(Say only this, nothing before or after it: "…")`) as the walk's own line:
the intro and step one's ask, the steps' done, failed, skipped and later
lines, the walk's face question (`FACE_ASK`), the name-only line, the
closing. Each is said in its words with no chat, as the sentence prompts
above; its written note still stays in the conversation's history beside
the lamp's words, so the face question's yes still runs the setup save
(`Thread::names_window`): unlike a skill's exact line (#5777), it goes
through the provider, whose words reach the thread as any answer's. It is
marked once said in the owner's language (`in_language`); a fixed line with
no line in that language (the name-only line and the longer closings in
Vietnamese, for one) stays a note for the model to say in it, never an own
line in English. An "Ask exactly this" note (`who_you_are`'s ask
and its read-back, preferences, the room sounds and faces asks, the face
question asked again) tells the model how to take the answer, so it stays
the model's. Tests:
`onboarding::tests::the_walks_fixed_lines_go_out_as_its_own_lines`,
`onboarding::tests::a_vietnamese_owner_hears_the_walks_own_lines_in_vietnamese`,
`second_provider::tests::the_walks_own_face_question_is_kept_as_said_and_its_yes_names_the_face`.

**The walk's last words name a few things to try** (#5316, the first
customers' stage 2 on #5296), with `LAMP_ONBOARDING_FIRST_TRIES=on` exactly
(off unless set; on in the product unit since its played row on
lamp-52e6, build 12587, on #5316). The done line
goes on, after the app's guide: "If you'd like somewhere to start, ask me for
a timer, the weather, or anything you're curious about. You can also add a
skill from the Skill Store in the app, or just ask me to make one."
(`skill::PREFERENCES_DONE_TRIES`; the four
other languages in `in_language::LINES`). It is a few everyday things a new
owner can say at once (a timer, the weather on `LAMP_SECOND_WEATHER`, any
question, a skill from the app's Skill Store or one made by voice on
`LAMP_MAKE_SKILL`; the lead's ask on #5316), said as the end of an
introduction, never a list of features (CLAUDE.md rule 8). It is the walk's
own line, so it is said, cut or offered again as the done line is: cut while
it is said, it is not said again. Said once per setup: `Progress::tries_said`
is saved when the line is handed out, a later "preferences" done says the
plain done line, a redo of the whole walk keeps it (`Progress::redone`), and
a reset wipes it with the file. An older voice reads past the field. Tests:
`onboarding::tests::the_first_walk_ends_by_naming_a_few_things_to_try`,
`the_things_to_try_are_said_once_per_setup`, and
`in_language::tests::the_done_line_with_tries_is_the_done_line_then_the_tries`.

**One sentence about Harness in the closing** (#5488), with
`LAMP_ONBOARDING_HARNESS_LINE=on` exactly (off unless set; not in the
product unit, the PM's call after its lamp check and once the app's Harness
section, where the sentence sends the owner, is in the app build a home
has). The walk's closing (the
done line above) ends with one more sentence, inside the same quoted line,
so it is one turn and a new owner never hears two speeches at the end: "If
you work on a computer, I can take on tasks for you: open Harness in the
app to connect." (`harness_line::SENTENCE`; `skill::PREFERENCES_DONE_HARNESS`,
and `skill::PREFERENCES_DONE_TRIES_HARNESS` when
`LAMP_ONBOARDING_FIRST_TRIES` is on too, the tries' words unchanged with the
sentence after them; the four other languages in `in_language::LINES`). It
asks nothing and is never said again or as a reminder. It rides on the
done note itself: whatever chooses the done line (`preferences_done`, the
first done line handed out) chooses the variant with the sentence, so it is
said wherever the done line is said, and when the done line moves to the
walk's last step (since #4080: said when "how you sound" ends, after its own line)
the sentence moves with it. A walk that ends
without a done line (its "preferences" skipped or failed) says no sentence
and decides nothing.

It is said only when lamp-tasks says Harness is not signed in: the walk
reads `{"op":"status"}` on `LAMP_TASKS_DIR`'s `request.sock` every 20 s, off
the voice's loop, while the sentence is not decided (from when the
onboarding file loads; the read is let go once it is decided, and a voice
started on a decided file lets it go as the file loads, so the thread ends
at its next wake; a read whose thread cannot be started logs "Harness's
sign-in not read: …" once and is not kept, so the next closing handed out
starts it again, one try each time), and takes its `signed_in` ([tasks.md](tasks.md), "The
sign-in on `status`"). `yes` or `offline` drops it, and so does no tasks part
(`LAMP_TASKS_DIR` unset). No answer, or a lamp-tasks that does not say (an
older build, or one restarted just before the closing that has not read
the sign-in yet), drops it from that closing too, rather than claim
something untrue, but decides nothing: the session record says `unknown`
and the next closing handed out (a redo of "preferences" or of the whole
walk) reads again. Decided once, when a closing is handed out, and kept
(`Progress::harness_line`: `said`, `signed_in` or `no_tasks`; an `unknown`
kept by the build before #5488's review is read again), so a restart, a redo of the whole
walk (`Progress::redone` keeps it) or a later closing never says it again; a
reset wipes it with the file. An older voice reads past the field. Session
record: `onboarding_harness_line` with its `outcome`. Tests:
`onboarding::tests::the_sentence_about_harness_ends_the_closing_once`,
`the_sentence_about_harness_is_dropped_unless_harness_is_signed_out`,
`an_unknown_sign_in_is_read_again_at_the_next_closing`,
`the_read_of_harness_is_let_go_once_the_sentence_is_decided`,
`a_read_that_could_not_be_started_is_started_again_at_the_next_closing`,
`with_the_first_tries_the_sentence_about_harness_is_in_the_one_closing`,
`the_done_note_carries_the_sentence_once_for_each_switch`,
`the_two_step_walks_one_closing_carries_the_sentence`,
`without_the_harness_line_switch_the_walk_ends_as_before`,
`in_language::tests::a_closing_with_harness_is_the_closing_then_the_sentence`,
and `harness_line::tests`.

The conversational steps keep their tool calls and consent clauses, but say
their questions exactly: `who_you_are` asks "What should I call you?", says the
name back as one clear yes-or-no question on its own, the name and then "did
I get that right?", never the name alone (lamp-52e6, build 10507: "Leo?
Leo." asked nothing), and waits for its yes (the setup face save
needs that read-back, #5140; a read-back folded into the face question was
refused every time, #5415). It asks them to spell their name only if they
say it is wrong or the model missed it, and only once, then says back the
name the letters spell, never the letters (lamp-3e83, #5564: "Jane or
J-A-N-E?"; nobody calls a person by the spelling of their name). With
the nudge off (the product), the second route also tells the model this
beside the person's own line, for that turn only, when the line spells their
name ("W a l t e r.", "W-A-L-T-E-R", "It's W, A, L, T, E, R.", "Walter, W A
L T E R.", "My name is Walter, W-A-L-T-E-R.", "It's spelled W A L T E R.", "Sorry, it's W A L T E R.", "No, it's W A L T E R.", "No, J O E.", "Nope, it's W A L T E R.",
read as the nudge's fallback reads a spelled name, below, and as the read-back
reads it, `spelled_name_in`, so the yes to the note's read-back keeps that name; after a word the
letters win, so "Jane, J A Y N E." is told "Jayne", the person's own
spelling, accents kept as spoken: "Z o ë" is told "Zoë") while
"who you are" is the step being asked (the first in the walk's order with no
outcome in the onboarding file): `(They spelled
"Walter". Say it back as the name, only this: "Walter, did I get that
right?" Never say its letters.)` (`onboarding::spelled_name_note`,
`second_provider::Engine::noting_a_spelled_name`; #5580 row 2: on a real
lamp with product settings the model read "W a l t e r." back as "spelled
out: W-A-L-T-E-R"). A combining mark before any letter is dropped. A name said plainly, "No." or "No, thanks.", two letters (initials), more than 20 letters, a letter with more than two combining marks, a digit
among the letters, a line with "?", a line in another language (the owner's language, `LAMP_LANGUAGE_FILE`), or the nudge on is
told nothing; the walk's file is read only for a line that spells a name.
The Live route is not told it. Then it asks "May I remember your face, so I know you
next time?". If the model has not asked it once a name and a yes are in,
the walk asks it itself, once, after 3 s of quiet (`START_QUIET_US`): a
fixed note the model says (`skill::FACE_ASK`, translated as the walk's other
lines), so it is in the chat history, and its plain yes runs the save in the
worker with no call (`yes_save`, #5684): the names window
(`Thread::names_window`) keeps that written question as the lamp's words
after the line before it, so the read-back stays inside its two exchanges
(`known_faces::SAID_EXCHANGES`); any other written note is still no one's
words (the Reviewer-lead's HOLD on #6013). The walk knows the question was
said from the lamp's own words (`Onboarding::lamp_words`, by
`known_faces::asks_for_the_face`, the worker's rule), and asks nothing after
a no; the face wait runs from the question (#5931: on lamp-52e6 on 10 Nov two
walks ended with the name only and the question never asked). A face save refused for the read-back is held by the voice, and
the step stays open for it up to 45 s (`FACE_SAVE_HELD_US`) instead of ending
15 s after the lamp's last words (`FACE_SAVE_WAIT_US`). Neither the step's give-up nor
the model's own `setup_step` done ends it while the save is held: the model's
done waits, and ends it done with the name only once the hold is over unless
the face is saved first. A hold the voice lets go before its yes (a
correction, another name, its 45 s) is posted too (`face_save_let_go`), and
the step is no longer kept open for it: it closes, done with the name only,
by 20 s after the let-go (`LET_GO_CLOSE_US`), once the room has been quiet
3 s, so the lamp's own retry line ("Look toward me and say it again", about
10 s on) no longer pushes the close to 15 s after it (#5139: Fifth's row 6
on 10441 closed about 25 s after the drop). A line the person says after
the let-go (a yes, the name again) takes the step back to the usual face
and name waits, so a retry that is answered is never cut off (test
`a_let_go_face_save_closes_who_you_are_within_20_s`); both sides read one bound
(`HELD_SAVE_FOR` is `FACE_SAVE_HELD_US`). The voice's second worker posts that
let-go, so it is given `LAMP_ONBOARDING` and `LAMP_ONBOARDING_FILE`, the
exact `on` and an absolute path, and no other worker is
(`process::onboarding_worker_environment`). Without them it journals `the
setup walk's file is not known here: the held face save's let-go is not
posted`, and the step waits out the hold (#5139: lamp-52e6, 10441, the drop
at 08:02:39 and the step closed only at 08:03:14). On a skip or a
failure says only "That's fine. You can tell me your name any time."
(`who_again`: "Sorry, what should I call you?"). `preferences`' model asks "Are there
hours when I should keep quiet? For example, 'after ten at night', or 'no'." and
only that; the walk asks "May I say hello when you sit down?" and ends with "All
done! You can add more skills in the Autonomous app. Now, ask me anything."
itself, each
as soon as the lamp may speak after the model's answer (below). `room_sounds` and `face_expressions`
ask their questions exactly too (see the step table), each ending "Just say yes
or no.", and keep their consent clauses.

**With nothing asked (`LAMP_FACE_NO_ASK=on`, off unless set).** The
product owner's no-asks rule (the first builder 18:50, 18 Nov; the setup
walk's half, past setup and the photo are [eyes.md](eyes.md)'s). On a lamp
that keeps faces with `LAMP_NAMES=checked`, "who you are" is asked with the
walk's own note (`skill::WHO_YOU_ARE_NO_ASK`, in place of the file's
`first` and `reoffer`, on a redo too): once the name is heard the model
calls `remember_my_face` at once. There is no "May I remember your face?",
no read-back's yes before the save, no save held for one, and the walk
never asks the face question itself (`skill::FACE_ASK`). The name's own
checks stay (heard, or spelled after the lamp asked).

The face is kept only with the same speaking-face proof as past setup
(#7810, the Reviewer-lead's HOLD and the first builder's ruling): the
speaker-bound route (`LAMP_REMEMBER_SPEAKER`, `known_faces::run_speaker`),
where the eyes saw that face say the name, in the request's own words
naming the speaker. Then the speaker's leave for the face (`FACE_LEAVE`)
is not asked, and only when the eyes answer `remembered` is the model told
to say "I'll know you next time. Say 'forget my face' to undo."
(`known_faces::SETUP_KEPT_NO_ASK`). Without that proof nothing is kept and
nothing is asked, not the read-back nor the face question
(`known_faces::SETUP_NOT_KEPT_NO_ASK`): one face seen silent while another
voice says the name (a TV, a second person), another person's name ("This
is my son Tom"), two faces, none, too far or the eye shut, and any save
off the speaker-bound route (`run_switched`, where one face in view is not
proof of who spoke). The step then ends with the name only, on its own line,
"Thanks, it's good to meet you." (`skill::NAME_ONLY_NO_ASK`, in place of
`NAME_ONLY`'s "once I've seen your face", which nothing would keep), and
the face is never asked for once more (`face_again` is not kept); it is learned later on the speaker route, when they say "I'm X". A
plain yes at setup with no save called runs none and asks no face question
(`second_provider::yes_save`, `Engine::keeping_faces_unasked`). "Forget my
face" is unchanged. Off, the walk is as described above, the held save
included.

**A way back for a lamp that knows nobody (`LAMP_FACE_LEARN_LATER=on`, off
unless set, #7876).** Only with `LAMP_FACE_NO_ASK` and
`LAMP_REMEMBER_SPEAKER` on too (`learn_later::switched`); the three go on in
the product together. A lamp set up with no face kept (lamp-e82d, 18 Nov)
kept nothing in every later conversation. With the walk over and nothing of
it led, the walk asks once, as its own line, "What should I call you?"
(`learn_later::ASK`), when all of these hold:

- the eyes know nobody: 0 people in their `{"list":true}` answer, read by a
  thread of its own every 30 s off every reply's path (`learn_later::start`);
  not yet answered is no;
- the conversation's first line (after 60 s of quiet) is a greeting and
  nothing more ("Hi lamp.", "Hello, how are you?"; a task or a question is
  not), a face read speaking as it was said (the eyes' `speaking`, within
  6 s of its end), and no second face in view since it began;
- the lamp's answer to it ended 1.5 to 10 s ago, no second line heard, one
  face in view now, English (as the walk's name reading);
- the bounds in the walk's file (`Progress::learn_later`, kept through a
  redo of the whole walk, wiped by a reset): at most once in 24 h; an ask
  left unanswered counts, and after 3 it is never asked again; the model
  judging the answer a decline, or "forget my face" at any time, stops it
  for good.

It is getting to know someone, never a consent question. The ask is said
with no chat, so nothing is read from memory for it, and the second route
keeps its exchange out of memory (`learn_later::is_ask`, `remember::keep_out`).
The model judges the answer, never a list of words (the owner's rule, 13
Nov): on the one line after the ask (30 s at most) the second route tells it
it just asked (`learn_later::ANSWER_NOTE`) and declares
`not_telling_their_name` (`learn_later::DECLINED`, with the switch passed to
the worker). That call, only on the ask's answer, tells the walk by its
mailbox to stop for good (`{"learn_later":"declined"}`); `remember_my_face`
on it tells it the ask was answered (`{"learn_later":"answered"}`). "I don't
mind, call me Sam" is a name. On a name, names checked, the model calls
`remember_my_face`, and the speaker-bound route (`known_faces::run_speaker`)
proves the face in view said its own name, unchanged (#7787). Only when the
eyes answer `remembered` is the model told to say "I'll know you next time.
Say 'forget my face' to undo." (`KEPT_NO_ASK`); the eyes refusing (two
faces, none, too far), nothing is kept and nothing said of it. The setup
name answered again is that person (`known_faces::memory_person`, the same
id); another name is its own person. The old face question is never asked
again, and the room's earlier exchanges stay the room's. Off, nothing of
this runs.

**A skip is said from the record.** The model may only skip `where_you_sit`,
`how_you_sound`, `touch` and `giving_way`. For those four, the walk itself says
the step's `skipped` line once the skip is in the record, before the next
step, and `setup_step`'s answer tells the model to say nothing about it
(`{"ok": true, "note": "I say that it is skipped myself. …"}`). So the step
named is the step skipped: on lamp-29e7 on 27 October the model said "I've
skipped touch" when the record had skipped how they sound. The lines are "Okay,
we'll skip where you sit for now.", "Okay, we'll skip how you call me for
now.", "Okay, we'll skip the touch for now." and "Okay, we'll skip my head
giving way for now." A privacy skip keeps `privacy_failed`. The
conversational steps' skips stay the model's, as their notes ask.
Host targets are under 50 ms for the startup read and validation and under
1 ms for a cached note selection. These are local boundaries, not spoken or
lamp latency measurements; the unchanged walk still needs its lamp run.

## Room sounds (#1722 item 1)

On a lamp with no privacy slide, music and laughter (`ears/classes`,
#1669) are off until the person says yes; on a slide lamp they stay on
behind the switch, as built, and this step is never offered. The voice
reads `LAMP_PRIVACY_CONTROLS` once when the walk is made; only the exact
value `no-slide` makes the step available, and all of it stays behind
`LAMP_ONBOARDING` like every step.

The step is asked once. Any kept outcome ends it: a yes (`done`), a no
(`skipped`) or silence (`failed` after 90 s, as any step) is in the
progress file, so a restart, a mute or a rebuilt walk does not ask again.
A no and silence store nothing more: the step's outcome and time only,
as every declined step. Only a yes writes a record for lamp-ears, and it
holds the answer and its time, never words or sound.

The record, for lamp-ears (`onboarding/storage.rs`, `room_sounds`):

- Path: `/var/lib/lampOS/consent/room-sounds.json` (`ROOM_SOUNDS_PATH`),
  outside the voice's 0700 folder, which lamp-ears (`lampos`) cannot
  enter. `deploy/product/lampos.conf` makes `/var/lib/lampOS/consent`
  0750 root:lampos.
- Written whole by the onboarding storage worker (temporary file, mode set
  after it is made since the voice's `UMask=0077`, group set, synced,
  renamed, folder synced): 0640 root:lampos, the group's id read from
  `/etc/group` by name at the voice's start. With no `lampos` group the
  voice says so once and writes it 0600 root's, which lamp-ears reads as
  no, the safe side. A write that fails is said once and leaves no file
  (no again); the progress stands.
- Written only by the progress write that first keeps the yes; removed by
  any progress write or start whose `room_sounds` outcome is not `done`,
  unless it is the owner's yes from the app that still stands (below).
  It is never written back from the progress, so once removed it stays
  gone until a new yes. With `LAMP_NOTICING_BY_DEFAULT=on` (#7767,
  [switches.md](switches.md)), where a missing file is on, a kept no
  (`{"room_sounds":"no",...}`, `lamp_msgs::consent::no_bytes`: the voice's
  stop, the app's off or the walk's own) is left in place by every start
  and progress write, a redo too, and a "no" (`skipped`) at the lamp keeps
  one (`"by":"voice"`, at the "no"'s time) where the write would remove
  the file; only a yes or the factory reset replaces it. A no given
  before the switch was on removed the file then, so at each lamp-voice
  start with the switch on, until done, `keep_old_nos` keeps a no
  (`"by":"voice"`) for each step whose progress holds the "no"
  (`skipped`), at the "no"'s time (now when it is 0), and for seen
  activity when the app's mark (`seen-activity-mark.json`, raised by an
  app's yes or off, the lamp's stop and a forget) stands beside no yes
  file, at the mark's time. Each is written whole in the yes's mode and
  group, under the mark's lock (a lock not taken writes nothing), never
  over a file already there. Then the done mark
  `noticing-old-nos.done` (`lamp_msgs::consent::OLD_NOS_DONE`) is written
  in the consent folder, only after every no is kept, so a failed one is
  tried again at the next start and a later yes is never turned back into
  a no; one journal line names the keys, no words. **Until the done mark
  is there, every reader (the ears, the eyes, lamp-seen, skills' face
  reads) reads a missing file as no** (`consent::read_or`), so a
  migration that never ran or failed half way leaves the lamp off (the
  first builder's c7003588081 on #7767). Once it is there, a "no" in the
  walk and the voice's stop keep a no even with the switch off, and a
  start off leaves a kept no, so on, off, on still reads it as no; the
  app's offs (`consent.set` and desk noticing) keep a no then too (slice
  6), and a forget (`forget`, "forget everything") leaves a kept no in
  place, removing only a kept yes (`seen_yes::forget_takes`, Twelve's P3 3
  on #8631). Off on a
  lamp never switched on (no done mark), all of it is as above, byte for
  byte, and nothing is written.
  Every one of these writes and removals, the voice's, the app's and the
  reset's, is made holding the consent folder (`flock`), a fresh random
  revision kept first in `app-revs.json` beside the files
  (`lamp_msgs::consent::Held`, #5500, from #5884), so the app's
  `consent.set` made before it is stale after ([cloud.md](cloud.md), "The
  two yeses from the app").
- Shape: `{"version":1,"room_sounds":"yes","at_unix_s":<when the yes was kept>,"by":"voice","rev":<revision>}`
  (keys in that file sorted, as `lamp_msgs::consent::bytes_with_rev` writes
  them, and a kept no the same with `"no"`; files from before `by` have
  none and are the voice's, and files from before `rev` read the same).
- Read rule: yes only when the file is a JSON object whose `room_sounds`
  is exactly `"yes"`. Missing, unreadable, unparseable, over 4096 bytes,
  or anything else is no. Read one version ahead: `version`, `by` and any
  other field are ignored.

Taking the yes back: it is withdrawn by `redo_setup` (the progress
emptied, the file removed on that write), by a forget of everything
(`forget_everything`, `remember.rs`: whoever asks, the household's yes
goes with their memory, with a journal line naming the file only), and by
the factory reset (the reset plan wipes the file). With
`LAMP_APP_CONSENT=on` on `lamp-cloud` the owner can also turn it off, or
on, in the app (next section).

## The two yeses from the app (#5500)

With `LAMP_APP_CONSENT=on` on `lamp-cloud` (off unless set, on in the
product unit since the first builder's yes on 9 Nov), the app reads and switches the same two records
(`consent.get`, `consent.set`, [cloud.md](cloud.md), "The two yeses from
the app"): face expressions on every lamp, room sounds only on a lamp with
no slide (`lamp-cloud`'s own `LAMP_PRIVACY_CONTROLS=no-slide`). Both stay
off until a yes, spoken or in the app.

- **Written by root's helper**, `lamp-setup change`: `lamp-cloud` can't
  write the folder. The file is the voice's shape with `"by":"app"`
  (`{"at_unix_s":N,"by":"app","face_expressions":"yes","rev":REV,"version":1}`),
  0640 and the folder's group (`lampos`), 0600 where that group is root's;
  off removes it. A yes already there, the voice's or the app's, is left
  as it is. The readers ignore `by`.
- **One tap, one change.** Each `consent.set` names the key's revision
  the app saw (`if`); the helper applies it only while that is still the
  key's revision, and each change keeps a fresh one in `app-revs.json`
  beside the yeses first, so an old yes resent after a later "no" at the
  lamp stays a no ([cloud.md](cloud.md), "The two yeses from the app"). The
  voice's own changes are made the same way, holding the consent folder
  (`lamp_msgs::consent::Held`) with a fresh revision kept first: a spoken
  yes, a take-back on a "no" or a redo (and its retry), a start's or a
  write's removal of a yes that does not stand (read under the same hold),
  and a forget of everything. So a yes and a "no" at the lamp after the
  app looked still leave its revision stale. No reader takes a yes from
  that file.
- **It survives the voice.** The voice's start and its progress writes
  remove a record whose step is not `done`, but not one with `"by":"app"`.
  A redo (`yes_redone_at_unix_s` in the progress file, set by
  `redo_setup` for the whole walk or for that step) or a "no" (`skipped`)
  at the lamp takes it back when the voice first writes it, just before
  the progress file is replaced, as it takes back a spoken one: the
  write's count of them (`yes_taken_back`, one more for each redo or
  "no" of the step, so a second one in the same second is seen too), its
  redo time or its "no" differs from the progress it replaces. The
  consent folder is synced after the removal; a removal that fails fails
  the write before the progress keeps the "no", so the next write tries
  again rather than keeping a "no" the app's yes outlived. Storage then
  writes nothing more until a fence or a restart, so its worker also
  retries a removal the disk refused every 2 s until the file goes, with
  no fence or restart (only while the file is still the one it failed to
  remove; it never writes a yes or the progress). No
  times are compared, so a "no" stamped before the app's yes (a lamp
  clock that stepped back) still takes it back (the first builder's P3 on
  #5567), and an app yes given after a "no" or a redo at setup stands
  through every later start and write until a new one. An app yes with no
  `at_unix_s` never stands. A yes said at the lamp afterwards is written
  as the voice's, over the app's.
- **Always removed** by a forget of everything, and by the factory reset's
  plan, whoever gave it.
- **Followed live**: lamp-eyes reads its yes every 2 s, so nothing
  restarts. lamp-ears starts its classifier only at its start, so a new
  room sounds yes restarts lamp-ears (`try-restart`, once no update holds
  lamp-update's lock, as lamp-control's restart); an off is followed
  within 2 s, as a forget is.
- **The ask still runs**: an app yes doesn't end the walk's step. With the
  ask on, the walk still asks once; a yes keeps the voice's record, a no
  takes the app's back.
- **Seen activity too**, a third key, where lamp-seen looks (next section).

## Seen activity (#6543)

The yes to lamp-seen looking now and then at what they do at the
desk (eating, drinking, slouching), anyone's at the lamp (the owner's call on
#7767, c7210153642, 27 Nov: "Just one ask and the lamp can turn on and off,
not mouth or owner check"), kept beside the two above and in their
shape, but given at any time, never asked at onboarding. Only with
`LAMP_SEEN_ACTIVITY=on`, lamp-seen's own switch (off unless set; on in the
product units, lamp-seen's, the voice's and lamp-cloud's); off, no
function is declared and the app has no such key. The voice's offer,
`offer_desk_noticing`, has a switch of its own, `LAMP_SEEN_VOICE_OFFER`
(`on` only; off unless set, and off in the product, the first builder on
#7506): without it the offer is not declared and a call of it is nobody's,
and one spoken ask ("start looking at my desk", "keep an eye on whether I
eat") is the yes, `look_at_my_desk` with no offer before it; "stop looking"
(`stop_looking_at_my_desk`) works either way (test
`with_the_voice_offer_off_no_request_is_offered_the_desk_offer`). With it on, the offer never comes
during setup's walk: on the second route `offer_desk_noticing` is left out
of every chat request while the walk is under way
(`onboarding::under_way_now`), always, not behind
`LAMP_SECOND_WHILE_THEY_APPLY`, and given again once it ends (test
`the_desk_offer_is_never_made_during_setups_walk`).

**Without the yes** (the first builder, c6948639068): Without your yes, the lamp still keeps, on the lamp only, how long you've sat at the desk; it sends nothing. Once a
remembered face sits at the desk, lamp-seen says the sitting's local timers on
`humans/doing` (the clock and the face only, whatever the opt-in); no
picture is taken or sent and nothing from the cloud is in them.

| | Room sounds | Seen activity |
|---|---|---|
| Key, file | `room_sounds`, `room-sounds.json` | `seen_activity`, `seen-activity.json` |
| Asked | once, at onboarding, on a no-slide lamp | when the person asks the lamp to notice what they do at the desk ("keep an eye on whether I eat"): that ask is the yes (next row); with `LAMP_SEEN_VOICE_OFFER=on` the model may first call `offer_desk_noticing`, which gives it the disclosure to say word for word (`SEEN_DISCLOSURE`, the PM's wording on #6543 with the lead's "you or anyone else" (#1711), naming what the yes covers by the first builder's c6957770745: "I can notice when you eat, drink, take a break, look tired or celebrate, and I react to what I notice. To do that, while you or anyone else is at the desk I'd send a few pictures from my camera to Autonomous's server to be labelled, and they're deleted once they're checked. My light shows each time I send one, and you can tell me to stop any time. Shall I?"; with `LAMP_SEEN_POSTURE=on`, ", and how you're sitting" after "celebrate"), and keeps the offer pending when it was said aloud. The offer counts only when the lamp played the disclosure whole: every word of it, in order, in the lamp's words as played for that turn (`thread`'s `lamp_for`), and the answer not cut, interrupted or barged in (`heard_only`), as a write's read-back is checked (`services::read_back_said`). An offer whose words a newer line cut short, answered in that line's place (a held line's, or one that only declined with `LAMP_CUT_ASK_ANSWERED`), goes with them (`seen_yes::answered_in_place`, as `services::answered_in_place` keeps a read-back): the replay must play the disclosure whole and uncut itself, and the line after it answers the offer (lamp-06c1, 17 Nov: a 0-word line cut the offer before any word of it, the replay played it whole, and the owner's yes found no offer). Retention: confirmed by the owner, who runs the perception server, and accepted by the backend on #6912 (c6906610629). An ordinary look ("look at my desk, where are my keys?") is never an offer |
| Spoken yes taken | the model's `setup_step` `done` after a clear yes | the model's `look_at_my_desk` (`seen_yes.rs`) on anyone's one spoken ask at the lamp, with or without the offer before it (an offer pending goes at that turn), and no mouth, owner or voice check (the owner's call on #7767, c7210153642). Only a line spoken at the lamp (`heard`): a typed line's or a skill's call is refused (`seen_yes::NOT_SPOKEN`) and nothing is written (test `a_heard_start_with_no_owner_and_no_mouth_turns_it_on`) |
| Written by | the onboarding storage worker | the same writer (`storage::keep_yes`), from the voice's provider worker: whole, temporary file, mode set, group set, synced, renamed; 0640 root:lampos (0600 with no `lampos` group), `{"version":1,"seen_activity":"yes","at_unix_s":N,"by":"voice"}`. A yes already kept is left as it is |
| Said back | the walk's or the model's words | by lamp-seen alone, on and off (its said-back record); the model is told to add nothing |
| Taken back by voice | a "no" or a redo | anyone's "stop looking" (`stop_looking_at_my_desk`) removes the file, the safe side; never declined with its request, as reports' stop. A "stop looking at my desk" or "stop noticing what I'm doing" the model sends as the seen reactions' `seen_remarks` snooze or off (`use_skill`) is this stop instead when the person's own heard line names the looking and not the remarks (`seen_yes::stop_instead`, #8404: lamp-06c1, 23 Nov, 2 of 2 went to the remarks): one of "stop", "don't", "do not", "quit", "no more" directly before "looking", "look", "watching", "watch", "noticing" or "notice", or "desk noticing" anywhere, and none of the remarks' words ("remark(s)", "comment(s)", "commenting", "say(ing)", "talk(ing)", "tell(ing)", "mention(ing)", "lines"), so "stop the remarks" and "don't comment on what I do" stay the remarks' off; English only, only with `LAMP_SEEN_ACTIVITY=on`, and a journal line names it (tests `a_stop_looking_said_as_the_remarks_off_stops_the_desk_noticing`, `a_remarks_off_for_stop_looking_is_the_desk_noticings_stop`) |
| Forget | a forget of everything | any forget (`forget` and `forget_everything`, `remember.rs`), whoever asked, before the memory is asked; a journal line names the file only when one was there |
| App | `consent.set` with `LAMP_APP_CONSENT=on`, only on a no-slide lamp | the same, only where `lamp-cloud` has `LAMP_SEEN_ACTIVITY=on`; and the owner's desk noticing switch, `desk_noticing.set` (`{"allow": bool, "request_id": N}`), with `LAMP_SEEN_ACTIVITY=on` alone: the same file through the same helper, `"by":"app"`, a yes kept only with `request_id` above the mark the voice's stop and a forget raise, off removing it as the voice's stop does, read back as `{"desk_noticing": {"on", "by", "posture"}}` (cloud.md, "Desk noticing from the app") |
| Reset | the reset plan wipes it | the same |
| Read by | lamp-ears, at its start | lamp-seen, every 2 s; it never writes the folder |

## Face expressions (#2872)

lamp-eyes reads how the near face seems (`humans/seems`) only with a kept
yes ([privacy-switch.md](privacy-switch.md), "Face reads stay off without a
yes"), on every lamp, slide or not. It is a yes for this lamp, covering
everyone it sees: one file, not one per person, so whoever answers answers
for the household, and the ask says so. With
`LAMP_FACE_EXPRESSIONS_ASK=on` (read once when the walk is made, behind
`LAMP_ONBOARDING`) the walk asks for it once, after room sounds; without it
the step is `not_available` and unspoken. Its words and its place in
the order are the onboarding skill's (`[onboarding.steps.face_expressions]`
in `skills/onboarding/skill.toml`), with the same code-checked
`done only after a clear yes` clause as room sounds; the switch is code.

Everything else is the room sounds step's, above: asked once, any kept
outcome ends it, only a yes writes a record, and `redo_setup`, a forget of
everything and the factory reset remove it; the app may set it too ("The
two yeses from the app", above). The record is
`/var/lib/lampOS/consent/face-expressions.json` (`FACE_EXPRESSIONS_PATH`,
beside `room-sounds.json`, written the same way and with the same mode and
group), shaped `{"version":1,"face_expressions":"yes","at_unix_s":<when>,"by":"voice","rev":<revision>}`,
and read by lamp-eyes' `seems::face_expressions_yes` with the same rule:
yes only when `face_expressions` is exactly `"yes"`.

Unlike room sounds, the walk takes the answer from what it hears, as
"preferences" takes the hello's (#3769: on lamp-52e6 on 30 October "Yes.
That's fine." got the model's words but no `setup_step`, and the step was
asked 3 times and failed). A consent takes only the strict reading, not
the hello's loose yes (Fourth's and Reviewer-three's P2s on #4469): once the
question was handed out, a line with no "?" that `yes_or_no` reads (four
words at most; a yes is "yes", "yeah", "yep", "yup", "right", "correct",
"exactly", "sure" or a yes phrase, never "please", "okay" or "fine"; a no is
"no", "nope", "nah", "not" or "wrong", or any word ending in "n't" left once
the yes phrases are out, so "Right, I don't." and "Yeah, I won't." are a no
and "I don't mind" or "I wouldn't mind" a yes, a curly apostrophe read as a
straight one (Fourth's P3 on #4469, Third's on #4529); "Yes, I can't wait."
is a no too, the safe way; a no wins) ends the step `done` on a
yes and `skipped` on a no, the same outcomes and the same consent record a
`setup_step` call keeps (`onboarding_heard` with the outcome). The walk then
says its own line, "Got it, I'll notice how people look." or "Okay, I
won't.", as an owned line said by the route. The skill's note tells the
model to say nothing and call nothing after a plain yes or no, so the worked
line is said once, by the walk. Anything else is no answer and the model
leads the step as before: a question ("What do you mean?"), a sound
("Hmm."), a polite refusal ("Okay, I'd rather you didn't."), a request to
repeat or explain ("Say that again please."), thinking aloud ("Okay, let me
think about it.") or a conditional yes ("Sure, but only when I'm home."). A yes heard
before the question was handed out is never taken, and a `setup_step` after
the walk ended it changes nothing. Room sounds still waits for the model's
call.

Taking the yes back is as for room sounds: a forget of everything, a redo
of the step (`redo_setup`), or the factory reset. There is no separate
"stop noticing my face" yet.

## Movement during onboarding

Onboarding does not request nods or gestures for placement, identity, touch,
privacy or preferences. Only the giving-way step asks the body for one move, a `nod`, once
it is done, after the hand has let go. The step itself asks the body for
nothing: the body gives way to a hand by its own rule (`--give-way`,
[body.md](body.md)); ordinary safety and physical controls keep their reactions.

## The walk Lamp leads by voice (#8971, `LAMP_ONBOARDING_WALK_V2`)

This is the one existing, default-off walk from Mobile's #8911 and #8929,
reconciled to the owner's 29 November required-face decisions and 30 November
line updates. Enable only with
`LAMP_ONBOARDING_WALK_V2=on` and `LAMP_ONBOARDING=on`. There is no second setup
switch or walkthrough. The installed legacy skill file is unchanged; Voice
snapshots the approved definition in memory. Switch-off behavior remains the
legacy walk described elsewhere in this document. The trial and its unqualified
boundaries are in [setup-required-face-trial.md](setup-required-face-trial.md).
With the switch off, `try_skill` and `make_skill` are neither recognized nor
available to model reports. The v2 retry delay does not delay completion of the
legacy call lesson; its existing cooldown still applies to new prompts.

On an already configured lamp (`/var/lib/lampos-setup/done` present), a face,
old progress or a service restart cannot start this walk. A person must ask to
start or redo setup and confirm the current request. The complete phrase
"Hey Lamp, redo the setup" uses that same proved-input path: it asks for
confirmation, and only a fresh "yes" bound to that request posts the start.
Negated or embedded mentions of the phrase do not arm confirmation.
A bounded startup worker
checks the fixed marker path; only an authoritative absence permits automatic
first-run setup. Pending, unreadable or otherwise unknown marker state stays
quiet. The interaction loop only polls the result. Each voice cycle publishes
a fresh durable control generation while idle, with no invitation, face work
or answer window; a previously queued confirmation cannot arm that cycle.
The process's explicit-start permission is not restored after restart.
Camera or microphone privacy changes also revoke a pending confirmation;
a later "yes" requires a fresh start/redo request.
If an old face capture still needs cancellation, its ring hold survives this
idle gate until cleanup is checked; it does not authorize a new face attempt.

The public order always contains these six IDs, including when hardware is
unavailable. Each step records its own truthful incomplete outcome:

| Public step | Approved behavior |
|---|---|
| `where_you_sit` | Ask the person to sit at their usual desk position and look at Lamp. Actual framing ends the step. |
| `who_you_are` | Optional name and readback, then required face learning; these are local phases of one public step. Declining a name continues anonymously. |
| `touch` | Ask for a pet on the head. Only Controls' actual head-touch event completes it. |
| `how_you_sound` | Teach strict product `Hey Lamp`: the first accepted call completes it; three completed misses or the three-minute opportunity end `later`. Incomplete playback retries, never `not_available`. |
| `try_skill` | The requested blue light must actually succeed in the person's current request. A tool name or a model's `done` is insufficient. |
| `make_skill` | The skill must actually be installed and ready under its original attributed request, including any required approval, activation and dependency checks. |

Update is a prelude, not a numbered step: “Just a moment, I'm getting my
latest update.” then “My software update is finished.” The opener names
completed Wi-Fi: “Hi! I'm your lamp. Let's get to know each other. Step one, Wi-Fi, is already done. It takes about five minutes. Sit where you usually sit, and look at me.” Success is “There you are. I can see you.” The following asks have no spoken step counters. There is no privacy or room-sounds lesson in this walk;
existing permissions, calibration and physical privacy controls remain authoritative.

### Required face phase

“What should I call you?” is optional. A supplied name is read back as
“{Name}, did I get that right?” A direct name decline continues with no display
name; it does not pause setup. A plain “no” to a readback corrects the name.
An unanswered prompt or readback continues anonymously after 30 seconds from
its actual whole playback and three seconds of quiet. It adds no spoken
reminder and counts neither a decline nor a failed attempt. A cut or unheard
prompt cannot start that timer.
Names are not identity keys. Both named and anonymous people receive opaque
stable IDs from Eyes' authoritative gallery writer.

The face phase uses these exact lines:

- “I'll learn your face so I know you and keep your memories yours.”
- “Could you scoot a little closer? I'd love a good look at you.” — at most once per attempt.
- “Now turn your head a little to the left… and to the right. Perfect!” — one combined cue, at most once per attempt.
- “Take your time. Just look my way, like we're chatting.” — only when progress is slow.
- “Got it, {Name}! I'll know you from now on.”, or “Got it! I'll know you from now on.”
- “I couldn't finish learning your face just now. Let's try again.” — only a real fault.

The operator may set `LAMP_ONBOARDING_FACE_FAULT_WORDS` on Voice to replace only
the last sentence without rebuilding, then restart Voice. It is a wording
setting, not a second setup switch. It is read only when v2 is constructed;
unset, invalid or empty values retain the approved default. After trimming,
the value must fit 240 UTF-8 bytes, contain no control characters and parse as
one literal fixed-speech line. It cannot change a fault, completion, retry or
privacy decision. The shared installed skill schema remains unchanged.

The ring writer blanks before the notice, acknowledges the completed write, and
holds ordinary ring/light frames throughout this phase, including pauses and
faults. Queue admission is not readiness. The hold/release acknowledgement has a
one-second hard wait; stale tokens, a failed write and a missing acknowledgement
cannot enable capture. Stop and privacy authority remain live.
With v2 enabled, every ring process startup or replacement begins behind a
blank barrier. Ordinary output waits for the explicit hold/release handshake;
the worker's initial `Ready` event alone grants neither painting nor capture.

The trial gate is explicitly `trial_cue`: **challenge response observed**, with
no liveness or spoof-resistance claim. Native eye separation must be at least
48 pixels; YuNet confidence at least 0.85; front yaw within 15 degrees and side
yaw 15–40 degrees. These are trial choices, not qualified operating points.
One raw detected face, valid unclipped native geometry, fresh original capture
sequence/time and the same candidate lineage are required. Upsampling cannot
meet the size bar. No calibrated blur pass or speaking-face pass is claimed.

The collector keeps 8–10 immutable enrollment anchors: two seated/front, two to
four closer/front, two left and two right. Closer anchors need at least 1.4 times
the first seated eye separation. Each cue must finish playing wholly before
its samples count. Away/back are observed internally, without extra spoken
instructions, followed by three distinct fresh verification frames. Each must
match at least 0.50 and exceed every other known person's best score by at least
0.15; only an empty competing gallery waives the margin. Comparisons promote
stored f32 values separately, without optimistic boundary rounding.

After setup, recognition against the complete v2 gallery, including imported
identities, uses the frozen 0.395 trial threshold. It is separate from these
0.50/0.15 enrollment verification bars; the switch-off legacy reader keeps 0.363.

`who_you_are` becomes done only after the gallery's durable receipt, Voice's
durable checkpoint and whole playback of the success line. Generic tool reports,
legacy five-print saves, name-only timeouts and old progress cannot substitute.
Missing, ambiguous, interrupted, stale or unavailable evidence stays incomplete.
A once-only cue that may have started is not replayed within that attempt.
An interrupted cue offers the approved fault line once when speech is eligible
again, including after a pause or privacy fence. Current permission, the ring
blank acknowledgement and the existing three-second quiet gate still apply.
Fault playback never requests a retry, including whole or gapped delivery of
the lamp's own "Let's try again." The failed face transaction is fenced.
Every fault-line offer spends a durable allowance before speech is returned,
including when binding fails or playback is never acknowledged. There are at
most two offers per attempt across restarts; exhaustion pauses the face step
quietly. The second allowance and pause are saved together before its offer;
only that process's reserved final sentence may finish. Only a new proved person
retry or confirmed redo resets that allowance.
The person can say "try again", "let's try again" or "retry", with the same
bounded "Hey Lamp" and politeness wrappers as other walk commands. After the
current fault line has played whole (including a completed gapped delivery),
"okay", "sure", "yes" and "alright" also request one fresh attempt. Their
first microphone-read completion in the original capture proof must follow
that playback receipt; later transcript delivery alone is insufficient. The receipt is local to this process and the
current walk generation, face attempt and spent allowance. Cut/unsaid playback,
a new fault offer, restart, decline, privacy or face-loss fencing revoke it.
These input gates still revoke the receipt after the second fault has paused
further offers, including when ring readiness is lost. A later face or reopened
privacy gate cannot revive the old receipt; an explicit new retry request
still needs the existing capture proof and durable allowance reset.
Silence leaves the required step waiting with its ring held; the lamp never
treats its own promised retry as person input. This follows the first builder's
[13:43 ruling](https://github.com/autonomous-ai/lampOS/pull/9013#issuecomment-7270897055)
and [16:20 reaffirmation](https://github.com/autonomous-ai/lampOS/pull/9013#issuecomment-7274007721)
on 30 November, confirmed on 1 December; they replace the earlier automatic
retry proposal. Every accepted retry still waits for the durable allowance
reset and cancellation of the old attempt. These words must come from the
current correlated input, with its original capture intervals
entirely outside lamp playback and the echo tail. Raw, delayed, carried or mixed
transcripts cannot authorize setup or retry. The Second route supplies this
proof after its echo/admission checks under `--turn-taking duplex` or
`v1-baseline`; uncorrelated Live and untracked `vad-only` input fail closed.
The proof covers every queued microphone block, including the final block
carried by the normal endpoint. Its first and last read timestamps must match
the speech worker's input exactly; an omitted endpoint block cannot authorize
even an otherwise valid start/redo phrase or its confirmation.
One pending proved retry survives a busy driver lock; the interaction loop
never waits on it.
An explicit retry supersedes any retained old playback receipt. A decline stays
in force through cancellation faults, privacy fences and a first-run restart
until an explicit retry or a confirmed redo. Negative stop/decline input may fence work without granting
permission to restart it.
The old attempt is cancelled before a fresh attempt starts; neither the recovery line
nor the retry marks face learning done. The ring stays blank through recovery.
No face transaction starts or continues without the existing fresh face view.
Presence is checked before capture polling, speech dispatch and completion;
loss, unreadable evidence or expiry fences the face turn and rejects a late
success receipt. This uses the existing 700 ms bus-age check with a 250 ms
read cache, not a new physical-presence or speaker classifier.
The turn ledger records `onboarding_face_absent` as `cancelled_other`, never
as completed playback or a person-requested stop.
Fully delivered playback that resumed after a gap counts as whole, including
the success line; cut or unsaid playback does not. The generated recovery test
targets a line offer within four host seconds after a cut with continuous
eligibility, including the quiet gate. Its clock follows elapsed host time so
the real I/O worker's deadlines are not advanced artificially. The person-retry
test targets fresh-notice availability within two host seconds after the proved
input handler returns, with continuous eligibility. Neither
measurement is audible latency or a physical readiness measurement.
Confirmed whole-walk redo first journals `ReleasePending`, releases the exact
old reservation, and persists `RedoReady` before the next attempt. The progress
file's `walk_v2_face_redo` and `walk_v2_face_existing_required` bits preserve this
handoff across a restart. An existing identity must be freshly resolved and
verified against its original anchor bank; redo neither replaces those anchors
nor silently allocates another person when the known-face record is unavailable.
For an imported identity this bank is its original 1–5 v1 prints at identity
revision zero, including its first v2 setup. New coverage never replaces that
bank; each verification still needs 0.50 similarity and the 0.15 competitor
margin. A sidecar previously written with replaced imported anchors is refused
without automatic migration. Corrected Voice cancels an older Eyes reservation
for an existing person if it omits the original bank or names a different target.
Use the corrected Eyes and Voice together for the next attended run.

Eyes owns a bounded sidecar gallery and authority epochs, with one off-thread
writer. Voice owns one service-lifetime I/O worker, reused across runtime cycles.
Each local RPC has a 500 ms total deadline; at most one job and one result wait,
with no more than two polls a second. Writes use private, no-symlink paths,
atomic replacement and directory fsync; an uncertain acknowledgement reconciles
the same original operation. No vectors cross IPC. See [eyes.md](eyes.md) and
[msgs.md](msgs.md) for the storage, validation and erasure boundaries.

### Required-face checkpoint erasure

The default-off walk reconciles retained setup identity against Eyes' complete
durable inventory, including named/anonymous completion, idle service, restart
and closed-camera maintenance. A private `inspect_target` request is correlated
by fresh query token and exact saved target. Voice authenticates the connected
peer as `lamp-eyes.service` with the provisioned `lampos` UID before sending it.
Unknown peers and older servers refuse safely; there is no name-list fallback.
Authority/revision cannot regress. A result may clear setup only while its
captured walk, cancellation generation, receipt, checkpoint and storage epoch
still agree with committed and desired setup. The legacy mailbox guard and
live spoken-forget admission remain intact.

The existing service worker checks on a 10-second cadence with one outstanding
query and the existing 500 ms socket deadline. Scheduling and polling stay on
the interaction path; socket and storage work stay off it. App erasure success
is an Eyes durability acknowledgement, not acknowledgement of this later Voice
cleanup. A timeout, missing name, absent reservation or changed authority is
never substituted for an authenticated `present: false` inventory result.

Cleanup holds the idle setup writer and revokes pending face presentation.
It removes face-derived owner/names, target, receipt and WhoYouAre completion
and pauses setup. A transient schema-2 checkpoint marker holds exact before/
after setup digests so restart can finish the same transaction. After durable
cleanup, those digests and the setup token are retired; the final marker holds
no face target, receipt, proof, name or setup digest. Owned temporary copies
are checked and cleaned; ambiguous copies, stale state and storage failures
keep the hold. Older checkpoint readers refuse the marker. Independent typed
name, owner voice print, pre-trial unconfirmed photos and external trial copies
remain subject to the broader approved erasure procedure.
An inventory query failure can retry on the next maintenance cadence. Once a
scrub, fresh-setup activation or final acknowledgement fails, this process
keeps the setup lease held until Voice restarts. Restart retries durable
recovery; it does not waive an unresolved storage conflict or authorize redo.

A later setup requires the existing confirmed-redo path. Its durable redo
state authorizes a CAS transition from the erased marker to a non-identifying
schema-3 fresh-setup marker before new name/enrollment work. Restart in that
interval keeps the new setup separate from recovery of the old erasure; it
cannot restore the erased receipt or silently erase a newly confirmed name.
Older checkpoint readers refuse both marker schemas without falling back to
automatic enrollment.
Each reply process refreshes its own read-only owner cache on the existing
background thread. Bound v2 setup requires a matching checkpoint and an
authenticated present-target reply; captured progress/checkpoint, forget and
rename state must still match. Unbound older setup may use the legacy name
list for presence, including a missing or legacy checkpoint. That path never
writes setup, posts a forget or supplies erasure authority. It cannot detect
erase-and-readd under the same legacy alias between polls.

Face-derived consumers retain the owner name and memory ID in one cache
snapshot. A bound owner needs an observed stable ID matching its target; a cold
or conflicting alias cannot fall back to a name-derived ID. Unknown owner
state also cannot authorize the no-kept-face attachment fallback. Independent
typed-name identity retains its existing rules. Reply reads perform no disk
or socket I/O. Presence runs first on the background thread, with a 500 ms
authenticated RPC deadline or a 3 s legacy-list deadline. The thread sleeps
10 s after its queries; two existing auxiliary name-list queries can add up to
6 s, so the socket-only cycle can reach 16.5 s bound or 19 s unbound. Filesystem
stalls remain outside these deadlines. These are host software bounds, not
device freshness or end-to-end response measurements.

Mailbox producers validate their final forget ticket under the same lock as cleanup,
so a delayed producer cannot append erased identity data after completion.
Lock acquisition uses nonblocking attempts for at most 500 ms of contention;
a timeout refuses the append or cleanup rather than bypassing the lock.
This is a lock-wait budget, not a bound on filesystem open or fsync stalls.
Owner-link and rename producers also capture the exact setup before their
work, then require the same private progress digest when appending under that
lock. V2 consumers require the current target, receipt, walk and generation;
an old association cannot attach its name to a later setup.

An explicit mailbox target takes precedence over display names: another
target's link, rename or forget row survives even when names match. Every
unbound identity row, including an earlier alias or receipt-only row, holds
cleanup; a different current name or anonymous setup cannot prove another
person owns it. Nonblank malformed rows, including interrupted appends,
also remain intact and withhold completion on disk and in RAM.
Pending-marker recovery repeats mailbox cleanup while
the old progress remains hash-bound; once that attribution is gone, retained
identity-bearing rows withhold completion. Producers also reject the pending
marker, including the interval before old progress has been replaced.
While an erased marker awaits confirmed redo, setup also refuses a typed
forget notification about a different person. That conservative mailbox fence
does not undo Eyes' erase or the separate memory forget; the notification has
no authority to change this setup's target.

The trial remains draft/default-off. This correction needs its own two
exact-head privacy reads. Mac source tests and scheduling measurements do not
establish lamp timing or authorize recording, installation or switch-on.

### Benchmark carry-over, 1 December 2026

The [carry-over record](setup-benchmark-carryover.md) maps Mobile's ten items
to this required-face walk. The product owner's 28 November rule, reaffirmed
by the first builder on 1 December, keeps face enrollment required: no
name-only close or two-ask escape. The optional-face policy in item 5 is
deliberately not carried.

The app receives `asked` only after the current ask reaches accepted speaker
playback. Queueing or binding the ask is insufficient; closed steps and stale
playback cannot move the phone. A cut or dropped fixed first ask is repeated
in full within its existing retry cap, even when the person spoke. Trusted
walk lines bypass reply substitution; model replies cannot re-ask closed
steps, add step numbers, announce an unproved face save, or claim setup done.
No legacy face-save acknowledgement cache exists in the reply worker.

### Calls, skills and cancellation

Touch says “Pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.” then “Mmm, that feels nice.” The call
step says “Whenever you want me, start with 'Hey Lamp'. Give it a try when I
stop talking.” A second prompt is “Almost! Say 'Hey Lamp' one more time, a little
louder.” First accepted call: “That's me! Say 'Hey Lamp' whenever you need me.”
After three completed misses or the three-minute opportunity: “No worries. Just say 'Hey Lamp' whenever you need me.” Cut, gapped or unheard prompts return their reservation and retry after one second, then five seconds after repeated incomplete delivery. They never end `not_available`. The original wall-clock start is persisted across restart; a local monotonic bound also prevents a stalled wall clock extending the opportunity. A backwards persisted clock or an unusable fresh zero clock ends `later`, never success; restart cannot renew an unknown opportunity. A forward wall-clock jump may conservatively end the opportunity early as `later`, never as success. Missing call-source availability waits for that bound. Only whole playback opens an answer window; retries do not retune or manufacture accepted calls.
Detector-only events, echo, cut invitations and old acoustic samples cannot
supply acceptance. This step does not retune the product's call/window decision.

Try says “Want to see something fun? Say 'Hey Lamp, turn blue.'” Actual success
says “Ta-da! That's a skill. I can learn lots of them.” Make says “Now let's make
one together. Tell me something you'd like, like 'Hey Lamp, remind me to drink
water every 30 minutes.'” The completed skill is read back as “I made {skill}.
You can change it any time in the app.” An actual refused make changes subsequent examples to “tell me to stand up every hour”; pending approval or links are not refusal. The closing is “All done, {Name}! Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!” Missing
names use the nameless form. The five existing translations preserve these
lines and their dynamic slots.

Skill completion binds the current walk ID and cancellation generation, original
request/person and exact installed package SHA. The admitted person's target
digest must match the completed face step's durable target in the same bounded
walk snapshot; another known person cannot complete this walk's exercises.
The final mailbox check repeats the target and generation checks. Pending approvals, missing links,
refusals, background staging and unrelated light colors do not complete a step.
A long make activates only after its own news plays wholly; Voice keeps current
authority until the worker's acknowledgement or a ten-second timeout. The worker
acknowledgement itself is not success; only a validated completion row is. Privacy,
redo and changed attribution still revoke immediately. A native make success proved at its original current owner boundary may still report that completed action after its spoken reply is cut: the receipt binds the exact ready package, face, walk and generation, which are checked again at publication. Cancellation before that boundary cannot produce this receipt; an unproved late `on:true` remains refused. This never authorizes new work after cancellation. A current
visible face cannot invent a speaker for an unattributed request.

Only a whole current invitation opens the bounded 20-second answer window. Its
original timestamp does not renew when state is republished. Control phrases
must be bounded complete utterances; ordinary questions containing “start over”
are chat. Restarting the walk needs a fresh, attributable confirmation for that
walk. Pause and redo fence delayed evidence. Non-face failures are bounded,
with one coaching reminder and at most two failed attempts; exhausted or missing
hardware steps exit truthfully. Required face cannot be skipped as success.
Silence and off-topic speech are not failed attempts. Skill failures carry a
durably deduplicated call hash, so retransmitting one failure cannot spend both
attempts.
Pause, resume, name-decline and confirmed-redo mailbox controls carry the
current durable walk ID and cancellation generation. Old controls cannot
resume a later pause or reset a newer walk; changing that generation also
invalidates an unanswered confirmation.
The idle `explicit_start_required` state permits only a fresh start/redo request
and its bound yes/no confirmation. It does not reopen ordinary resume, name or
skip controls. The worker must also join the unchanged words to the proved
captured input; typed setup controls cannot bypass that provenance check.
Completed legacy progress needs no manual reset: the idle runner durably
allocates a missing or zero walk ID and advances its cancellation generation
before publishing this control state. This creates no invitation or start
authority. "Hey Lamp, redo the setup." asks for confirmation; only a current,
proved "Yes." to that question starts the walk.

A v2 face-forget acknowledgement retains the erased stable identity and
authority transition outside the model's answer. Its private setup notification
also binds the original walk, generation and receipt. The runner compares that
identity with the receipt's saved target digest before clearing the name or
face outcome. A delayed notification for another identity or an older walk is
refused. Legacy unbound forget packets cannot change v2 setup state.

The app receives all six IDs and actual step outcomes. `how_you_sound` reports
attempts separately from accepted calls, `tries_ok` 0 or 1 and `tries_need` 1.
The first spoken prompt waits for the local durable asked mark and its existing
1.5-second app lead; a storage failure cannot claim the step is ready. No face,
name, embedding or individual recognition score is sent in these app events.

## The face photos in "where you sit" (`LAMP_FACE_ANGLES`)

With the photos on (walk v1, the owner, 9 Dec) the walk stays four steps
and setup asks nothing about a face:

- **`where_you_sit`** seen done (the person sat facing the lamp) begins the
  four angles there (`Onboarding::begin_sit_photos`, `face_angles::begin`
  with `pending`), in the voice's own process, so their heartbeat and the
  app's choices reach them. The step ends once they end
  (`onboarding::photos_ended`, `face_angles::BY_PHOTOS`). Nothing is saved
  then: the captures wait in the eyes' memory (`HELD_FOR_US`, 10 minutes)
  under no name.
- **`who_you_are` is the name only.** No face question (the walk's own and
  the note's, `PHOTOS_ON_THE_NAMES_YES`), no held save; a
  `remember_my_face` or `forget_my_face` called during the walk does nothing
  (`known_faces::PHOTOS_NOT_BY_A_CALL`, refused at execution). It ends only
  on the name confirmed: the read-back's plain yes (the second route posts
  `onboarding::name_confirmed`) or `setup_step` `done` with `name`; a `done`
  with no name is refused and not taken. The walk's own reading and its
  face waits never end it.
- When it ends, the photos are settled (`settle_sit_photos`): done with a
  name, kept under it with `fresh` (the eyes forget whoever was kept under
  that name or with that face first, `People::forget_for_fresh`: re-onboarding
  replaces them, no rename question); any other end lets them go
  (`face_angles::discard_pending`). The heartbeat's `face_capture.pending`
  and `saved` say which; lamp-cloud tells the app `face.capture.saved`.
- **A walk keeps its order** (`Progress::order`, written as it begins): a
  step of today's order it never had is kept skipped, silently
  (`order_as_begun`), so a restart on another build never adds a step to a
  walk under way or over.

## The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`)

With the switch on (walk v1), the phone leads the walk and the lamp only
runs the step it is told (`onboarding::app_leads`, [cloud.md](cloud.md)):

- The app's `start`, `go` and `finish` reach the voice on its app socket
  (lamp-cloud only), answered at once from the walk's last view
  (`app_leads::View`, set on each heartbeat) and taken by the runner on its
  next tick (`Onboarding::app_command`).
- The runner's gate (`Onboarding::app_gate`): while the app leads, the walk
  leads only the step running or the one the app's `go` let run, then
  holds; a `go` for a step already ended redoes it (`redo_step`). The
  closing (`preferences_done`) is said on `finish` alone; `finish` leaves
  the steps not ended `later`.
- A redo by voice with the switch on (`redo_setup`, or a mailbox redo),
  during a walk or after setup is done, whoever leads, is never done: it is
  kept as `app_walk.asked` on the heartbeat and pushed as
  `onboarding.asked`, and the lamp says its own fixed line
  (`app_leads::REDO_IN_THE_APP`, in all seven languages,
  `in_language::LINES`): "To set me up again, open the app and choose
  Onboarding, then Re-onboarding." The model is told
  `onboarding::APP_REDO_NOTE` (say nothing about it). Re-onboarding starts
  from the app (`onboarding.start {"over": true}`). Off, a voice redo is as
  before.
- Never stranded: the app's `start` is waited for 30 s once the walk could
  begin (`app_leads::WAIT_US`), and, while the app leads, its next `go`
  for 30 s of quiet, counted only while the lamp may speak (the
  coordinator's `can_speak`), so from the end of the step's last line,
  never past 90 s in all (`app_leads::MOST_WAIT_US`); then the lamp leads
  itself as before, to the next step, never a redo asked by voice. A later
  ask from the app takes the lead back from the next step.
- The heartbeat's `app_walk` (`lamp_msgs::AppWalk`): `{order,
  controlled_by: "app"|"lamp", running?, asked?: {redo, at}}`.

## The walk's focus: no chat during setup (`LAMP_ONBOARDING_FOCUS`)

While the setup walk is under way (walk v1), the lamp does not chat; it
stays on the walk until it is done (the owner, 9 Dec). On unless
`LAMP_ONBOARDING_FOCUS=off` in the voice's unit; walk v2 keeps its own
runtime and steer note.

- **Functions.** A spoken or typed turn on the second route is offered only
  the walk's own (`onboarding::walk_tool`): `setup_step`, `redo_setup`,
  `remember_my_face`, `forget_my_face`, `not_telling_their_name`,
  `not_for_me`, `heard_my_name`, the `volume_*` functions, and
  `more_functions` when the few-tools door is on. No search, weather,
  skills, tasks, memory, timers, made skills, lights, desk offer or apps'
  tools: the filter is the outermost on the declared list
  (`worker::without_desk_offer_in_walk`), so a forced first-round call to a
  function left out is never sent. A skill is not run by its name from the
  heard words, and no running app takes a line meanwhile.
- **The note** every turn gets meanwhile (`onboarding::FOCUS_NOTE`): "(Setup
  is under way, and nothing else is done until it is finished. If their
  words answer what you last asked for setup, such as their name, a yes or
  a no, or that they touched you or called you, go on with setup as told.
  If they ask for anything else, do not do it and call no function for it:
  say in one short sentence, in their language, that you will get to it
  once setup is done, then ask your last setup question again, in the same
  words.)"
- **Memory.** A turn begun while the walk is under way is kept out of the
  journal (`remember::keep_out`), so memory's observation pass and the
  day's summary keep nothing from it. The name kept with the face at setup
  is kept as before.
- **Still works:** a spoken stop (answered in code, `spoken_stop`), the
  volume, `redo_setup` (one step or all), and the walk's own questions
  (the name and its yes, the face, touch, how they call the lamp).
- **Every line is the walk's answer.** While the walk is under way, a line
  with words is let out with no "Hey Lamp" and no 20 s window
  (`LAMP_SIMPLE_CALL`'s one rule, `worker::SIMPLE_IN_THE_WALK`; lamp-0c89,
  9 Dec: two answers said over 20 s after the lamp's words were held).
- **The face photos start on the name's yes.** With `LAMP_FACE_ANGLES` (walk
  v1), a plain yes to the name said back runs the setup face save itself
  (`second_provider::yes_save`), which starts the four angles as the
  model's `remember_my_face` would; never twice. Before, a yes to the name
  alone waited for the model to ask the face question and call the save.
  A no read after the name is journalled as counts only (`who_you_are
  read: N words, agrees, refuses, asks…`).
- **"How you sound" takes its call.** In walk v1 the detector's hearing of
  the name at `near::STEP_CALL_SCORE` (0.8) or more is the step's call,
  though under the busy-near rule's 0.95; and the whole of the step's name
  part takes a line that is only the name (in any of the lamp's languages,
  `attention::written`) as the step's, never as a chat's call.
- Once the walk ends (`onboarding.done`), every function and the usual chat
  are back.

## The step begun, told to the app (both walks)

The heartbeat's `asking` (`{step, at}`) is set in walk v1 too, not only in
walk v2: once the step led's own first line (its first note, or "how you
sound"'s call prompt) reaches accepted speaker playback
(`Onboarding::turn_sounded`, `ask_playing`), `at` being that moment in Unix
ms. It stays while the step is led and has no outcome. A redo of one step
or of the whole walk clears it, so the step redone is told again. lamp-cloud
pushes it as `onboarding.step` with `outcome` `asked` and answers
`onboarding.get` from it ([cloud.md](cloud.md)).

## Face photos from four angles (`LAMP_FACE_ANGLES`)

Off unless `LAMP_FACE_ANGLES=on` in the voice's, the eyes' and lamp-cloud's
units; in no product unit yet. With it on, `who_you_are`'s face learning is
to take the person's face from four angles, in order front, left, right and
down (as over a laptop), each kept as prints and the 112 by 112 faces they
came from ([eyes.md](eyes.md#four-angles-at-setup-lamp_face_angles)), and
the owner keeps or retakes each photo in the app
([cloud.md](cloud.md#face-photos-chosen-in-the-app-lamp_face_angles)).

**How the walk runs it.** The setup walk's first save of a new face in
`who_you_are` (`known_faces`' `at_setup` save, once every name check has
passed, never a rename) starts the phase in place of the eyes' `remember`
(`face_angles::begin`), and the model is told only that the lamp takes the
photos itself and to say nothing (`face_angles::TAKING`). The phase runs on
a thread of its own, off the interaction loop (`face_angles::run`):

- **Its lines** go through the say service as the lamp's own exact lines
  (skill `face-photos`), each waited for until it has played whole
  (`spoken`), so a capture never starts before its countdown ends. They
  answer the conversation the walk is in (`Says::exact_answers`): they wait
  for anyone heard and an answer owed, never for the walk's talk itself.
  With the switch on they are fixed lines (`language::Language::fixed`,
  from `face_angles::FIXED`): said in the owner's language and kept in the
  speech cache, warmed at start (`TtsCache::warm_lines`). Off, the lamp's
  fixed lines are as before and nothing more is rendered.
- **The shutter** is a short synthesized click, about 220 ms
  (`face_angles::shutter`: two bursts of noise, the mirror's slap and the
  shutter's close, with a low knock), played at the end of "Three, two,
  one." as one sound (`Says::played`), so its `spoken` is the shutter's end
  and frames count only after it.
- **The eyes' asks** (`angle_capture`, `angle_drop`, `remember_angles`) go
  on their socket from that thread, each with its own deadline.
- **The app's choice and reach** come from lamp-cloud alone, on the voice's
  socket beside the say service's (`/run/lampos-say/face.sock`,
  `face_angles::start_app_socket`, bound at start with the switch on): a
  line is taken only from a peer in `lamp-cloud.service`, by its cgroup,
  as the app's `mic.set` is (`say::Caller::Cloud`); any other is
  `authority`. No bus topic carries them.
- **The heartbeat:** `onboarding/pending`'s `face_capture` is the phase's
  state (`face_angles::heartbeat_now`), while it runs and a minute after,
  so lamp-cloud pushes `start`, `ready`, `ended` and `done`. `done` is there
  only once the phase is over, with `saved` (whether the face was kept); a
  phase that runs past its 6 minutes is given up (`Flow::give_up`) and is
  over too, `saved` false, so the app is never left waiting. A redo of "who
  you are" begins a new phase with the walk's id and a new `started_at`,
  which lamp-cloud tells from its start again.
- **"Who you are" is held open** while it runs, as a held save is
  (`face_save_held`, renewed every 15 s), so neither the face wait nor the
  give-up ends the step meanwhile. A face kept ends it as any save at setup
  does (`face_saved`, the name kept in their memory); no face kept
  (front not seen, the eyes refusing, the phase past its 6 minutes) lets
  the hold go (`face_save_let_go`), and the step ends as after a refused
  save, the face asked for once more after the walk.

Walk v2's face phase (`LAMP_ONBOARDING_WALK_V2`) does not run it: its
required-face runtime refuses these asks, and the four angles are not part
of that walk.

**The privacy line.** The phase opens with "I'll take a few photos of your
face. They stay only on this lamp, and a factory reset erases them."
(`face_angles::INTRO`): with the switch on, the walk says the photos stay
only on this lamp and a reset erases them, never that no picture is kept.
The face expressions question ("…keep no pictures") is another feature and
is unchanged.

**One angle** (`Flow::step`, each line said whole before the next action):

1. The cue: "Look straight at me." (front), "Now turn your head a little
   to the left.", "Now turn your head a little to the right.", "Now look
   down, like you're working on your laptop." (`face_angles::cue`).
2. "Three, two, one." (`COUNTDOWN`) with the shutter's click at its end;
   frames count only after it.
3. The eyes' capture (`angle_capture`): up to three frames at the pose
   within 8 s; none is `not_seen`. Front is required: front not seen ends
   the phase with nothing kept (`Action::Failed`), as a refused save; the
   other three may end `not_seen`.
4. With the app able to see the photos, the capture is offered (the
   heartbeat's `offered`, pushed as `face.capture.ready`) and the lamp says
   "Look at the photo in the app: keep it, or take it again." (`CHOOSE`).
   The decide time is first set 4 s for the line plus 10 s, then set again
   to 10 s after the line's real end (`DECIDE_MS`).
   - `keep`: kept, the next angle.
   - `retake`: the capture is dropped and the countdown said again, at most
     two retakes for an angle (`MOST_RETAKES`); a third retake keeps the
     last capture (`kept`).
   - No answer by the decide time: kept, `kept_no_answer`, the next angle.
5. **When the app can't see the photos,** nothing is said of the app and
   nothing waits: the capture is kept at once, `kept_no_app`, and the next
   angle's cue follows. The app says whether it can with
   `face.capture.reach` after trying the lamp's probe; no reach within 5 s
   of the phase's start (`REACH_WAIT_MS`, `face.capture.start`) counts as
   not reachable, so a capture taken sooner is held until the 5 s are up
   or the app answers. A reach may come again at any time: `true` turns the
   app step on from the next capture, `false` turns it off at once and ends
   a wait under way as `kept_no_app`. An app that knows none of these kinds
   sends no reach, and the walk still finishes.
6. After the four, the eyes remember the person from the kept captures
   (`remember_angles`), and the heartbeat's `done` (each angle's last
   outcome) is pushed as `face.capture.done`.

The lines are in all seven languages (`in_language::LINES`), and their
note test checks each.

Tests: `onboarding::face_angles::tests` (cue, then the countdown with its
shutter, before the capture; the shutter's length; the fixed lines in six
languages, and none added with the switch off; only lamp-cloud's process
handing over what the app said; no reach is the skip path with no line and no wait; the decide
time running out keeps `kept_no_answer`; two retakes at most; reach false
ending a wait and true turning the app step back on; front not seen; the
eyes' asks), `in_language::tests::every_fixed_line_is_said_in_each_language`.

## A step that was not ready, offered later

A step recorded `not_available` stays so in the file. When a later voice
has it, the runner offers just that step once the walk is over, at a rest
with someone there, never in the middle of another step. It is led like
any step to its end. Offered and left unfinished (they walked off, the
pause), it is offered again no sooner than a day later
(`offered_at_unix_s`), using the skill's `reoffer_after_s` (one day in the
shipped data). Its note is that step's `reoffer` in the installed skill;
the shipped touch re-offer is its first line, "Pet the top of my head.", with
no "One more thing:" since #4080 (the Reviewer-lead's P3 on #5809), and where you
sit's is said without the setup intro: its `reoffer` is also its short line
within a walk, so a later visit says its `later_reoffer` instead ("One more thing: sit
where you usually sit…", jarvis's P3 on #4095). A new key would be refused by an older
build reading the file; an older build says the short line, as before. Each
other shipped re-offer matches its former invitation.

### The face asked for once more (#5139)

"Who you are" may end done with the name only (the face refused, a save
that failed, or no answer to the face question; never with a name read
back and not said yes to, which ends it `later`, #5669), and then nothing the
person says is kept, since a conversation with nobody known in view keeps
nothing ([memory.md](memory.md)). On a lamp that keeps faces
(`LAMP_EYES_WHO_SOCKET`) the walk says so at that step's end (the line in
"The steps", step 2) and keeps `face_again` in the onboarding file. Once
the walk is over and the skill's `later_after_s` (30 minutes) has passed
since its end, at a rest with exactly one face in view (two make "your face"
no one's in particular), it asks for the face once more, in a note of its own (`skill::FACE_AGAIN`): "One more
thing: may I remember your face now, so I can remember things for you?",
with `remember_my_face` only after a clear yes, under the name they told.
"Who you are" is led again for the face only, its name already known: the
face saved ends it as a known face, so what they say is kept from then on.
It is the owner (`owner`, step 2) only when it is saved under the name told
at setup: the ask goes to whoever is in front half an hour on, so a guest's
or a family member's yes must not make them the owner (Thirteen's P2 on
#5328). The walk keeps that name for this ask only, as ids, never words:
`face_again_names` in the onboarding file, the `person_id` of the name and
of its first word (so "Marie" told and "Marie Curie" saved are one name),
read from the person's own line at step 2 ("call me …", "my name is …",
"I'm …", or a name alone; English only, so a name told in another language
keeps none and makes no owner), and taken when the ask is made. A save under
any other name is an ordinary known face, and the journal says which ("under
the name told at setup: the owner", or "not under the name told at setup: a
known face, not the owner"); a name said during the ask changes neither.
Test: `the_face_asked_for_once_more_is_the_owner_only_under_the_name_told`.
A no or silence ends it as the face wait does, with
nothing more said; the model's own `setup_step` report ends the ask and
leaves the step done. `face_again` is cleared when that ask is made, so a
pause, nobody there or a restart never asks a third time; a face saved on
the person's own ask before it, or a redo of the walk or of "who you are",
clears it too. In code, not the skill file: an older build refuses a new
key, and reads past the new field. Tests:
`a_name_only_end_says_memory_waits_for_a_face`,
`the_face_is_asked_for_once_more_after_a_name_only_walk`,
`the_face_asked_for_once_more_is_never_asked_a_third_time`.

### The owner's face linked to the typed name (#7501)

`owner` is set only by the face save that ends "who you are" (and the face
asked for once more, under the name told). A lamp set up before the field
(29 Oct), or one whose owner's face was saved later under another name, has
none, and nothing fills it in silently. With `LAMP_OWNER_LINK=on` (off unless
set) the owner's own "I'm <the typed name>", alone in view and seen saying
it, posts `{"owner_linked": "<face name>"}` to the mailbox
(`onboarding::owner_linked`); the walk keeps it as `owner` only while it
keeps none, trimmed, at most 64 bytes, and never over one, so a second link
or a link after setup's own save changes nothing. It is then an owner like
any other: dropped when the face is forgotten, moved by a rename, cleared by
a redo or a reset. The guards and the start-up line that counts the lamps in
this state are in [memory.md](memory.md), "The owner's face and typed name".

### While the model service refuses (#4265)

With `LAMP_SECOND_REFUSED_HOLD=on`, while the model service refuses the
lamp's turns (failure-notices.md, "The model service refusing"), the walk
begins nothing while turns are held and the step being led is not failed.
Once a minute the hold lifts and the walk goes on by itself. A step offered
as an invitation (privacy, how_you_sound, where_you_sit's opener) is
re-offered then, that invitation being the minute's try, and the model's
answer to it ends the refusal; only a line said in its own words on a failed
chat (#4263, `OwnWordsSaid`) does not. A step asked as a note (who_you_are,
preferences, touch, where_you_sit's ask) is asked again only after
`STEP_GIVE_UP_US` (90 s) and quiet, `MOST_UNSAID` (two) times at most. A step
that would end `failed` or `not_available` meanwhile is kept as `later`
instead, with one journal line, and offered again only after the skill's
`later_after_s` (30 minutes): a long refusal leaves setup's steps `later`. A
`later` re-offer cut that way gets its count back, and is offered again by
the `later` rules above. Off unless set.

### Held for the first update (#6284, `LAMP_FIRST_UPDATE`)

With `LAMP_FIRST_UPDATE=on` exactly (off, the walk is as above):

- While setup's first-update file (`/var/lib/lampos-setup/first-update`) is there and owed (`FirstUpdate::owed`: within 20 min of its `at_unix_ms`), a walk not yet begun waits: no intro, no invite, no rise. A walk begun (an outcome kept, its intro heard or a step asked) is never held. The file is looked at once a second at most.
- While held, as soon as lamp-update's `update/status` says its round brings a newer build (`UpdateStatus::brings_a_build`: the round's `target` newer than the running build, read a few seconds into `checking` before anything is fetched, or any phase after it; said after the file's date and not stale), the lamp says once per file, as the walk's own line in the owner's language: "I'm updating my software first. This takes a few minutes." (`FIRST_UPDATE_LINE`; vi "Mình cập nhật phần mềm trước nhé, mất vài phút thôi.", ja "先にソフトウェアを更新しますね。数分かかります。", zh "我先更新一下软件，需要几分钟。", ko "먼저 소프트웨어를 업데이트할게요. 몇 분 걸려요."). Already current, nothing is said.
- Once the file is gone or past its 20 min, or `update/status` says a round begun since the file ended for good (`idle`, its `last` begun at or after the file's date, any outcome but `self-switched`: lamp-update in a home can't remove setup's file), the walk begins as before, and is not held again this voice start. A switch restarts the voice, and the new voice holds by the same rules: the file gone, the walk begins on the new build.
- While held for an owed file, a person who talks to the lamp (a spoken line with words heard) is answered with no chat, only: "I'm still updating my software. Please wait a moment, I'll be ready soon." (`FIRST_UPDATE_WAIT_LINE`, the owner's ask on 12 Nov; vi "Mình vẫn đang cập nhật phần mềm. Bạn chờ mình một chút nhé, mình sắp xong rồi.", ja "まだソフトウェアを更新しています。少しお待ちください、もうすぐ準備できます。", zh "我还在更新软件，请稍等一下，马上就好。", ko "아직 소프트웨어를 업데이트하고 있어요. 조금만 기다려 주세요, 곧 준비돼요."). The walk's tick sets it (`set_updating`) and the second route reads it (`updating_words`), as it reads the walk's own lines. Once the walk is let go, lines get their chat as before.
- `update/status` is read off the walk's own bus (`Bus::latest`), on the walk's tick, with the file: no thread of its own.
- Records: `onboarding_first_update` with `state` `held`, `told` and `let_go`, once each. Tests: `onboarding::tests::without_the_first_update_switch_the_walk_begins_as_before`, `a_walk_waits_while_the_first_update_is_owed_and_begins_once_it_is_gone`, `the_first_update_line_is_said_once_when_a_build_is_fetched`, `a_stale_first_update_file_holds_nothing`, `a_begun_walk_is_never_held_for_the_first_update`, `a_person_heard_while_the_first_update_holds_is_told_to_wait`.

## Why a step is not_available

Each measured step needs these, by switch, checked at every poll of the walk:

- `how_you_sound`: `LAMP_SAY=on` (the say socket made), `LAMP_BUS=on` with
  the bus up when the session starts (the ears' subscriptions to
  `name/heard`, `ears/level` and `voice/state`), and onboarding storage
  started.
- `giving_way`: `LAMP_SAY=on`, `LAMP_BUS=on` with the bus up when the
  session starts (the feel's subscriptions to `body/joint_states` and
  `body/hand`), `LAMP_BODY_MOOD_SOCKET` (the body link), and onboarding
  storage started.
- `touch`: `LAMP_BUS=on` and the walk's own subscription to `controls/touch`;
  it is not part of the record below.

The session record `onboarding_inputs` names which one is false:
`{"kind":"onboarding_inputs","says","bus","ears","body","feel","storage","at_us"}`,
booleans only, no paths, recorded while the walk exists, once at the first
poll and again whenever one of them changes (row 10 on lamp-52e6, where
both steps were `not_available` with every switch set).

## Starting and redoing

It starts the first time the voice runs with the switch on and no step kept
yet, and someone is at the lamp. Each step begins after 3 s of quiet: no voice
the detector calls speech, words or none, no words heard and none of the
lamp's own, as [speaking-first.md](speaking-first.md) ("Someone at the lamp") counts it. A
request that heard no words holds it only through its speech, not through
its end's silence or the wait for an answer (on lamp-52e6 on 21 October the
lamp's fan had kept the privacy step from ever being offered). A walk left half done (they walked off,
the voice restarted) goes on at the first step with no outcome.

`redo_setup` names what to do again. "Lamp, let's redo the setup" is
`step: all`: every outcome is forgotten, and the walk begins again at the
next rest, a new walk that opens with the setup intro again. "Can we redo the touch step?" is `step: touch`: only that step's
outcome and its own counts (how you sound's prompts and tries, giving way's
tries) go, and every other step keeps what it ended with. Privacy is never
redone alone; it goes with `all`. A call that names no step, or a step the
walk doesn't know, reopens nothing and tells the model to ask which,
naming the step IDs in the `order` (on
lamp-06c1 on 28 Oct "redo the touch step" reached a redo with no step and
reopened every step). The step may be said as it is spoken, not only as
its ID (lamp-06c1, 18 Nov ~12:20-12:55: "where", "sitting", "where you
sit" and "who you are" four times were each refused, and the owner said it
again and again): the name is lowercased and trimmed, spaces and hyphens
become `_`, and a leading "the " and a trailing " step" go, so "the who
you are step" is `who_you_are`. A few clear names are taken too:
"where", "sit", "sitting", "seat" and "where i sit" are `where_you_sit`;
"who", "name", "my name" and "who i am" are `who_you_are`; "pet" and
"head" are `touch`; "voice", "sound" and "how i sound" are
`how_you_sound`. `all` is still taken only exactly, so a whole redo stays
explicit, and any other name reopens nothing as above. The IDs are still
not put in the schema as an enum (#5499, above). Skipping one step is
`setup_step … skipped`; skipping the rest is that for each step.

## Where it is kept

`LAMP_ONBOARDING_FILE` (JSON, mode 0600, written whole and renamed): each
step's outcome, when, step 1's framing, `opened` once "where you sit"
has said its intro this setup/redo and it was heard, and `face_again` with
`face_again_names` (ids of the name told, never words) while the face is
still to be asked for once more (#5139), `tries_said` (#5316), and
`harness_line`, what became of the sentence about Harness (#5488). Only the coordinator writes it.
The provider worker, which runs the model's functions, appends what the
model reported to a mailbox beside it (`FILE.told`), and the coordinator
takes that in twice a second. Once lamp-settings (#808) is merged this
moves there. Nothing leaves the lamp. A step this build does not know (a
later build's, after a roll-back) is read past and kept as it is: the file
is not refused, and the walk goes on with the steps it knows (#2110).

Each step is also in the session record: `onboarding_step` (asked, or its
outcome and framing), `onboarding_guide` (a word on where to move it, with
the face), `onboarding_stopped` (paused or nobody there),
`onboarding_redo`, `onboarding_finished` and, with
`LAMP_ONBOARDING_HARNESS_LINE`, `onboarding_harness_line`.

## The switch

`LAMP_ONBOARDING=on` and an absolute `LAMP_ONBOARDING_FILE` in the voice
service's environment. The coordinator passes the file to the provider
worker as `--onboarding-file`, and only then are `setup_step` and
`redo_setup` declared to the model. Without both: no function, no file
read or written, no turn
(`tools::tests::without_the_onboarding_switch_nothing_changes`,
`onboarding::tests::the_switch_is_on_only_with_on_and_an_absolute_file`).
While the lamp is leading a step it does not also say the hello.

### The nudge (`LAMP_ONBOARDING_NUDGE=on`)

Off unless set; off, the walk is as above. Row 10 try 4 on lamp-52e6 (the
second route, DeepSeek) found two things it changes:

- **A step the model ends is nudged once.** The model heard the name in
  lines of 4 and 10 words and called no function: it answered in talk. The
  coordinator tells the walk of each line the person finished (the input
  transcript). Once `who_you_are` has one line with words after its note,
  or `preferences` two (it asks two things), and the step is still open,
  the walk gives one note at the next quiet moment (3 s) to call
  `setup_step` now. The one for `who_you_are` says to wait first if the
  face question is still unanswered. Once per ask; the 90 s fail is as
  before.
- **"Who you are" falls back to the name heard.** Still not reported at a
  quiet moment at least 10 s after that note (so an answer on the face can
  come first), and the first line after the lamp spoke its question was one
  or two words (after an "I'm") with no question, yes, no, greeting or
  thanks, or a name spelled, alone or after the name said ("J-A-N-E.",
  "Jane, J A N E."), which is the name it spells ("Jane"; two letters stay
  as said, as initials; #5564): the walk has the model ask "Did I get that right, NAME?", unless
  its face question is still unanswered. The yes, no and greeting words
  are English only. A short yes line keeps
  the step done, as the model's `done` would (the face is kept only by
  `remember_my_face`); a no has it ask once more for the name, and then
  the step goes on as before, failing at 90 s. The name is kept in memory
  only, never in the session record.
- **"Where you sit" takes a steady face after a guide.** The face was seen
  in 39 of 40 looks, but the body's gaze kept nudging the head, so it was
  never still for 3 s. After a guide, any face whose centre stays within
  0.1 each way and its size within 20% of where the hold began, for 3 s,
  is done where it is, its framing kept, whether or not the head is still;
  a hand on the lamp (or one not freshly released) still holds it open. A
  face that moves starts the 3 s again where it is now, and one that never
  stays fails at 60 s as before. Before a guide, the rule is as above.
- **The walk waits for someone near before it asks.** Row 10 try 5 on
  lamp-52e6: with the seat empty, a person walking by in the background
  started `where_you_sit`, and its guides went on. Its first ask now also
  needs a face at least 0.14 high (the hello's near bar; seated, try 5's
  face was 0.14 to 0.18) seen without a break for 2 s. Before that the
  lamp says nothing (`with_the_nudge_the_walk_waits_for_a_near_face_that_stays`).

Each step the model ends also gets one `onboarding_nudge` record when it is
over: `answers` (lines with words), `nudged`, `reported` (the model called
`setup_step`), `name_asked_back` and `name_confirmed`; counts and booleans,
no words.

## The owner's language (#4473 (b))

The walk follows the language setting the voice reads at start
(`LAMP_LANGUAGE_FILE`, [second-voice.md](second-voice.md), "The owner's
language"): `en`, `vi`, `ja`, `zh`, `ko`, `fr` (#8381) or `da` (#9703). A
missing file, `en` or an unknown value is English, and English is exactly as
above: the same words, rules and lines, byte for byte. The new paths run only
for `vi`, `ja`, `zh`, `ko`, `fr` and `da`
(`crates/voice/src/onboarding/in_language.rs`).

**French (#8381).** Read as Vietnamese is, by whole words, on the line as
`plain` writes it: a hyphen is a space ("peut-être" is "peut être", "allez-y"
"allez y"), and a typographic apostrophe splits a word ("d’accord" is "d
accord", listed too). A strict yes or no is at most five words. "pas" is a
no word, as "không" is; the yes phrases that hold it ("pas de problème",
"pas de souci", "ça ne me dérange pas") and "pas mal" are taken out first.
"mais", "peut-être", "plus tard", "attendez", "euh" and "je ne sais pas" put
an answer off. The step words are "Étape un : " … "Dernière étape : ", the
walk opens "Bonjour ! Je suis votre lampe. Faisons connaissance. Quatre
étapes rapides, juste quelques minutes." and ends "C'est terminé !" ("C'est
terminé, {Name} !"). The lines say "vous" to the person, and the lamp speaks
of itself in the feminine, as its voice. Not checked by a French speaker,
and not walked on a lamp yet.

**Danish (#9703).** Read as French is, by whole words. A strict yes or no is
at most five words. "ikke" is a no word, as "pas" is; the yes phrases that
hold it ("hvorfor ikke", "ikke noget problem", "det gør ikke noget") and
"ikke dårligt" are taken out first. "men", "måske", "senere", "vent", "øh"
and "jeg ved det ikke" put an answer off; "tak" and "mange tak" go with a
bare yes. The step words are "Trin et: " … "Sidste trin: " ("Trin 2 af 7: "
… "Trin 7 af 7, det sidste: " in the walk Lamp leads by voice), the walk
opens "Hej! Jeg er din lampe. Lad os lære hinanden at kende. Fire hurtige
trin, bare et par minutter." and ends "Så er vi færdige!" ("Så er vi
færdige, {Name}!"). The lines say "du" to the person. Not checked by a
Danish speaker, and not walked on a lamp yet.

**Its fixed lines.** Every note keeps its English instruction to the model
("Say only this, …", "Ask exactly this: …"), and each quoted line in it is
said in the language, from the voice's own table (`LINES`): the skill's
lines in `skills/onboarding/skill.toml` and the code's own
(`PREFERENCES_HELLO`, `PREFERENCES_DONE`, `FACE_EXPRESSIONS_YES`/`_NO`,
`LATER`, `LAST_LATER`, and the closings with `harness_line::SENTENCE`). A line is translated as the walk hands it out (its
`tick` and its invitations), so the walk itself still keeps and compares
the English notes. A `{location}` or `{name}` filled in stays as it was
given (the privacy switch's location is the hardware profile's words). The
call name stays "Lamp", written in Latin letters in every language, since
lamp-name hears that word ("Hey Lamp" stays "Hey Lamp"). The table is in
the voice, not the skill: the skill's data is `deny_unknown_fields` in both
lamp-voice and lamp-skills, so a new key would be refused by every older
build reading it, and the code's own lines are not in the skill at all. A
quoted line not in the table (an edited skill file) is said in English.

**What it hears.** The answers are read by the same rules as in English
(`reading`): a strict `yes_or_no` for the consents (a short line: four words
in Korean, six syllables in Vietnamese, twelve letters in Japanese and
Chinese), the hello's answer, a question that is no answer ("?" or "？"), a
request to hear it again, a greeting, and a quiet-hours answer naming a time
or none. Vietnamese is matched by whole words, Korean by the start of a word
(its endings join the word: "밤에", "괜찮아요"), and Japanese and Chinese
anywhere in the line, since they have no spaces. Greetings are taken out
before a yes or a time is read ("晚上好" names no evening), and a request to
hear it again before a no ("没听清" is no no). A yes phrase holds a no word
but is a yes ("không sao", "問題ない", "没问题", "상관없어요"). "大丈夫です",
"いいです" and "괜찮아요" are as often a polite no, so none is a yes.

A consent and the hello's answer take only a **bare yes** (Reviewer-three's
P1s and Fourth's P2 on #4506). The line must be nothing but strict yes words
(or a yes phrase) and the language's few politeness words ("please",
"thanks", a polite ending; the `polite` row below). Anything more is no
answer, so "Có khi", "はい、後で", "好，或许吧" and "네, 그런데요" are no
yes, and the model's "Sorry, was that a yes or a no?" asks again. A strict
no still comes first, as in English. A line with a put-off word (a maybe, a
filler, a "wait", a "let me think" or a "but") or a question without its
mark is never an answer either: 吗 or 呢 in Chinese, a phrase ending in
ですか, ますか, でしょうか or かな in Japanese, a word ending in 까요, 나요,
니까, 인가요, 건가요, 는가요, 래요, 죠 or 지요 in Korean (unless the line is a
bare yes: "물론이죠"). In Korean a word with a trailing space in the table
("음 ", "그래 ") is a whole word, so "음악" is no "음" and "그래요" is no yes;
a one-syllable yes (네, 예, 응) is a whole word too, alone or with its "요",
so "예린" is a name and no yes; and a put-off is never a name ("잠시만요").
Hangul is matched by the syllable, so a refusal is listed in each form
("아니" and "아닙니다", "안 돼" and "안 됩니다"); 괜찮아요, 알겠어요 and 그래요
are asked again (a Korean customer's review of #4506). A casual 어
opening a Korean line is a yes, as 응 is, only when a bare yes follows it
("어, 해", "어 좋아"); otherwise it is a hesitation and drops, so a lone 어
(or "어…", which is heard as 어) reads as nothing, "어, 잠깐만" and "어,
근데" are put-offs and "어… 민수예요" is a name (a Korean commenter's note
on #4473). A Korean strict no after a
"but" (근데, 하지만, 그런데, 그렇지만, 다만) is a clear no at any length,
never put off, and it refuses: "고마워, 하지만 안 해도 돼" and "네, 근데
이름이 틀려요" are a no, while "네, 근데요", "아니, 하지만 해도 돼", a "but"
with another put-off ("글쎄, 근데 싫지는 않아요") and "아니면" ("or else")
after it ("좋아, 근데 아니면 말고") stay no answer. 그래 and 맞아맞아 are strict yeses,
"하지 않아도 돼" a strict no (but "굳이 묻지 않아도 돼요", "no need to ask", is none); 됐어 ("I'm ready" or "no thanks"), 다음 and
패스 are no answer and no name (the same commenter's second read). Once the hello is asked, it takes only that bare yes or a short
strict no (`yes_or_no`, as the face consent does). It's #4480's English
rule (`PUTS_OFF`, `PUTS_OFF_TOGETHER`, short or firm) made strict. English
keeps its own rules (#4469, #4480). An hour
counts with its own "o'clock" (十時, 十点, 열 시, mười giờ), since that is
already the time cue English needs a "from" or an "at" for. With the nudge
on, no name is taken from a line in another language, so none is asked back
and the model keeps "who you are". In Korean, the name `remember_my_face`
keeps (and the owner's name "who you are" keeps and greets) drops the casual
vocative copula (`language::without_vocative`, a Korean commenter's note on
#4473): 민수야 and 민준이야 are 민수 and 민준, not "민수야 님". 야 goes only
after a syllable with no final consonant and 이야 only after one with it; a
stem of one syllable keeps its 야 ("수야"), and a name ending in 아 keeps it
("지아"). The name is checked against what was heard as said.

| Words | vi | ja | zh | ko |
|---|---|---|---|---|
| yes | có, vâng, dạ, ừ, ờ, được, ok, okay, oke, đồng ý, đúng, chắc chắn, tất nhiên, ổn | はい, うん, ええ, いいよ, いいですよ, どうぞ, オッケー, ok, もちろん, お願い, そうです, 了解, わかりました | 是的, 是啊, 好, 可以, 行啊, 行吧, 对, 当然, 同意, ok | 네, 예, 응, "그래 ", 좋아, 좋습니다, 물론, 맞아, 맞습니다, 오케이, ok, okay, 알겠, 돼요, 됩니다, 그럼요, 넵, 넹, 그러세요, 당연, 허락 |
| no | không, ko, đừng, chưa, khỏi | いいえ, いや, だめ, ダメ, ない, 結構です, やめて, しないで, 嫌, やだ | 不, 没有, 别, 没 | 아니, 아닙니다, 아뇨, 싫, 안 돼, 안돼, 안 됩니다, 안됩니다, 안 해, 하지 마, 하지마, 하지 말아, 않, 없, 말아 |
| yes phrases | không sao, không vấn đề gì, không phiền, cứ tự nhiên, sao cũng được | 問題ない, 問題ありません, 構わない, かまわない, 構いません, かまいません, 気にしない | 没问题, 没关系, 没事, 不介意, 无所谓, 不错, 没错 | 상관없, 문제없, 문제 없 |
| strict yes (`yes_or_no`) | có, vâng, dạ, ừ, được, đồng ý, đúng, chắc chắn | はい, うん, ええ, いいよ, いいですよ, もちろん, そうです | 是的, 是啊, 好, 可以, 对, 当然 | 네, 예, 응, 좋아, 좋아요, 맞아, 맞아요, 맞습니다, 물론, 물론이죠, 물론이에요, 넵, 네네, 예예, 넹, 그럼요, 그러세요, 당연하죠, 당연하지, 좋습니다, 오케이, 허락할게요, 그래, 맞아맞아 |
| put off (no answer) | có lẽ, có thể, để mình nghĩ, để tôi nghĩ, để em nghĩ, để xem, chờ, đợi, chưa biết, không biết, nhưng, ừm, ờm, ơ, lát nữa, để sau, từ từ, nói chậm, kiểm tra, giải thích | ちょっと, 待って, 考え, わから, かな, ええと, えーと, えっと, そうですね, でも, うーん, ふうん, たぶん, 多分, あとで, 後で, ゆっくり, 確認, 説明 | 想想, 想一下, 好像, 等, 不知道, 对了, 但是, 可是, 也许, 可能, 嗯, 呃, 以后再, 稍后, 晚点, 慢点, 解释, 一会儿 | 나중에, 천천히, 설명, 확인, 잠시, 그래서, 글쎄, 잠깐, 생각, 예를, 근데, 하지만, 아마, 그런데, 그렇지만, 그래도, 어쩌면, 혹시, 이따, 다음에, 모르겠, 아직, 다만, "음 " |
| a question without its mark | | ですか, ますか, でしょうか, かな (ending a phrase) | 吗, 呢 | 까요, 나요, 니까, 인가요, 건가요, 는가요, 래요, 죠, 지요 (ending a word, unless a bare yes) |
| strict no | không, ko, đừng, sai | いいえ, いや, だめ, ダメ, 嫌, やだ, 違, 結構です | 不, 没有, 别, 错 | 아니, 아닙니다, 아뇨, 싫, 안 돼, 안돼, 안 됩니다, 안됩니다, 안 해, 하지 마, 하지마, 하지 말아, 말아, 틀려, 하지 않아도 |
| polite (may go with a bare yes) | ạ, nhé, nha, rồi, làm ơn, cảm ơn | お願いします, お願い, どうぞ, です, よ, ね | 请, 谢谢, 的, 啊, 呀, 哦 | 부탁해요, 부탁합니다, 부탁드려요, 주세요, 감사합니다, 고마워요, 그렇게 하세요, 그러세요, 해도 돼요, 하세요, 돼요, 됩니다, 해요, 해, 요 |
| about the hello | chào, lời chào | あいさつ, 挨拶, こんにちは | 打招呼, 招呼, 问好, 你好 | 인사, 안녕 |
| greetings | chào buổi sáng, chào buổi chiều, chào buổi tối, xin chào, chào, alo, hello, hi | こんにちは, こんばんは, おはよう, やあ, もしもし, ハロー, hello | 早上好, 下午好, 晚上好, 你好, 您好, 早安, 晚安, 嗨, 哈喽, hello | 좋은 아침, 좋은 저녁, 안녕, 여보세요, 반가워, 반갑, 하이, 헬로, hello, hi |
| again | lặp lại, nói lại, gì cơ, cái gì, nói gì, sao cơ, chưa nghe, không nghe, nghe không rõ | もう一度, もう一回, もういちど, なんて, 何て, 聞こえない, 聞こえなかった, 聞き取れない, 聞き取れなかった, 繰り返 | 再说, 重复, 什么, 没听清, 没听到, 听不清, 再一遍, 啥 | 다시, 뭐, 못 들었, 잘 안 들, 안 들려, 안 들렸, 못 알아들, 한 번 더 |
| no no in them | xin lỗi | | 不好意思, 不客气 | |
| a time (with any digit) | sáng, trưa, chiều, tối, đêm, khuya, nửa đêm, sau, trước, hai giờ … mười hai giờ | 夜, 朝, 午前, 午後, 夕方, 昼, 深夜, 真夜中, 以降, 以前, 過ぎ, 二時 … 十二時 | 晚上, 早上, 上午, 下午, 中午, 凌晨, 半夜, 午夜, 夜里, 以后, 之后, 以前, 之前, 两点, 二点 … 十二点, 点钟 | 밤, 아침, 저녁, 오후, 오전, 새벽, 낮, 자정, 정오, 이후, 이전, 전에, 후에, 한 시 … 열두 시, 한시 … 열두시 |
| quiet, hours | yên lặng, im lặng, yên tĩnh, giờ, tiếng | 静か, 時間, 音 | 安静, 时间, 小时, 时段 | 조용, 시간 |
| a name told | tên, gọi tôi, gọi mình, gọi em, gọi anh, gọi chị, tôi là, mình là, em là; or 1 to 3 words alone | と呼んで, って呼んで, 名前は, 私は, わたしは, 僕は, 俺は; or 1 to 6 letters alone | 我叫, 叫我, 我是, 名字; or 1 to 6 letters alone | 이름, 불러, 저는, 나는; or 1 to 2 words alone |
| not a name | khỏe, đây, sẵn sàng, bận, mệt, lamp, ừm, à, hả | 元気, 大丈夫, ここ, すみません, ごめん, 忙し, 疲れ, lamp, えっと, うーん, あの | 很好, 这里, 对不起, 抱歉, 忙, 累, lamp, 嗯, 呃, 那个 | 괜찮, 여기, 미안, 죄송, 바빠, 바쁘, 피곤, lamp, "음 ", "어 ", 저기, 잠시, 잠깐, 글쎄, 나중, 아직, 그냥, 몰라, 모르겠, 램프, 헤이, 됐, 다음, 패스 (a leading "어 " is a yes or drops, above) |

Like English, "one" is no hour (一点 is "a little" in Chinese), and a name
is never a question, a yes, a no, a greeting or a request to hear it again.
Tested in `onboarding::in_language::tests` (each language's yes, no,
question, hello, quiet hours and name; every fixed line in each language,
each note still one written turn; an unknown language as English) and
`the_walk_hears_and_says_its_lines_in_the_owners_language` (the walk in
each language, from "where you sit" to "preferences" done and the face
question's yes and no). The translations want a native speaker's check.

## Tests

`onboarding::tests`, with a scripted room and face: the steps walked in
order and kept across a restart; a step skipped and the walk redone; a
step that fails saying what to do and moving on; the pause and an empty
room stopping the step being led; the nearest face as its framing.

## Not shown

A lamp run with a person (lamp-52e6, by the coordinator), which is to
measure: seconds per step from asked to outcome, steps redone or skipped,
step 1's guiding notes before the framing held and the face size and
centre reached, whether every line was the model's and short, and the
whole time. Whether the model calls `setup_step` reliably, and whether
"turn my head toward you until I'm facing you" without a side is enough for a
person.

## Physical privacy step (#841)

Privacy is an explicitly measured step, not a model-reported success. The
`onboarding` core skill, granted `core = ["onboarding"]` in `[permissions]`
(the runtime knows it by that declaration, not its name), reads
`onboarding/pending` and asks the existing say
service for the exact invitation token. The runner retains the words, evidence
and persistence; there is no second conversational runner and no automatic
voice fallback when the skill is absent. Stale, skipped, redone or restarted
attempts cannot borrow another invitation. This bridge adds no model tool and
grants no microphone, camera or body authority.

`onboarding/pending` also says `walk` (#4367): true while the walk is under
way (`Onboarding::under_way`: from its start to every step's outcome, the
gaps between steps and a redo included, and while its progress is not yet
read), whether or not an invitation is pending. The steps the model leads
by talk (where you sit, who you are, touch, room sounds, face expressions,
preferences) hold no invitation, so a skill that keeps out of setup, as Head
pat and Head pat wiggle do, gates on `walk` as well as on `invitations`.
An older voice leaves it out, read as false. It also says `done_at_unix_ms`
once the walk has handed out its done line (#5812, "The walk's end is dated
once, for the app" above), and `walk_id` and `steps_ended` (#5979, "Each walk
step's end is dated, for the app" above).

Privacy is led first, before step 1, whenever it is available, though its
record keeps the table's place. It is available only with a verified switch
location (below) and Controls' privacy receipts, `LAMP_PRIVACY_CONTROLS=on`
(the `privacy_bus.rs` worker): the GPIO
privacy worker sends no receipt, and without one no invitation could ever be
offered, so the step is `not_available` and the walk goes on. The product's
`lamp-voice.service` sets `LAMP_PRIVACY_CONTROLS=on`, as `lamp-controls.service`
does; privacy is still `not_available` there, since it sets no
`LAMP_ONBOARDING_HARDWARE_PROFILE` (below).

With the receipt source on, a receipt that never shows the switch open and
fresh (faulted, stale, a reader that stopped) would hold the walk at privacy
with nothing offered. That wait is bounded by the sitting step's give-up time
(60 s, `SIT_GIVE_UP_US`), counted only while nothing is offered or in an
attempt: past it privacy is recorded `not_available`, the journal gets one
`onboarding_stopped` row (`why: no_open_privacy_receipt`) and the walk goes on.
The next open, fresh receipt makes privacy available again and it is offered
then, as privacy always is once available. Never done: the bound adds no
evidence. A restart re-arms the wait.

The runner gives the model two short sentences to say and nothing else,
about 3-5 s spoken: "Find my privacy switch <verified location>. Close it,
then open it again." (`onboarding.steps.privacy` in the skill data; closed =
microphones off, so the words end with the lamp hearing). The attempt is
armed as the invitation's turn begins (its words taken for that turn, the
`onboarding_privacy_armed` row), not when the turn ends: a fresh close from
then on counts, even while the lamp is still saying it. That close mutes the
lamp as any physical mute does, ends the voice cycle with the close as its
candidate and is neither a failed try nor a new offer; the next cycle
completes on the fresh open as below. On the lead's 52e6 run (21 October) the
person closed the switch 13 s after the offer while a longer invitation was
still being said, nothing was armed yet, and the step was offered again and
skipped. Words are given only for a baseline the attempt can arm with
(`privacy::armable`); if arming still fails as the turn begins, the words
already being said spend no try: the same try is offered again once the
switch reads open (an `onboarding_privacy_arm_failed` row), and the offer's
90 s give-up bounds a failure that keeps coming. A close stamped before the
invitation began is not its answer. An
invitation that ends without being heard whole (cut off, a playback gap: the
turn's shared `heard_whole` proof) drops the armed attempt and can be retried
once, then skipped. One of which nothing played at all (`no_audio_answer`, or
a turn that ended unsettled before its first audio: the route failed, the
service stopped, a privacy gap) was never said, so it is no try (#3754). A
failure notice played in place of words that never came is none of the
invitation's audio either (lamp-52e6, 29 Oct 07:35: a chat refused with HTTP
402 played only the notice, and every prompt was taken as cut): it is
offered again once the voice can speak, `MOST_UNSAID` (2) times at most, then
the step is `not_available`, never `failed`, with an
`onboarding_privacy_try` row whose `why` is `"invitation not said"`. Giving
way and how you sound do the same with their own rows. An invitation
played to its end with a gap in its playback and nobody's turn taken over it
(`Delivery::Gapped`: on lamp-52e6 on 28 October the lamp yielded to its own
voice and resumed, every word said, #4035) was heard: privacy keeps its
attempt armed as after a whole one, and how you sound opens its try's window
(below). Giving way, before any push began, takes it as one not said, under
the same `MOST_UNSAID` bound and counter, its row's `why` `"the invitation
was played with a gap"`. A model-led step whose
90 s run out after its conversation ended (20 s of quiet) is asked again too,
twice at most, and fails only after that. Software mute, sleep, an initial open level,
and model `setup_step done` are not evidence of physical close followed by
open.

Controls' existing fence provides the publisher, reader and acquisition
identity through the same privacy worker channel. Close observation only
captures bounded evidence in memory. The outer service persists a close only
after the voice's own revocation and verified teardown. That proves the
microphones closed. The camera (#1802): on every mute, before any record or
onboarding work, the voice tells the eyes `{"camera":false}` (and a voice
cycle that ends any other way says it as it goes, `EyesLink` on drop), so the
camera no longer waits out the eyes' 1.5 s permit timeout. When a close is
taken as evidence and the eyes' `eyes/camera_closed` publisher is alive on
the bus, the voice also sends `{"close_receipt":N}` (N a fresh random token,
kept with the close in `privacy-pending.json` as `camera`). The eyes answer
on `eyes/camera_closed` (`lamp_msgs::CameraClosed`, `{"close":N,"released":
bool}`, kept as the topic's latest) once the capture device's stop has
returned with the camera shut, never while it is open. On reopening, Done
needs that receipt: from the source `eyes`, for this N, `released: true`,
and stamped within 2 s of the ask (`CAMERA_RECEIPT_MS`). Then Done's note
claims the microphones and the camera. A receipt for another close, one
that says the stop faulted, a late one or none makes the step Failed
(`onboarding_privacy_camera`, `not_proven`, with why): the camera was to be
proven and was not. Without eyes configured (`LAMP_EYES_PERMIT_SOCKET`
unset), or without their receipt publisher on the bus (eyes without
`LAMP_BUS=on`, or older eyes), the camera is `not_available` and Done claims
the microphones only, as before. Whether it was asked (`onboarding_privacy_camera`,
`asked` or `not_available`) is written to the session's records by the mute
itself, since the mute ends the cycle at once. Muting never waits for the eyes; only the
proof reads their receipt, and only when the switch opens again. What a
receipt shows is that the eyes' process stopped and closed the V4L2 device
without a fault (STREAMOFF, buffers freed, file closed), not that the
sensor or its light lost power. A close read just before the
invitation began is the person acting early: the attempt is
offered again (within the two-try budget), not failed. The normal no-audio
privacy wait is unchanged. A later voice cycle can complete the step only
with fresh, advancing evidence from the same physical source and its normal
input-readiness gate. Source/clock changes, failed cleanup and missing evidence
leave the step incomplete. An attempt expires after five minutes, evaluated
on reopening; expiry never changes the switch or capture authority.

The product reserves `/var/lib/lampOS/voice/onboarding/` as private state, with
`progress.json` as the canonical progress path. Pending proof and bounded
retry metadata stay beside it. Completion is saved by attempt identity before
pending evidence is erased, so a crash does not repeat an acknowledgment.
A new service invocation discards unfinished close proof, and any
`privacy-pending.json.next-*` or `progress.storage-next` a crash left
mid-write, before its first privacy wait; normal physical-mute cycles within that service retain it.
Software mute or an unreadable source discards prior proof after cleanup. A
failed discard disables onboarding proof for that service while leaving the
normal privacy wait unchanged. Factory reset wipes all contents, including
temporary/mailbox files, and preserves the installed core skill. There is no implicit import from arbitrary
legacy environment paths.

The step also needs `LAMP_ONBOARDING_HARDWARE_PROFILE` naming an absolute path
to a hardware-owner supplied regular JSON file:

```json
{"privacy_switch_location":"<verified location on this hardware>"}
```

This is a schema example, not a location to deploy. No profile is supplied or
guessed by default. The loader rejects symlink files, malformed/unknown fields,
files above 4096 bytes, and empty/control-containing location phrases or
phrases over 160 characters. Missing valid location evidence keeps privacy
unavailable. Read the profile once in storage initialization, not on the interaction loop.
The product unit sets `LAMP_ONBOARDING=on` (`deploy/product/lamp-voice.service`)
but no `LAMP_ONBOARDING_HARDWARE_PROFILE`, so on a product lamp the privacy
step stays unavailable and its lines are never said (#4141).

Immediate feedback remains independent of progress writes. A single storage
worker belongs to the whole service, including its physical-mute cycles;
progress, invitation budget, checkpoint and mailbox operations use its bounded
ordered queue. The interaction loop only submits or polls without waiting.
There is one operation in flight and bounded pending state, not one thread per
write. Late completions cannot restore an invalidated attempt: an epoch fence
hides old results immediately and a durable invalidation runs after any old
write before the tutorial resumes. No worker completion grants capture
authority. A slow or failed store can defer tutorial progress while normal
voice and physical privacy keep running. A new invitation is not published
before its budget commit, and Done is not acknowledged before its matching
progress commit. The provider keeps appending its bounded mailbox messages in
its separate process; the runner reads them only through the storage worker. The target is acknowledgment within
500 ms after accepted proof. Full device latency, slow-storage responsiveness,
and the physical close/open walkthrough remain unverified until measured on an
exclusively leased lamp. Local tests do not establish those hardware results.

Known limit: the say service trusts the skill name a process gives. A process
in the `lampos` group that reads the invitation token from the bus could ask
for the same invitation; it gets no data, only the lamp saying the invitation
the runner already offered.

## How you sound (#1803)

The person calls the lamp by name from their usual seat; the lamp learns how
loud that call is at the room microphone, for the busy-near rule's bar
(`lamp-near-call`, [attention.md](attention.md), Fourth's #753). The runner is
`crates/voice/src/onboarding/near.rs`, modelled on the privacy step: one exact
invitation token per prompt on `onboarding/pending` (`step: how_you_sound`),
asked for by the same core skill (a step it does not know, from a newer voice,
is read as `unknown` and its token still asked for: the say service decides), and only the prompt's complete playback opens
a try. A prompt counts once its budget commit lands, before it is published;
one dropped before the model took it (nobody there, the pause) is given back.
It counts across a restart only once its invitation was heard (#3754): the
commit marks it unheard (`near_call_unheard`, `sentence_unheard` in the
progress file, the prompt's number), and the mark is cleared when its first
audio reaches the speaker (the coordinator's latch, #3831) or its turn ends
said. A voice that starts and finds the mark still on the count gives that
prompt back, so the next offer is the same prompt number
(`Progress::give_unheard_back`, only on the voice cycle's first load, never
after a fence). On lamp-06c1 (30 Oct 04:42, stable 8670) the voice exited
right after prompt 2 was handed over (`say: dropped (runtime_failed)`, no
first audio), the next voice asked prompt 3 with one try made, and the name
part failed one prompt early. In a running voice nothing changes: an unsaid
prompt is given back there as before. An older voice reads past the marks
and counts the prompt. A prompt is given back at most once per part per
setup or redo (`near_call_given_back`, `sentence_given_back`, cleared with
the counts on a redo), so an invitation that itself stops the voice is
counted on the second restart and the step still ends, instead of looping
until systemd stops restarting the voice. Tests:
`a_restart_before_a_prompts_first_audio_leaves_that_prompt_owed`,
`a_prompt_whose_first_audio_played_stays_counted_across_a_restart`,
`a_second_restart_before_first_audio_counts_the_prompt`,
`a_second_restart_before_a_sentence_prompts_first_audio_counts_it`.
One cut before it played whole (someone spoke over it: an office's voices, or
the person answering early, as on lamp-52e6's row 10, try 1), or answered
over its last word (below), is offered again with its own number and spends
nothing, twice in a step at most (`MOST_REOFFERS`, kept through absence); a
third such prompt counts. Its record
says `offered_again`. A prompt said through a playback gap with nobody's turn
taken over it (`Delivery::Gapped`, #4035: on lamp-52e6 prompt 1 was "cut"
three times by the lamp yielding to its own voice and the step failed early)
was heard, so it opens its try's window as a whole one does, and a call or a
sentence in it is a try (lamp-29e7's re-test, 29 Oct 09:36:27: prompt 3
played with a gap opened no window, the next two calls went to the chat as
"answered as a call", and the model counted them itself). With nothing heard
in the window (no name, no line), it spends neither the budget nor these two
re-offers: it is offered again as a prompt never said, `MOST_UNSAID` times
at most, then the step is `not_available`; its row's `why` is `"the prompt
was played with a gap"`. Tests:
`a_call_after_a_prompt_said_with_a_gap_is_a_try`,
`a_sentence_after_a_prompt_said_with_a_gap_is_a_try`,
`a_prompt_said_with_a_gap_and_no_call_after_it_spends_nothing`.

**What each prompt says (#3702).** The tester on lamp-29e7 (28 October)
said a bare "Lamp" four times, never told what to say or how many calls were
wanted. The first prompt names the phrase the name detector knows ("Hey
Lamp", [name.md](name.md)) and says it asks until it has heard three (`TRIES`). Each later call
prompt answers the last try judged in this voice cycle: accepted,
`near_again` ("Got it. Say 'Hey Lamp' once more."); not accepted (any refusal, or answered
early), `near_missed` ("I didn't catch that. Say 'Hey Lamp' again, from your
seat."), never the first prompt again. Before any try is judged (a first
prompt cut, or a new voice cycle), and after the person left, a pause or a
mute, the first line is said. The phrase is
never a prompt's last words: a name begun in its last 0.5 s would be taken
for an early answer. `near_missed` is optional, as #3769's lines are;
without it a miss says the first line. The sentence part keeps its own prompts.
Tests: `each_call_prompt_answers_the_last_try_and_only_the_first_explains`;
`every_way_a_person_calls_gets_its_line` ("Hey Lamp", "Hey, Lamp" and a bare
"Lamp", heard or missed, at a 4, 22 and 30 dB rise, and a sentence without
the name: a heard call is "Got it. Say 'Hey Lamp' once more." at any loudness, since a try
does not judge loudness, and anything else "I didn't catch that. …");
`a_call_over_the_prompt_is_asked_again_with_the_same_line`.

**A try.** At the moment the prompt's whole playback is known, the runner reads
the Unix clock: that is the prompt's end. The coordinator's monotonic clock is
used only for the try's deadline and to catch a clock jump; it is never taken
for a Unix time. Evidence comes from the bus, dated by its headers:
`name/heard` (a hearing begins at the header's time less `ago_ms`),
`ears/level` (mic1's level and the room's quiet, every 100 ms) and
`voice/state` (when the lamp spoke). Collection runs to 7 s after the prompt's
end (the 6 s window plus the 1 s rise of a hearing begun at its very end),
keeping 1.5 s of earlier history so the half second of the lamp's own speech
before a hearing is known; the try is judged 0.3 s after that for delivery.
That 7.3 s is only for a try where no sure call is heard. A sure call (a
`name/heard` at 0.95 or more begun in the window, or over the prompt's last
word) is judged as soon as its own second of rise is in, 1.3 s after it began,
about 0.7 s after its final hearing; and the next prompt, its answer ("Got it. Say 'Hey Lamp' once more." or
"I didn't catch that. …"), waits only 0.5 s of quiet (`ANSWER_QUIET_US`),
not the walk's 3 s, so it follows the call as a reply would (the
Reviewer-lead's P3 on #4001: a call 1 s into the window was answered about
6 s later). A hearing under 0.95 is no call alone and
may still count by its words, so it is judged at 7.3 s as before, and its
line's words still pending then (`TEXT_WAIT_US`, below) hold the judgement
until they come or the wait ends. It is never judged early: its line's End,
which says the words are on their way, comes 0.4 to 1.5 s after its speech,
after its second of rise (Thirteen's finding on #4014). The rules are the
same; only a second name heard after the verdict is past the try, not a
`TwoHearings` refusal. Tests:
`a_heard_call_is_answered_at_once_not_after_seven_seconds`,
`with_nothing_heard_the_try_is_judged_at_seven_seconds`,
`a_weak_hearing_with_words_pending_waits_for_them`,
`a_weak_hearing_whose_line_ends_late_counts_by_text`.
`lamp_near_call::near_try` judges it: one hearing in the 6 s at 0.95 or more,
mic1's largest rise over its quiet in the second after it began, and the lamp
not speaking from 0.5 s before the hearing to 1 s after (speech elsewhere in
the window does not spoil it). The prompt itself counts as the lamp speaking
until its end, so a name begun in the half second after it is refused as the
lamp speaking (its own tail or echo).

**A call heard by speech to text counts too** (#3923). lamp-name misses some
voices on some lamps: on lamp-29e7 (build 8001) the tester said "Lamp" the
same way four times and only prompt 2 counted; 1, 3 and 4 were refused "the
name wasn't heard" with `heard: []`, while the second route's speech to text
heard each bare "Lamp". So a line told the second route as the step's call
(`StepCall`, below) whose words were the lamp's name alone (`name_alone`:
"Lamp", "Lamp.", "Hey Lamp", "Hey, Lamp.", "Hey Lamp!"; with a language
other than English, also the name alone as that language's speech to text
writes it, as [second-voice.md](second-voice.md) lists: 「エイランク。」,
「Aランク。」, 「ヘイ、マンプ。」 or 「前。」 (#4866) in `ja`, "Hây lăm." in `vi` but not a bare "Làm!" or "Này, làm.", #4473) is
told back as
`ProviderOutput::StepCallHeard`, before its idle `TurnComplete`. The
coordinator kept when that line's speech began and ended (its candidate's
trigger, and its End; not the oldest speech block kept, which can be a sound
from before the line: on c0a4 that start was 2.5 s early) and hands them to the step (`Onboarding::near_text_call`; record
`onboarding_text_call` with `taken`, and `began_unix_ms` or the `why` it was
not taken), which maps it to the Unix clock by the
prompt's end read on both clocks, as `holds_reply` does, and keeps it as
evidence only while the name part listens for a call. `near_try_with_said`
then counts it as a hearing: the same 6 s window, one call a try (two
separate calls, by either path, are two hearings), the same lamp-spoke guard,
and the rise from mic1's largest level over its quiet in the second after the
line began, `own_voice` readings left out. A line and a hearing begun within
1 s of each other (`ONE_CALL_MS`), or a hearing begun inside the line however
far in (a slow "Hey, … Lamp", or a cough before it that speech to text left
out), are one call; so are two hearings of the detector begun within 1.5 s
(`ONE_HEARING_MS`), or both inside one such line (c0a4: one "Hey Lamp" heard
twice, 1.1 s apart), at the first one's start and the surer score; calls
said further apart stay two (so a quick "Lamp. Lamp." under 1.5 s is one
try, not refused as heard more than once): a hearing at 0.95 or more
stays the detector's (`heard_by: name`, its score kept); one under 0.95 that
the line confirms counts as `heard_by: text`. A hearing under 0.95 with no
such line is still refused as unsure: the detector's bar is not lowered. A
try heard by text keeps no score (`score` absent, `heard_by: text`); an older
file, with a score and no `heard_by`, reads as heard by the name, and the bar
file and the kept tries accept either (`Try::heard_surely`). A line of the
name begun over the prompt's last word is answered early, as a hearing is
(below). A sound with no words, "Lamp is broken", or any other words never
come back as `StepCallHeard`, so they are never a call by text. When a call's
line began in the window and ended with its words not back yet, the try's
judgement waits for them at most 1.5 s more (`TEXT_WAIT_US`): a "Lamp" begun
near 6 s has its words back about a second later; once its turn ends
without `StepCallHeard` (its words were more than the name, or none), the try
waits no longer. Only that turn's own end clears it: a finished transcript
names no line, and an earlier line's late words would have emptied the call
line's place (the Reviewer-lead on #4006). A slow "Hey, … Lamp" whose pause ended early
(`--early-end-ms`) and went on as a new turn keeps the start of the line
given up (`a_slow_call_whose_pause_ended_early_keeps_its_start`). Known limit: a call heard only by text starts at the line's trigger,
a few blocks into its speech, so a breath or a sound just before "Lamp" moves its rise
window earlier, and the call's loudest moment may fall past it. Tests:
`lamp_near_call::tests::a_line_heard_as_the_name_alone_counts_with_its_rise`,
`without_a_line_of_the_name_alone_the_detectors_bar_is_unchanged`,
`a_line_and_a_hearing_begun_within_a_second_are_one_call`,
`three_calls_heard_by_text_alone_make_the_bar`,
`old_and_text_files_read_and_odd_mixes_do_not`;
`onboarding::near_flow_tests::a_call_heard_only_by_text_counts_with_its_rise_and_says_so`,
`a_call_heard_by_text_and_by_the_detector_is_one_try`,
`a_call_by_text_begun_over_the_prompt_is_offered_again`,
`a_call_begun_late_has_its_words_waited_for_a_moment`,
`three_calls_heard_only_by_text_keep_a_bar`;
`second_provider::tests::a_line_with_no_words_is_never_told_as_the_steps_call`;
`coordinator::tests::second_route::a_bare_name_heard_by_text_reaches_the_step_as_its_call`.

**A call begun over the prompt's last word is not a try.** People start
answering as the lamp finishes: on lamp-52e6 (row 10, tries 2 and 4) the name
began 237 to 478 ms before the prompt's end. A name heard at 0.95 or more,
begun up to 0.5 s before the end (`OVER_PROMPT_MS`, the call wait's
`CALL_BEFORE_US`), whose final hearing came after it, is the person answering
early: the voice holds its reply as to any call (`call_began_ms`), but it is
not measured. Its sound sits under the lamp's own voice, and the ears flag
`own_voice` for 0.5 s past the end (`lamp-ears`, `own_tail_ms`), so the second
after it would give the room after the call, not the call; nor is it told from
the lamp's own last word heard as its name (`lamp-name`'s `not_self.rs`). So
the prompt is offered again with its own number and spends nothing, under the
same `MOST_REOFFERS` as a cut prompt; once those are used it counts as a try
not accepted. Its record says `why: answered_early` and `offered_again`. One
begun earlier, or over before the end, is not the call. Tests:
`a_name_begun_over_the_prompts_last_word_is_offered_again_not_measured`,
`the_lamps_own_last_word_or_echo_heard_as_its_name_is_not_a_call`.

A try is refused, and the person asked again, when the Unix clock moved more
than 1 s apart from the monotonic one over the try, when a source began again
or a `name/heard` was lost during it, or when any message during it was
invalid (a score that is not finite or outside 0 to 1, an impossible
`ago_ms`, a level outside -120..0 dBFS). A valid score under 0.95 stays a
hearing, so the try says it was unsure. No sound, no mic2 ratio and no voice
identity is used or kept.

**Every try says why in the journal** (#3504). Each `onboarding_near_try` and
`onboarding_sentence_try` record, accepted or not, is also one lamp-voice
journal line, `lamp-voice onboarding: how_you_sound try: {…}`: the prompt,
`accepted`, `why` (or the sentence's `short`), and the numbers that decided
it. A name try lists every name heard as `heard: [[ms from the prompt's end,
score], …]`, every line heard by text as the name alone as `said: [ms from
the prompt's end, …]` (#3923) and, when refused, when the lamp spoke as `spoke: [[from, to],
…]` (ms from the prompt's end; the prompt itself is the span ending at 0);
an accepted one adds `rise_db`, `score` (null when heard by text) and
`heard_by` (`name` or `text`), so a run shows which path counted. A sentence try has `words`, `speech_ms`,
`rise_db`, `bar_db` and `said_close`. The session record rolls over and the
journal is rotated, so read it soon after the walk.

**The reply is held.** An answer that starts within a second of the name
spoils the try, and a model hearing its name answers ("Yes?"). So while a
try's window is open, from the prompt's end to 7 s on or its verdict, the voice holds its
reply to the call: an utterance in it that is only the name ends unanswered
when it ends, however long it runs past the window, as a sound does. Only the
name: the step must have heard it (`name/heard`, in the window, beginning no
more than 0.5 s before the utterance's first speech, as the call wait's
`CALL_BEFORE_US`), and the utterance holds no more speech than a call (1.2 s,
`CALL_SPEECH_BLOCKS`, #782). Anything else said in the window, "skip that"
with no name or "Lamp, can we skip this?" with more than the name, goes on as
any other turn (the reviewer on #1964). The rule is the step's own
(`Onboarding::near_holds_reply`, `NearFlow::holds_reply`), read by
`coordinator.rs`'s `near_call_window` on every block of a turn and at its End,
and the `AdmissionStep::End` arm drops the turn. Its End never goes to the
model and nothing of an answer is played, on Gemini Live and on the second
route (`LAMP_VOICE_ROUTE=second`) alike, since both are the coordinator's
`rig.provider`. Its record says `onboarding_near_call` (the endpoint's field
and the turn's outcome), not `not_speech`, so it is not counted as a short
sound. On the second route a line told as the step's call (`StepCall`, below) is
not held (#3923): the route never answers the name alone, and its End must
go on for its words to come back as the step's call by text. On c0a4 (head
9d4d3e0d9) each call began about 0.8 s after its prompt and lamp-name heard
something of it, so it was held and dropped at its End: the route logged
no words for it ("speech to text kept ready" and nothing at the line's
end); a "Hey Lamp" after such a line (request 7) was answered, likely with
the held line's kept sound going on into it. On Gemini Live the hold
stands. A line whose Start came before the step waited for a call is told
as its call once the step does, before its End (record `onboarding_step_call`
with `late`; c0a4, 28 October, "Hey Lamp." answered as a turn), and the step
counts a try's evidence and calls while its prompt is claimed or its try is
open, whatever the walk's lead says between ticks. The coordinator keeps the
last four call lines, each in its own place, so a call whose words come back
after the next line began still reaches the step (c0a4, "Hey, Lamp." left
to the step with `said: []`). Tests:
`a_line_begun_before_the_step_waits_is_told_as_its_call_once_it_does`,
`a_call_whose_words_come_back_after_the_next_line_began_still_reaches_the_step`,
`a_call_begun_after_the_prompt_and_heard_by_the_detector_still_reaches_the_step_by_text`.
Outside the window, and with no near-call try open, nothing changes;
Stop, mute and physical privacy are not touched. Tests:
`coordinator::tests::second_route::a_call_in_the_near_call_window_is_not_answered_on_either_route`,
`coordinator::tests::second_route::a_line_that_is_more_than_the_name_is_answered_in_the_near_call_window`,
`onboarding::near_flow_tests::the_reply_is_held_only_in_the_try_window_and_the_held_call_counts`.

**On the second route, only the name is never a turn** (#3504). On lamp-52e6
on 27 October each "Lamp" the person called was also taken by the second
route as a line of its own and answered, and the answer cut the walk's next
prompt: three of six tries were "not played whole". So while the name part
waits for a call, from its prompt handed to the model, through its playing,
to its try's judgement (`NearFlow::waits_for_call`), every line admitted is
told the second route as `ProviderInput::StepCall` right after its Start
(`coordinator.rs`, `step_call`; record `onboarding_step_call`), whether or
not lamp-name's hearing has come yet. When its words are only the lamp's
name (`second_provider.rs`'s `name_alone`, the rule of
`LAMP_SECOND_NAME_CARRIES`: "Lamp.", "Hey Lamp!"), or the name was heard and
no words came back, the second route asks no chat, answers nothing, keeps it
out of the thread and carries it to no later line ("only the lamp's name,
while how_you_sound waits for a call: left to the step, not answered"). The
try is measured from `name/heard` as before, and, when the words were the
name alone, from the line itself too: the route also sends `StepCallHeard`
(#3923, "A call heard by speech to text counts too" above). A line with no
words, which only the detector's call made one, is not told: the detector
heard it. Any other words ("Lamp, what
time is it?") are a turn as now, and a prompt such a line cuts is offered
again as any cut prompt. Outside the step nothing is told. The Live worker
takes nothing from `StepCall`; there the coordinator's hold above stands.
Only the invitation's own turn can mark a prompt played whole
(`invitation_finished` is bound to it), so an answer never does. The places
that decide whether a line heard during the walk becomes a turn are:
`commit_admitted_input`'s `CountOnly` (the sentence), the `StepCall` after it
(the call), `near_call_window` on a turn's blocks and at its End (the
coordinator's hold), and the second route's turn task (`count_only` and
`step_call` marks, before its name carry). `continue_after_early_end` tells
no `StepCall`; it runs only with `--early-end-ms`, which the product unit
does not pass. Tests:
`second_provider::tests::only_the_name_while_the_step_waits_for_a_call_is_not_a_turn`,
`coordinator::tests::second_route::a_line_begun_while_the_step_waits_for_a_call_is_told_the_second_route`.

**Each prompt's end is one journal line**: `lamp-voice onboarding:
how_you_sound prompt N played whole (call)`, or `cut`, or `with a gap`, or
`(sentence)`, at the
moment its playback is known whole or cut. A test driven from outside times
its answer by it.

**A slow provider is not the person's miss** (#5563, lamp-3e83, 7 Nov: a
call's line went to the chat as a turn, its first round had not begun in
time, the lamp said "Sorry, my thoughts are slow just now." and then "I
didn't catch that."). When the second route says its down line
(`ProviderOutput::DownLineSaid`, `LAMP_SECOND_DOWN_LINE=on`) for a call's
line (one told `StepCall`, its start known) begun from 1.5 s before the
prompt's end to the window's end, a refused try is given back at its
judgement as a prompt never said: none of the five is spent, the next
prompt is not `near_missed`, it counts under `MOST_UNSAID` like any prompt
given back, and its record says `"why": "the provider was slow"`
(`NearFlow::provider_slow`, coordinator `near_provider_slow`). An accepted
try stands. Test:
`near_flow_tests::a_try_whose_line_the_slow_provider_answered_is_not_a_miss`.

**A heard call is asked for again twice at most** (#5563). A try whose call
was heard surely and still refused, answered over the prompt's last word or
refused as the lamp speaking, the name heard twice or no level known,
counts in memory (`heard_refused`, kept across an absence as the re-offers
are); a third such try ends the name part as five spent prompts do
(`MOST_HEARD_ASKS`). A name unheard or heard under 0.95 does not count.
Before it, the re-offers of a call over the prompt and the prompts given
back spent none of the five, so a person heard every time could be asked
more than five times. Test:
`near_flow_tests::a_heard_call_is_asked_for_again_twice_at_most`.

**The name part's end.** At most five prompts, and the part stops asking
once five can't reach three accepted (`asks_again`), or after a third heard
call refused (above). Three accepted calls make
the bar (`near_rise`: the quietest less 3 dB, held to 16–24 dB); the bar and
its tries are written to `/var/lib/lampOS/voice/near-call.json` (0600, whole),
and only after that write completes is the name part done
(`onboarding_near_call`, `done`, and the lamp says so). Too few accepted calls,
or calls more than 10 dB apart, make no bar: any earlier file is removed, the
part has failed (`onboarding_near_call`, `failed`), and the rule keeps its
18 dB. Either way the step goes on to its sentence part.

**The sentence part** (the first builder's ruling (a), 20 October). The lamp
asks the person to say a sentence from where they sit, in their own words: a
prompt like the name's, with its own budget of two (`sentence_prompts`, its
invitations numbered 6 and 7 after the name's five). Its window runs 15 s
from the prompt's end. A line that begins in it is the sentence, and is
measured if it ends in it too (`coordinator.rs`, `sentence_window`;
`Onboarding::sentence_window`). Its Start is followed at once, before any of
its sound, by `CountOnly` to the provider. Unlike a name in the near-call
window, its End goes on, so the words come back, and its answer is held: the
turn ends `onboarding_sentence` as its finished words arrive, or as the first
of an answer shows, its words or its audio. The second route
(`LAMP_VOICE_ROUTE=second`) never asks its model for a count-only line, so
there is no answer; Gemini Live may begin one first. Nothing of it is played. It is done only on the voice's own
evidence (`near.rs`, `sentence_judge`):

- **heard with words**: its finished transcript has at least one word that
  asks something (`wait_words::words_in`: fillers, "okay" and hums don't count);
- **said close, for this room**: the room microphone's largest rise over its
  quiet during the line (`room_floor::Rise::most_since`, the record's
  `rise_db`) at the sentence's bar or more (`sentence_bar`, the record's
  `bar_db`): this person's quietest accepted call from the seat less 3 dB, as
  their bar is made, so it is relative to this room's quiet at this hour;
  with no call accepted, 6 dB (`SENTENCE_NO_CALL_DB`); never over the near
  rule's bar (`attention::near_rise_db()`: 18 dB, or this home's bar when
  `LAMP_ATTENTION_NEAR_CALIBRATED` is on), and never under 3 dB
  (`SENTENCE_LOWEST_DB`). On lamp-52e6 in an office (row 10) the call rose
  3.9 dB and a normal sentence (8 words in 1.95 s) fell short of the flat
  18 dB; there the bar is 3 dB. A far, quiet line still falls short: people
  farther off rose 9.8 to 15.1 dB in a quiet room, under its 18 dB, and a line
  under 3 dB in the office. The no-call bar is not the near rule's 18 dB,
  which is a call's: a sentence from the seat rose 9.2 dB on lamp-52e6 (row
  10) and 10.7 to 11.0 dB on lamp-c0a4 (#2844), so on 27 October a person on
  52e6 whose calls were all refused failed the whole step on their sentence
  (#3504). 6 dB is 52e6's seat sentence less 3 dB, as a bar is made from
  calls; the same voice from twice as far rises about 4.5 dB, under it, and
  the lamp's own voice gives no rise at all. A raised voice from across the
  room (9.8 to 15.1 dB) is not refused by level, here or at the 3 dB a lamp
  gets when its calls are accepted (#2844). Tests:
  `in_a_loud_room_the_sentence_is_judged_against_the_persons_own_calls`,
  `calls_answered_at_the_prompts_end_leave_no_bar_and_the_seats_sentence_still_passes`;
- **its words covering it**: at least one word for each second of the line's
  speech (`MS_A_WORD`, half the pace of ordinary speech; the line's speech is
  its blocks the detector scored as speech, 10 ms each). Fewer is a fragment.
  Words are `wait_words::words_in`'s; unspaced Japanese and Chinese (Han,
  Hiragana, Katakana) count one word for each 2 characters
  (`CJK_CHARS_A_WORD`), since a natural ja/zh sentence came back as one
  "word" and was refused for coverage however it was said (#4866). Ordinary
  speech is about 5 to 6 characters a second in Japanese and 4 to 5 in
  Chinese, so this puts both at the 2 to 3 words a second English is.
  English, Korean and other spaced text are counted by their spaces as
  before. Test: `an_unspaced_japanese_or_chinese_sentence_covers_its_speech`.

The try is judged as soon as a line with at least one word is in, or 3 s
past the window with none. A line whose words came back none ("okay", a hum,
the room) does not end the try: a later line in the window replaces it, and
it is judged only if nothing else comes. Short of the evidence, it is coached once: "a little louder" when
the level fell short or nothing was said, "a little closer" when the words
didn't come back or didn't cover it. The second try ends the part: done or
failed. Failed, the lamp says "I'll get used to your voice as we talk."

**The step's outcome is the sentence part's.** The name part is independent:
its outcome is its bar file, written or removed, which #1892 reads as before.
A step `done` with no bar (nobody called the name) and a step `failed` with a
bar both happen. The model can only skip the step
(`setup_step how_you_sound skipped`); a skip leaves an earlier bar as it is.
Redo forgets the prompts and tries of both parts. Nobody there for 30 s or the
pause drops the prompt or try in flight, and the sentence part goes on when
someone is back. A voice restart keeps the committed prompts and accepted
tries: the name part's bar is written again from them and the sentence part
goes on with its prompts left (the second then only asks again: what fell
short is not kept); with both spent and none judged, it has failed.

**Nothing of the sentence is kept.** Neither its words nor its sound, on
either route. The coordinator gathers every piece of its words in memory
(Gemini Live gives them in pieces) and passes only their count, once the
last piece is in; it publishes none of them on `voice/heard`, none of the
model's answer on `voice/said`, and records no `transcript` for either in
the session record (the journal). In the provider's process, `CountOnly`
(`thread::count_only`, cleared by the next Start) keeps every piece of what
was heard, and the lamp's answer to it, out of the conversation thread: so
out of its file, the memory's journal (`remember`), the next line's
exchange and every later prompt and history built from the thread. The
second route also never asks its model for it, and a line going on from it
does not begin with its words. The session record has `onboarding_sentence_line` (`speech_ms`, `rise_db`),
`onboarding_sentence_words` (`words`, a count) and `onboarding_sentence_try`
(`accepted`, `short`, the same numbers, `bar_db` and `said_close`); `progress.json` keeps only
`sentence_prompts`. Tests:
`coordinator::tests::second_route::a_sentence_in_its_window_is_counted_and_not_answered_on_either_route`,
`coordinator::tests::second_route::the_sentences_words_and_its_answer_are_counted_only_on_either_route`,
`provider_worker::tests::the_sentence_after_count_only_never_reaches_the_live_thread`,
`second_provider::tests::the_sentence_is_heard_for_its_count_and_never_asked_of_the_model`,
`second_provider::worker::tests::the_sentence_is_kept_nowhere_and_the_next_line_carries_none_of_it`
(each with a planted marker word),
`onboarding::near_flow_tests` (the sentence tests at its end). Fourth's #1892 reads the bar
(`LAMP_ATTENTION_NEAR_CALIBRATED`, off by default) and the factory reset
removes the file; this step only writes it.

**Kept and checked.** `progress.json` gains `near_call_prompts` (at most 5),
`near_call_tries` (at most 3, never more than the prompts) and
`sentence_prompts` (at most 2). Every load and commit checks each kept try
(finite rise 0–120 dB, score 0.95–1) and that a kept `done` had its sentence
asked (`sentence_prompts` 1 or more); a file that fails is refused whole, as
any malformed progress is. The bar's own file is checked by its reader.

**Latency and the loop.** From the prompt's end to the outcome: the try is
judged in memory on the coordinator's loop (at most 256 buffered numbers)
7.3 s after the prompt; the next prompt waits for the usual 3 s of quiet. After
the third accepted call, the bar's write (`lamp_near_call::write`, a
synchronous write, fsync and rename) runs on the onboarding storage worker; the
loop only submits it and polls. The step is recorded `done` on the poll after
that write completes and is then committed by the same worker. Nothing on that
path waits on a file: a held write leaves capture, the privacy switch and Stop
running (`a_held_near_call_write_does_not_interrupt_capture_privacy_or_stop`,
`a_held_near_call_write_never_holds_the_loop_and_nothing_is_done_before_it`).
The bus is drained without waiting, at most every 20 ms.

Tests: `onboarding::near_flow_tests`, `onboarding::storage::tests::the_near_call_bar_is_written_or_removed_only_on_the_worker`
and the coordinator's held-write test; the record is in
[verification/onboarding-near-call-host-20261019](verification/onboarding-near-call-host-20261019/README.md),
and the sentence part's in
[verification/onboarding-how-you-sound-sentence-host-20261020](verification/onboarding-how-you-sound-sentence-host-20261020/README.md).
Not shown: a lamp run with a person.

## Giving way (#1800)

The lamp invites its person to move its head gently by hand, gives way, and
says so. The invitation asks the person to hold the base with one hand and tilt
the head with the other, so the push moves the head: a push into the arm
doesn't move the head joints. The runner is
`crates/voice/src/onboarding/giving_way.rs`, modelled on
the near-call step: one exact invitation token on `onboarding/pending`
(`step: giving_way`), asked for by the same core skill, and only the
invitation's complete playback starts a try's minute. The body is read from
the moment the invitation is taken to be said, though: a person pushes as soon
as they are asked, while the lamp is still saying it, and does not push again.
On lamp-29e7 (28 Oct, #3702) the body said the hand 15 s before the try
opened, and the two minutes after it had no push. A push from the
invitation's start is the try's, judged the same way; one done before the
invitation ends is said once it has. It runs the same on Gemini Live and
on the second route (`LAMP_VOICE_ROUTE=second`): the invitation is a written
turn to the coordinator's `rig.provider`, whichever route that is.

**The rule it uses is the body's** (Fifth's #780, [body.md](body.md), "Giving
way to a hand" and "A hand on the bus"): a joint that gave way and is then more
than `HAND_MOVED` counts (15, `lamp_body::HAND_MOVED`, used by
`in_hand_after` in `crates/body/src/body.rs`) from where it gave way was moved
by a hand; one within `HAND_MOVED` of its goal is not in a hand. No new number
is made. From the bus, in the minute after the invitation's end (Unix
milliseconds by the headers, as near-call's; the body's own `since_us` is its
monotonic clock and is never read as a time):

Any of the three head joints counts: the base turning (`base_yaw`, lamp-52e6)
or the head tilting (`head_pitch`, the run that passed on lamp-29e7, 28 Oct),
so the invitation asks only for a gentle tilt to one side ("tilt my head
gently to one side"), and a turn of the base counts as well.

1. `body/joint_states` with no hand on it: each head joint's goal (`base_yaw`,
   `head_pitch`, `head_roll`), where it was asked to be. The base is a head
   joint here: asked to "take its head, move it a little", the person on
   lamp-52e6 (27 Oct, #3504) turned only the base, 30 holds all on
   `base_yaw`. The goal judged against is the oldest of the last second with
   no hand said (`BEFORE_MS`, the body's second in a hand), not the last one:
   the body gives way where the hand already has it, its goal there, a step
   before it says the hand, so the last goal before the push is already the
   hand's and a turn held there read as no move.
2. `body/hand` says `pushed`.
3. While it does, a head joint is more than `HAND_MOVED` from that goal and its
   own goal is within `HAND_MOVED` of where it is: the hand moved it and the
   body holds it there (it gave way, under `return` and `stay` alike; a body
   that pushes back keeps its goal and is not counted).
4. `body/hand` says not pushed: done, and the lamp says so.

**Never a silent minute** (#3702): on a tester's lamp the ring sat orange and
the lamp silent through the minute while the person did not know whether it
felt them. The first push of a try owes `give_felt` at once; a try's minute
with nothing felt after `PROMPT_AFTER_US` (8 s, touch's `GUIDE_EVERY_US`), owes
`give_prompt`, once a try; a push let go before the head moved `HAND_MOVED`
owes `give_more`, "A little more, then let go.", each time. The body says a
hand once its load passes its bound or a joint is 15 counts (about 1.3°) off
its goal, so a gentle nudge is enough and no hold is needed: "That's it, now
let go." is the cue that it was enough. Too hard is never a failure (the body
gives way), so no line warns of it. The prompt also comes 8 s after a push
that was not enough, once a try. An invitation cut by the person talking while
they push (`Delivery::Cut` with a push felt) keeps the push and opens the
minute; a push still on at the minute's end is waited for `LET_GO_US` (5 s)
to be let go (the Reviewer-lead's P2 and P3 on #4002). One cut, or played
with a gap, before any push began spends no try (#4035: on lamp-52e6 on 28
October the invitation was "not played whole" twice, the lamp yielding to its
own voice, and the step failed with no push asked for): it is said again as
an invitation not said, `MOST_UNSAID` times at most, then the step is
`not_available`, never `failed`. Test:
`an_invitation_cut_with_no_push_is_said_again_and_spends_no_try`. The count
is the lead's: when the step is led anew (offered again later, or asked once
the person is back) it starts again, and a re-offer is dated
(`offered_at_unix_s`) so the next waits `reoffer_after_s`, as any step's
(Third's P3 on #4045). A re-offer that ends `not_available` again keeps that
date, for every step (the Reviewer-lead's P2 on #4045). Tests:
`a_step_left_for_later_by_gaps_counts_its_unsaid_anew_when_offered_again`,
`a_re_offer_left_for_later_again_waits_the_skills_interval`. A newer line owed replaces one not yet said (done replaces the felt
line). The words are the skill's (optional, as #3769's: an older file says
none of them). Latency from the body's push to the line: the body says the hand
on its next offered step (every 80 ms); the voice drains the bus at most every
20 ms (`LOOK_EVERY_US`), and the line is owed on that same loop pass and handed
to the provider as a written turn on the next onboarding poll, once nothing
else is being said, so at most about 100 ms plus the provider's first audio;
a push during the invitation is answered as soon as it ends.

The journal says what the step saw, as `lamp-voice: giving_way: ...`: the
try opening, each push the body says, and on its release the decision with
the head joint farthest from its goal before (one held where the hand has it
first), in counts: where it is, how far, its goal before and its goal now; and
a minute ending with how many pushes the body said; the try opening says how
many came while the invitation was said. A try that fails says
whether the body never said a hand, or a hand that did not move the head that
far or was not held there.

A push that does not move the head that far (a bump), a hand still on it when
the minute ends, a reading from before the invitation ended, from another
publisher, unparseable, non-finite or with a missing head joint, a body that
began again or lost a message mid-push (that push is not judged), and a Unix
clock more than 1 s apart from the monotonic one over the try, are not done. A
minute without it asks once more; two invitations without it: failed, and the
lamp says they can redo the setup later. The minute is the one "where you sit"
gives (`SIT_GIVE_UP_US`), and two invitations are the privacy step's budget.

The model can only skip it (`setup_step giving_way skipped`); a skip, a redo,
nobody there for 30 s or the keeper's pause drops the try in flight, so later
evidence is not counted. Without a body (`LAMP_BODY_MOOD_SOCKET` unset), the bus or the
say service it is `not_available`, and the pause while it is led records
`not_available` too; either is offered again later as any such step. The
invitation budget is kept with the walk: `progress.json` gains
`giving_way_tries` (at most 2, a file with more is refused whole), committed
before each invitation is published, as near-call's prompts are; an offer
never handed to the model gives its try back. So a voice restart or a mute's
end, which rebuild the walk, cannot ask a third time: a walk rebuilt with both
spent fails the step. A redo starts the count again. Evidence
is judged as it is drained from the bus (at most 32 a topic every 20 ms, no
waiting); the outcome is then kept by the storage worker like any other, and a
held write neither holds the loop nor says done before it lands.

Tests: `onboarding::giving_way_flow_tests` (a fake body on a scripted clock:
done only by a hand that moves the head and lets go, the model refused; a hand
still on, two unfelt tries failing; a bump, a body pushing back, a restart, a
forged publisher and early evidence not done; a clock jump; no body and the
pause `not_available`; a skip and a redo ignoring later evidence; a held
progress write; a rebuilt walk not asking a third time; a corrupt kept count
refused; the base turned about 32 counts a hold from 1,903, as on lamp-52e6
on 27 Oct, with the hand said from the second hold as the body says it since
#3676: done after two holds and after the day's five to 1,744, and not done
while the body never says the hand; #3702's: a push while the invitation is
said is the try's, done let go before or after it ends; nothing felt is
prompted once at 8 s and nothing else is said in the minute; a push that did
not move the head is answered and asked for a little more; each of the
three head joints done and the arm alone not; a late push a second before
the minute's end done; no push at all prompted each try, then the plain fail
line; each line pinned). The record is in
[verification/onboarding-giving-way-host-20261019](verification/onboarding-giving-way-host-20261019/README.md).
No coordinator test drives an onboarding invitation through the say service on
either route (privacy and near-call have none either). Not shown: a lamp run
with a person, and the latency from the hand letting go to the lamp's word.

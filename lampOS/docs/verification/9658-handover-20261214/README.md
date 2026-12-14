# Builder 2 handover, 14 December 2026

Archive only under #9075, comment 7688422489. All voice and agent work paused. No deployment or train requested. Tuesday waits for the Vision lead.

The wire directory holds the offline #10519 paired scorer and the source snapshot measurement patches. Run the scorer with Node 22 and --test for its synthetic checks or feed the 30 numeric relay rows on stdin. The unlabelled fixture patch is for 5a98947e21. The other patches are alternatives for their named snapshots. See #9674 comment 7683883310 for assumptions and results. The two December 13 notes preserve the earlier #10446 analysis, including its then-current status. The endpoint directory preserves the earlier offline comparison scripts and aggregate results only. Private kit inputs, recordings, models, live receipts and machine-specific files are excluded.

## Pull requests

Heads are PR heads. Merged includes landing through a train. A read applies only to the reviewed revision and scope.

| PR | Branch | Head | Status |
|---|---|---|---|
| #10519 | second/9658-tool-bytes | 6392f3dda2 | Draft, READ-OK for limited use |
| #10517 | second/10454-chat-20508 | 2674d9f26f | Draft, READ-OK for limited use |
| #10510 | second/10454-chat-20485 | 705c7be163 | Draft, READ-OK for limited use |
| #10504 | second/10454-agent-nod | 7211d0bcb3 | Draft, HOLD from Third |
| #10503 | second/10454-agent-news | d1e838e388 | Draft, READ-OK for limited use |
| #10501 | second/10454-chat-20433 | 8f0a067db1 | Draft, READ-OK for limited use |
| #10500 | second/10454-long-session | 10386ea5c8 | Draft, older read at 027826c3ed |
| #10474 | second/10454-mind-card | a873e67974 | Draft, READ-OK for limited use |
| #10469 | second/10454-chat-20165 | 412da31d8a | Draft, READ-OK for limited use |
| #10461 | second/9658-drop-memory-first | b2494af633 | Merged |
| #10455 | second/10454-loopback-chat | 41e231c042 | Draft, READ-OK for limited use |
| #10446 | second/9658-pause-end-fallback | 56c281d102 | Draft, unmeasured |
| #10426 | second/9658-onehop-answer-measure | 8d038af7a6 | Merged |
| #10420 | second/9658-standalone-trial-scorers | 21ac52c723 | Merged |
| #10419 | second/9422-speech-fallback-marks | a9f7c6e05b | Open, READ-OK, superseded by #10420 and #10426 |
| #10413 | second/9658-onehop-route-coverage | ef52dd3997 | Open, READ-OK, superseded by #10420 and #10426 |
| #10407 | second/9658-cut-in-skill-terms | c6d95c7faf | Merged |
| #10402 | second/9658-goal-row-cli | 50783de00d | Open, READ-OK, superseded by #10420 and #10426 |
| #10401 | second/9658-onehop-cutoff | 5177ebb221 | Open, READ-OK, superseded by #10420 and #10426 |
| #10399 | second/9658-stt-search-count | e4622c14fa | Merged |
| #10394 | second/9658-line-terms | 05a0cd6d27 | Merged |
| #10390 | second/9658-stt-shadow | 4ab65ad196 | Merged |
| #10379 | second/9658-race-two | 7e489c8c7c | Merged |
| #10378 | second/9658-race-words | 6ed7c3e59a | Merged |
| #10371 | second/9658-warm-race | 1c9d01b8da | Merged |
| #10355 | second/9658-retired-codes | fec079988b | Open, READ-OK, stacked on #10312 |
| #10352 | second/9658-relay-race | 37ae58d765 | Merged |
| #10345 | second/9658-probe-address | 6270434160 | Merged |
| #10322 | second/9658-chat-gzip-off | 006a6675df | Draft, READ-OK for limited use |
| #10312 | second/9658-early-retired | 6ff6f59f3f | Open, conflicting reviews, HOLD |
| #10301 | second/9658-early-words-plain | 27d21f25d5 | Merged |
| #10289 | second/9658-chat-gzip-on | 3440918657 | Merged |
| #10253 | second/9658-first-at-mark-on | 0a9704644a | Merged |
| #10219 | second/9658-end-chat-on | c27e77273d | Open, READ-OK, PM hold |
| #10218 | second/switch-removal-route-6 | 22c3f713b3 | Merged |
| #10213 | second/switch-removal-route-5 | a34f2e1566 | Merged |
| #10205 | second/switch-removal-route-4 | 457419096e | Merged |
| #10200 | second/switch-removal-route-3 | 07cbbe22eb | Merged |
| #10192 | second/switch-removal-route-2 | 91a526d487 | Merged |
| #10190 | second/switch-removal-route-1 | 94d679937f | Merged |
| #10109 | second/9658-pause-offer-soon | 6435b34935 | Merged |
| #10025 | second/9658-pause-shadow | 9b1e5d33a2 | Merged |
| #10015 | second/9658-speech-warm-soon | 4b9732de52 | Merged |
| #10013 | second/9998-switch-on | 9bcae3759a | Draft, set aside |
| #10011 | second/9998-mute-rehold | 8760aa6f4e | Merged |
| #10009 | second/9998-long-line | e21d61034a | Merged |
| #10003 | second/9998-owed-sleep-note | e56a45eeef | Merged |
| #9990 | second/9658-chat-gzip | c0cc756fc0 | Merged |
| #9989 | second/9658-memory-first | 03073f0f50 | Merged |
| #9942 | second/9422-one-hop-integration | 69ea4d6aa6 | Draft, set aside |
| #9918 | second/9658-pause-interim-chat | 7e520e3aec | Merged |
| #9914 | second/9658-provider-stage-clocks | dd83995cd9 | Merged |
| #9897 | second/9658-reversible-flush | fff239e599 | Set aside |
| #9885 | second/9658-complete-floor | 4b48aa3a18 | Set aside |
| #9834 | second/9658-first-event-replay | 98c9a04d63 | Set aside |
| #9816 | second/9658-called-quiet-tail | 87ca42cde5 | Set aside |
| #9803 | second/9658-called-wording | 5edcdffd2a | Set aside |

## Additional pushed snapshots

Set aside for reference. These include earlier builds, standalone readers, sealed scoring inputs and alternate heads. No rollout implied.

| Branch | Head |
|---|---|
| second/10454-mind-analysis | fe558c4a3b |
| second/10454-night-analysis | 6a81aaf11d |
| second/9422-kit-1212 | ab7c92bf17 |
| second/9422-one-hop-on | 28fd8dc6cc |
| second/9422-one-hop-rebase | 65d07d35f2 |
| second/9422-one-hop-rebase-1211 | 1b95ae1d02 |
| second/9422-one-hop-rebase-1212 | 74017a13d2 |
| second/9422-one-hop-rebase2 | 379ebaf898 |
| second/9422-one-hop-staging | d1cccd3824 |
| second/9658-acoustic-gap-census | fa5236fc50 |
| second/9658-app-summary-probe | 902dbd53ce |
| second/9658-arm-turn-bench | f5fa19b2ec |
| second/9658-between-edges | 314577f8de |
| second/9658-c-room-export | 518b6f58cc |
| second/9658-chat-drain | f357ace81d |
| second/9658-chat-tail-1211 | f2686bd7db |
| second/9658-chat-tail-room | 863b1cce89 |
| second/9658-complete-question | 7525c741c3 |
| second/9658-desk-chat-cadence | baed87d8d4 |
| second/9658-desk-prepare-replay | aac15198a5 |
| second/9658-dialogue-on-piece | 1fadbb3889 |
| second/9658-duplex-confirmation-probe | 38f11b602a |
| second/9658-end-only-chat | fd742a8b18 |
| second/9658-end-only-clock-controls | 01d0f3e44e |
| second/9658-end-only-controls | e592f27fd0 |
| second/9658-event-playout | bbfc0de389 |
| second/9658-first-at-mark | 102cad75de |
| second/9658-first-event-replay | 2b72c55402 |
| second/9658-followups-reply | 83cfccd94e |
| second/9658-friday-clock-reader | 542675195f |
| second/9658-friday-kit | 99d0a93042 |
| second/9658-friday-reuse | b727b0c957 |
| second/9658-gap-fill-bias | ad84af70b8 |
| second/9658-intact-after-preroll | 60fa8abcfd |
| second/9658-paced-packet-replay | d61a425fec |
| second/9658-paired-voice-artifact | 44698d2b8b |
| second/9658-pause-chat-on | 6f782a1982 |
| second/9658-pause-chat-on2 | c62086155f |
| second/9658-pause-chat-on3 | 26d4ab030b |
| second/9658-probe-18533 | 42b99aa0fc |
| second/9658-probe-18572 | bfe626f386 |
| second/9658-request-parts | 1ac3ecabfb |
| second/9658-reversible-flush | ed9fab5219 |
| second/9658-scored-search-a-artifact | 31012a6663 |
| second/9658-scored-search-b-artifact | e6b95faef1 |
| second/9658-search-artifacts | a1fb2dac2f |
| second/9658-stage-1212 | 3625abe9bd |
| second/9658-stage-1212b | 5db4f749f0 |
| second/9658-stage-1212c | 7282d3f31c |
| second/9658-sun-arm-a-search | f50d0453ed |
| second/9658-sun-arm-a-search-scored | a3bf8199f3 |
| second/9658-sun-arm-b-search-scored | 48bcfe7512 |
| second/9658-sun-arm-search | e24239e487 |
| second/9998-row-kit | 2efefe192e |

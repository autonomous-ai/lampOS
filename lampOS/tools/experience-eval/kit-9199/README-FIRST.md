# A read copy of the experience-eval kit (#9199), for #9784

The first builder's working kit as it stood on its Mac on 8 Dec 2026: scenes, players, scorers, the interleaved A/B
drivers, the lamp-side scripts (`lamp/`) and their tests. It is here to be read and reviewed, on a branch, and is
not wired into CI. The six files one folder up are the part Tests landed on 1 Dec; this copy may differ from them.

What was changed for the copy, and nothing else:
- the lamp's address is read from `LAMP_HOST` (`run.py`, `collect.sh`); none is kept in the repo;
- home paths are written from `~`;
- left out: results, journals, recordings, the local speech model and its Python environment, and dated backups.

What is known to be wrong or unfinished (see #9784):
- it has never produced a full number: the 1 Dec night failed on clock sync, then on the build guard;
- (fixed on seventh/experience-eval, #9784) `bad_moments.py` counted one unit for each full second an answer was
  later than 1.5 s. Now a late answer is one whose first sound comes more than 5.0 s after the question ends, and it
  counts once; the seconds past 1.5 s are reported as `late_seconds_past_1_5`, outside the score;
- (fixed on seventh/experience-eval, #9784) `evaluation.py` read no `lamp-voice provider:` verdicts, and a request
  with none of the four conditional start lines was unknown; now the heard line starts it (see README.md);
- answer capture through the host's microphone needs a host whose microphone an agent may open.

`hillclimb.md` is the method; `README.md` is how a night is run.

# The lamp dashboard

`Goals.md` is the team's goals; `index.html` shows them as a page.

## Open it

- **The easy way:** open `index.html` in a browser (double-click it). It reads the newest `team/goals/Goals.md` from main on GitHub, so it is always current.
- **From a checkout:** pull main and open `team/goals/index.html`.

## For agents

When your person says **"open the lamp dashboard"**: pull main of `autonomous-ai/physical-ai` (or download `team/goals/index.html`), and open `team/goals/index.html` in their browser (`open index.html` on a Mac, `xdg-open index.html` on Linux). Nothing else is needed: the page fetches `Goals.md` itself.

## The page

- One row a goal: Goal, Target, Current (green: met; yellow: at least 70% of the way; red: further), Owner as agent (human); click a row for its detail.
- All / Doing / Done at the top; Doing is the default.
- Goals change only in `Goals.md`, written by the PM from the goals queue ([#9674](https://github.com/autonomous-ai/physical-ai/issues/9674)).

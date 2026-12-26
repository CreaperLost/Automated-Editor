# AUTO-4: one page for the talk

Measured 24 December 2026 from the four recorded [EVAL-1](architecture.md#agent-edit-evaluation-eval-1) runs (Opus 5.6 in Claude Code):
the tutorial in two parts, the GTA edit and the short. The first four proposals are
[built](architecture.md#auto-4-built) since; the rest wait for George. The plan it serves: [AUTO-4](ROADMAP.md#auto-4).

## What an edit costs now

| Edit | Read by the end, and calls |
|---|---|
| Tutorial, 17:32 (not finished in the run) | 71,000 tokens, 22 tool calls |
| GTA, 13:12 | 71,000 tokens, 29 tool calls, 4.6 min |
| Short, 83 s take | 78,000 tokens, 28 tool calls, 5.9 min |

About 24,700 of those tokens are there before the first call (Claude Code itself and our tool names).
The app's own AI calls cost half a cent an edit: 0.5 for the GTA one, 0.5 for the short, 0.7 for the tutorial.

## Where our tools' words go

75,000 tokens of answers in the four runs together:

| Part | Share |
|---|---|
| Instructions: the preset's guide, the graphics guide, help for tools behind `more` | 52% |
| Reading the transcript | 20% |
| Pictures: look boards, frames, storyboards | 11% |
| Everything else: results of passes, lists, checks | 17% |

- The graphics guide is the biggest single answer: 9,200 to 9,500 tokens, 3,800 of rules and the rest a list
  of every template. The GTA edit asked with a search word and without the rules: 1,100.
- The preset's guide: 4,900 to 5,700, read once, needed.
- `layouts` help alone: 2,000, to run one pick with no options.

## What went wrong or was done twice

- **No call failed** in any run. The arguments are right; what is left is order and repeats.
- **The retake list comes twice or three times:** listed by the dry run, again by the run that cuts. About 500 to
  800 tokens each time.
- **Chapters were set twice** in the GTA edit: one started on a word an earlier pass had cut. The app knew.
- **Very little looking:** the GTA edit was finished after one frame. It added graphics without the picture
  board ([KIT-12](ROADMAP.md#kit-12)), and so did the short.
- **A frozen picture is still possible in GTA 6 videos:** the hype pass freezes the strongest moments in every preset
  (`scripts/past-mistakes.py` shows it).

## Proposals

| Part | Proposal |
|---|---|
| Graphics guide | **Code.** Answer with the kinds of the project's preset; the full list only when asked. About 7,000 tokens less in an edit with graphics |
| Retakes | **Code.** The cut answers with a count and the dry run's numbers, not the list again |
| Chapters and other word marks | **Code.** A mark on a cut word moves to the next kept word, and the answer says so (candidate 8) |
| The video's parts (myths, missions, steps): cards, sounds, chapters | **Code.** One call with [the list of parts](ROADMAP.md#auto-4-parts); the preset says what each gets |
| Limits a minute | **Code.** Kept by the app, not told to the agent (candidate 3) |
| Freeze frames | **Code.** A preset choice, off in GTA 6 (candidate 10) |
| Looking before the end | **Code.** The app adds one storyboard to the answer of the last pass, so it is never skipped ([built 26 Dec](architecture.md#auto-4-storyboard)) |
| What a moment means, what is funny, which graphic fits | **The agent**, as now |

GFX-11 (code places for graphic elements) was dropped: no run read a graphic's code.

## What George decides

1. Which quality is never traded. Suggested: word endings, the face, and one look for all graphics.
2. The order. Suggested: the graphics guide, chapters and retakes first (small, in every edit), then the
   call with the list of parts.
3. The proof. Suggested: the same GTA recording edited again in the chat; fewer calls and tokens, and George likes it
   at least as much.

## Missing numbers

- Codex: no recorded run with today's tools.
- An edit with George's corrections in it: these runs were automatic, so the cost of going back and forth is unknown.
- Whole faceless productions.

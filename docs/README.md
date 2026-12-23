# AeroEdits documentation

Start with [HANDOFF](HANDOFF.md) for machine context and standing decisions, then
[Roadmap](ROADMAP.md) for the next task. Cleaned 7 Dec 2026: finished work moved out of the
roadmap, fixed bug records cut to an index, historical review snapshots removed. 23 Dec 2026: the
October research captures (`minimax-research/`, `gemini-research/`) and the in-app chat plan removed.

| Document | Owns |
|---|---|
| [Handoff](HANDOFF.md) | Where things stand, standing decisions, ideas turned down, gotchas, machine-only context, questions for George |
| [Product](product.md) | Purpose, capabilities, settled scope and acceptance principles |
| [Roadmap](ROADMAP.md) | Work left to do (including the four-part graphics plan, KIT), checks waiting on George, deferred work; IDs stay stable |
| [Mac roadmap](mac-roadmap.md) | MAC: what is left for the macOS version, from the same codebase |
| [Architecture](architecture.md) | Current implementation, invariants, recorder contracts, features built since 21 Nov |
| [Verification](verification.md) | Measured results, procedures and acceptance still missing |
| [Famous clips](famous-clips.md) | What using clips people know would need, clip by clip (MEM-1) |
| [Fixed bugs](gap.md) | One line per GAP ID, so code comments that cite one still resolve |
| [Research tab](research-tab.md) | TRK: tracking channels per niche (GTA 6 first), data sources, design, steps, channel list and first read; data in [gaming-research/](gaming-research/) |
| [Transition to Aero Studio](transition-to-aero-studio.md) | STU: one app for ideas, recording, live, editing, thumbnails and publishing, for several channels: sections, steps, order, open decisions |
| [Style references](style-references.md) | What George's eleven reference videos do, what they share, suggested first styles (STY-2), the hand count of cuts (RES-3) |
| [Skills for videos](skills-for-videos.md) | Links and notes on outside video skills (7 Dec research behind LAY-5, RES-3..5, FCL-11..13, GFX-10, QUAL-8, GAM-1) |

Build/setup is in the [root README](../README.md#development) and [AGENTS.md](../AGENTS.md).
The shipped editing instructions live in `src-tauri/src/mcp/skill/` and `preset/methods/`;
schemas, source and lockfiles own arguments, settings and versions.

## Maintenance

- Update the owner above. Do not create another issue list, feature plan, shipped-work log or
  provider/version inventory.
- When work ships, move its description to Architecture (or Product) and keep only what is left
  in the Roadmap. Keep IDs stable.
- Label code inspection, newly run tests, historical probes, missing checks and human judgement
  separately.
- Keep [plans/eval](plans/eval/) and [plans/review-eval](plans/review-eval/): they are the EVAL-1
  runner and the labelled speech-review cases that tests and probes read, not old plans.
- Run `python scripts/check_doc_links.py --all` (`python3` on Linux). It checks file targets,
  not anchors; check changed fragments by hand.
- Removed text is in Git: `git log -- docs/<path>`, then `git show <commit>:docs/<path>`.

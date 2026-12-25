# AeroEdits documentation

Six documents, each with one job. Start with [Handoff](HANDOFF.md), then take the next task from the
[Roadmap](ROADMAP.md).

| Document | Owns |
|---|---|
| [Handoff](HANDOFF.md) | How to work with George, standing decisions, ideas turned down, gotchas, what is only on his PC |
| [Roadmap](ROADMAP.md) | Work that is left, in order, the Mac's too, and the checks waiting on George |
| [Product](product.md) | What the app is for, what it does, what stays out |
| [Architecture](architecture.md) | How it is built, features built since 21 Nov, recorder files, measuring, dependency reviews, bug numbers (GAP) |
| [Transition to Aero Studio](transition-to-aero-studio.md) | The plan for one app (STU) and its Ideas section, the Research tab (TRK) |
| [Style references](style-references.md) | What to take from George's reference videos and what Workbench and Afterglow were made from (STY-2) |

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
- [AUTO-4, for the talk](auto-4-talk.md) is one page of measurements; it goes when AUTO-4 is decided.
- Not documents, but used: [plans/eval](plans/eval/) (the EVAL-1 runner),
  [plans/review-eval](plans/review-eval/) (labelled speech cases) and [gaming-research](gaming-research/) (the GTA 6
  channels and a snapshot, read by `scripts/gaming_research.py`).
- Run `python scripts/check_doc_links.py --all` (`python3` on Linux). It checks file targets,
  not anchors; check changed fragments by hand.
- Removed text is in Git: `git log -- docs/<path>`, then `git show <commit>:docs/<path>`.

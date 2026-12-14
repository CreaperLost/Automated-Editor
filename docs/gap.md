# Fixed bugs (GAP index)

Every bug found in the 8 Nov review and since is fixed, closed, superseded or decided. Code
comments and tests cite these IDs. The full records (evidence, reproduction, fix and
validation) were removed on 7 Dec; read them with
`git show 937cf4f:docs/gap.md`. A new bug gets the next ID here and its work goes in the
[Roadmap](ROADMAP.md).

| ID | Status | Finding |
|---|---|---|
| <a id="gap-001"></a>GAP-001 | Superseded | thumbnail responses reset unsaved package fields |
| <a id="gap-002"></a>GAP-002 | Fixed | Release changes are silently treated as retries of the old upload |
| <a id="gap-003"></a>GAP-003 | Fixed | Late faceless-status responses can restore the wrong project's state |
| <a id="gap-004"></a>GAP-004 | Fixed | Regenerating a voice take can keep the old audio and transcript on the timeline |
| <a id="gap-005"></a>GAP-005 | Closed | stale built-in style assertion |
| <a id="gap-006"></a>GAP-006 | Closed | tool schema exceeded the former budget |
| <a id="gap-007"></a>GAP-007 | Fixed | Export-list polling repeatedly hashes the whole edit for every historical export while holding project locks |
| <a id="gap-008"></a>GAP-008 | Fixed | Accepting an old narration can incorrectly certify it against a newly reviewed script |
| <a id="gap-009"></a>GAP-009 | Fixed | Export freshness ignores transcript changes that alter rendered captions |
| <a id="gap-010"></a>GAP-010 | Fixed | Audio adjustments have no save queue and collide on the same edit revision |
| <a id="gap-011"></a>GAP-011 | Fixed | Publish commands are not bound to the project whose export the dialog shows |
| <a id="gap-012"></a>GAP-012 | Fixed | Export-history writes race with Forget and subtitle/audio exports |
| <a id="gap-013"></a>GAP-013 | Fixed | Research URL validation does not bind the connection to the address it checked |
| <a id="gap-014"></a>GAP-014 | Superseded | absent package/publish stage wiring |
| <a id="gap-015"></a>GAP-015 | Fixed | Closing the new package editor cancels the last unsaved keystrokes |
| <a id="gap-016"></a>GAP-016 | Fixed | Upload can publish old metadata because it does not await or validate autosave |
| <a id="gap-017"></a>GAP-017 | Fixed | Restoring a cut can insert the wrong source audio into manually linked clips |
| <a id="gap-018"></a>GAP-018 | Fixed | An export's captured edit does not capture its mutable caption and graphic inputs |
| <a id="gap-019"></a>GAP-019 | Fixed | Editor shortcuts bypass modal and transcript interaction boundaries |
| <a id="gap-020"></a>GAP-020 | Fixed | Late source suggestions can add an account to the wrong platform's watchlist |
| <a id="gap-021"></a>GAP-021 | Fixed | Graphic playback rereads and reparses source metadata for every frame |
| <a id="gap-022"></a>GAP-022 | Fixed | Automatic captions include muted speech that the output does not play |
| <a id="gap-023"></a>GAP-023 | Fixed | Repeated source footage loses captions after its first timeline occurrence |
| <a id="gap-024"></a>GAP-024 | Fixed | Frontend checks do not exercise real React lifecycle, focus, or browser interaction |
| <a id="gap-025"></a>GAP-025 | Fixed | A preview frame can become stale during image decoding and still be painted after a seek |
| <a id="gap-026"></a>GAP-026 | Fixed | Numeric evidence checks miss negative values and do not preserve units or magnitude |
| <a id="gap-027"></a>GAP-027 | Fixed | Stage completion ignores the recorded output hash and can certify a replaced or corrupt result |
| <a id="gap-028"></a>GAP-028 | Fixed | Shared tab and segmented controls expose selection semantics without matching keyboard navigation |
| <a id="gap-029"></a>GAP-029 | Fixed | Checkpoint save lacks a locked project-identity recheck |
| <a id="gap-030"></a>GAP-030 | Fixed | Sampled graphic checks cannot establish phone readability or continuous clearance |
| <a id="gap-031"></a>GAP-031 | Fixed | Reworded restarts remain a review-coverage gap |
| <a id="gap-032"></a>GAP-032 | Decided | Unplaced graphic-folder retention needs a safe ownership check |
| <a id="gap-033"></a>GAP-033 | Fixed | Refreshing a corrected source keeps facts whose evidence is no longer present |
| <a id="gap-034"></a>GAP-034 | Fixed | An unrelated edit during media import discards the completed extraction and requires starting over |
| <a id="gap-035"></a>GAP-035 | Fixed | Unreadable publish metadata is silently treated as empty and overwritten by the next save |
| <a id="gap-036"></a>GAP-036 | Fixed | An unrelated project revision discards an unfinished chapter title |
| <a id="gap-037"></a>GAP-037 | Fixed | Overlapping voice jobs share scratch files and can attach another job's audio to a script |
| <a id="gap-038"></a>GAP-038 | Fixed | Thumbnail replacement deletes the existing image before the replacement commits |
| <a id="gap-039"></a>GAP-039 | Fixed | A template's example source tag stays on screen when the agent sets no `source` |
| <a id="gap-040"></a>GAP-040 | Fixed | Discover's GitHub sources fail in the cloud VM |
| <a id="gap-041"></a>GAP-041 | Fixed | Research pages could not be read behind a proxy with no local DNS |
| <a id="gap-042"></a>GAP-042 | Fixed | Spelled-out numbers were reported as misheard after voicing |
| <a id="gap-043"></a>GAP-043 | Fixed | `op: create` from an idea failed when the idea was a long post |
| <a id="gap-044"></a>GAP-044 | Fixed | Template words sat under a short's platform bars at 9:16 |
| <a id="gap-045"></a>GAP-045 | Fixed | A muted clip played in the editor hand-off (DLV-3) |
| <a id="gap-046"></a>GAP-046 | Fixed | The editor hand-off called every sound stereo at 48 kHz, a mono microphone too |
| <a id="gap-047"></a>GAP-047 | Fixed | The editor hand-off's read-me named a speed change once per linked clip |
| <a id="gap-048"></a>GAP-048 | Fixed | A clip's slow replay lost its piece's framing and moved later pieces' framing onto other pictures |
| <a id="gap-049"></a>GAP-049 | Fixed | A new clip took another clip's per-picture framing |
| <a id="gap-050"></a>GAP-050 | Fixed | `check` called a clip's slow replay repeated footage |
| <a id="gap-051"></a>GAP-051 | Fixed | `create` with a recording that does not open left a folder that took the name. The app's New project did too; both now go through `commands::create_project_impl`, which removes the folder |

# Style references

What to keep from George's eleven reference videos (studied 23 December 2026) for the styles made from them
([STY-2](architecture.md#sty-2-built)). Style only: nothing is copied. The measurements and frame boards are on the MacBook, in the app's
research folder; the full notes are in `git show 7cc6d76:docs/style-references.md`.

## Gaming shorts

[FoltynGaming](https://www.youtube.com/shorts/fuQq96Gmniw) (George's best),
[Caylus](https://www.youtube.com/shorts/o8o3eoRo3wc), [MrRoflWaffles](https://www.youtube.com/shorts/-K0vhcDYr9g). No new style: the
`GTA 6` preset holds what was taken. What they share:

- Claim, test, verdict, then the next at once. No greeting. 10 to 29 cuts a minute.
- Face on top, game below; the game takes the whole frame at the peak.
- Words sit on the line between face and game. Few graphics, each with a job.
- Green is true, red is false, and nothing else uses them. A bed 11 to 13 dB under the voice.

## Long AI videos

What each does best, with what George said on 23 December:

- **[Ben AI](https://youtu.be/tHhlKXpJEHE).** Black and warm light, one orange word; cream with dots when he explains. The face goes from
  full to a tall card to the corner. George: likes the tall rounded webcam, the background, the soft curvy icons.
- **[Duncan Rogoff](https://youtu.be/52beXO-k4lA).** Near-white, soft cards, pastel icons, narrow serif titles, one red-orange
  underline. A map of the video returns with the current part lit. George: like Ben AI, a bit brighter.
- **[Joseph](https://youtu.be/TxiP5B4TzTU).** Off-white paper with a faint grid, one blue box behind the key word; the camera travels
  over one big board. George: loves the key line near the face, words with pictures moving round them, and the blurred opening;
  likes a picture with thin arrows, light tables, and the profile of the person named.
- **[Koussay Alabed](https://youtu.be/GKk_LBuHvHs).** Black with an orange glow from below, light letters, key words bold and orange;
  glass tiles on a curved path. George: "amazing"; loves him inside a YouTube page and the animated chats.
- **[Chase AI](https://youtu.be/EYzW3slyG24).** Charcoal, one coral word, small typewriter labels, a step bar on top, real screens as
  proof. George: does all of that in a similar way.
- **[Jack Roberts](https://youtu.be/F1Ou8TWfa_8).** Black and off-white in turn, orange and blue glows, one slanted serif word, a
  podium for three levels. George: a favourite; clean, colourful, and flat things made to look 3D. He "really" wants that.
- **[Goretska AI](https://youtu.be/8-iWyt-L20U).** Off-white with a yellow corner glow, very heavy black capitals with gold; the original
  beside the copy as proof. George: similar to the others.
- **[Jad M.H](https://youtu.be/DT1e-Fo5SIU).** Light grey grid, narrow serif with one blue word, four things listed early that return
  with the current one lit. George: similar to the others.

What they share:

1. One accent colour, on the one word or thing that matters.
2. The face stays: full for feeling and new parts, a card for explaining, small over a screen recording.
3. A graphic comes when a thing is named, and builds up as it is said.
4. A map of the video is shown early and returns at each part.
5. The result or a before and after in the first 10 s; the promise by 20 to 45 s.
6. Real screens are zoomed, with the words being read marked.
7. Something changes every 5 to 10 s, more often by a zoom than a cut.
8. A quiet bed, mostly 13 to 23 dB under the voice. Only key lines are written out.

## What to take from them

All built 23 December in our own way ([STY-3](architecture.md#sty-3-built)). George judges how they move.

| Wanted | In the app |
|---|---|
| Tall rounded webcam card, big or in the corner | Layouts "Tall card" and "Tall card, corner" |
| A key line beside or under the face | Key-line captions with "Soft dark blur behind the words" |
| Words in the middle, pictures moving around them | `proof-around` |
| A picture with a few words and thin arrows | `labelled-picture` |
| A profile of the person being named | `profile-card`, real values only |
| A light table that fills in | `table` |
| The speaker inside a video page | `video-page` |
| An animated AI chat | `prompt-reply` |
| A blurred opening that teases | Effect `clear_in`, long explainers only |
| Flat things that look 3D | `levels`, and the solid look of every new graphic |
| Map of the video, the current part lit | `video-map` |
| Marker on the words being read | Effect `marker` |
| This against that | `this-or-that` |
| Crossed out, no longer needed | `crossed-out` |
| One in a hundred | `share-grid` |
| In, tool, out | `in-and-out` |
| Controller buttons as they are said | `pad-buttons` |

Real 3D, fast and cheap, with models loaded when needed, is [KIT-11](ROADMAP.md#kit-11). George wants to talk it through.

## Suggested styles: our own blends

George, 23 December: both are "super nice". A style is unique, blends several creators, adds something none of them has, and any
channel can wear it. Colours and letters are chosen fresh when the samples are made.

**Workbench (light).** One big board, used for moments: it comes in for a map, a comparison or a recap, then the normal
picture returns. The board and its cards are graphics; where the face sits stays a layout.

| Part | From |
|---|---|
| One board the camera travels over | Joseph |
| A map of the parts, the current one lit | Duncan Rogoff |
| Face: full, then a card, then the corner | Ben AI |
| Small typewriter labels on real things | Chase AI |
| Ours | The map is the board: each part has its place and fills in as it is explained; at the end the camera pulls back over everything |

**Afterglow (dark).** A dark room that lights up, for explaining step by step. Its captions point out the key word in the
slanted serif and the glow's colour.

| Part | From |
|---|---|
| A glow from below, a path of steps | Koussay Alabed |
| A step bar and proof screens | Chase AI |
| Key lines over the darkened face | Joseph |
| One slanted serif word | Jack Roberts |
| Ours | The glow is the progress: low at the start, higher with each finished step, full on the result |

Both leave out: several looks in one video, white flashes, and music closer than 13 dB to the voice. Rough samples are on
the MacBook, in the research folder's `style-boards`.

## The hand count (RES-3)

Cuts by eye against what the tool found: Caylus 21 and 17 (plus 7 that are not cuts), MrRoflWaffles 5 and 3, FoltynGaming 17 and
13. Together 43 and 33, or 77%. It misses jump cuts in one scene and the change from split to full frame, and takes
flickering game lights for cuts. Nothing is proven here about long videos.

**Counted again 24 Dec, after the change to the cut finder:** nine stretches of five gaming videos on George's PC, 226
seconds, every frame at 10 a second looked at. Of 108 cuts it finds 93 (86%) and gives 10 that were not counted, some of
them small jump cuts missed by eye. Six stretches (80 of the cuts) were used to set the rules; on the three never seen before
it finds 26 of 28 with 3 extra. The three shorts above, counted again
more strictly:

| Short | By eye | Found | Extra |
|---|---|---|---|
| Caylus | 25 | 20 | 3 |
| MrRoflWaffles | 5 | 5 | 0 |
| FoltynGaming | 21 | 17 | 2 |
| Together | 51 | 42 (82%) | 5 |

Caylus and MrRoflWaffles were never used to set the rules. The number of cuts comes out right (47 against 51, 8% low), so
cuts a minute can be trusted; a single cut may still be missed. The five missed in Caylus are small jumps within one
scene, two of them seen most clearly in the camera picture; two of the three extra are flickering lights.

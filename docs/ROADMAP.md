# Roadmap

Only the work left to do, in order. Built behavior is in [Architecture](architecture.md) (the
features built since 21 Nov are in [one list](architecture.md#features-built-since-21-nov));
settled scope is in [Product](product.md); measurements and acceptance runs are in
[Verification](verification.md). Keep existing IDs. Every past bug is fixed; [gap.md](gap.md)
lists them by ID. When an item is done, move what was built to Architecture and delete its row
here.

For implementation PRs, run the touched checks and `scripts/test-all.sh` where supported, and mock
paid services. George's priority questions are in [HANDOFF](HANDOFF.md#questions-for-george).
Sizes: S ≈ two days, M ≈ a week, L > a week.

## The order (George, 23 Dec)

This table decides what comes next; the sections below hold the details, and their own "Then",
"Next" and "Later" no longer say when. Take the first block that is not done.

| # | Block | Items |
|---|---|---|
| 2 | More and better B-roll in the GTA videos | [MEM-3](#mem-3) |
| 3 | Clear to the user: see all before an upload, background work in one list, quick audio switches, voice chain explained | [PUB-4](#pub-4) with [UI-32](#ui-32), [UI-26](#ui-26), [SND-16](#snd-16), [SND-17](#snd-17), [UI-29](#ui-29), [UI-30](#ui-30), [UI-31](#ui-31), [UI-27](#ui-27), [UI-28](#ui-28), [FIX-12](#fix-12), [AGT-9](#agt-9), [CHK-5](#chk-5), [GFX-13](#gfx-13) (**talk with George first**) |
| 4 | Reliable agent, fewer tokens. **Talk with George first** | [AUTO-4](#auto-4) |
| 5 | Copy styles from videos, FoltynGaming first | [STY-2 / KIT-5](#sty-2), [KIT-6](#kit-6), [KIT-8](#kit-8), [KIT-9](#kit-9), [KIT-12](#kit-12), [RES-2](#res-2), [RES-3](#res-3), [RES-7](#res-7), [RES-10](#res-10), [RES-11](#res-11), [RES-12](#res-12) |
| 6 | Agent quality: hear the edit, second reviewer, past mistakes, runs as versions | [HEAR-1](#hear-1), [AGT-8](#agt-8), [EVAL-4](#eval-4), [AGT-7](#agt-7), [EVAL-2](#eval-2), [COST-6](#cost-6), [GFX-11](#gfx-11) |
| 7 | Better background removal (needs the PC) | [LAY-6](#lay-6) |
| 8 | More for gaming | [GTA-2](#gta-2), [HYP-1](#hyp-1), [HYP-5](#hyp-5), [HYP-7](#hyp-7), [GAM-1](#gam-1), [GAM-2](#gam-2), [GAM-4](#gam-4) |
| 9 | Editing extras: camera and voice in sync, versions of a short, websites as B-roll, colour per clip, 3D graphics | [SYNC-1](#sync-1), [VAR-1](#var-1), [WEB-1](#web-1), [GRD-1](#grd-1), [SND-11](#snd-11), [KIT-11](#kit-11) |
| 10 | Aero Studio, recorder link, in today's app | [STU-4](transition-to-aero-studio.md#stu-4) |
| 11 | Faceless videos: new kinds and characters | [FCL](#fcl), [GEN-1](#gen-1), [GEN-2](#gen-2), [GEN-3](#gen-3), [GEN-4](#gen-4), [GEN-5](#gen-5) |
| 12 | Later: free local model, AI-made shots, learning from George's edits | [EVAL-3](#eval-3), [GEN-6](#gen-6), [RES-9](#res-9), [LOOP-1](#loop-1) |
| 13 | Aero Studio, base: home screen and the two channels | [STU-2](transition-to-aero-studio.md#stu-2), [STU-9](transition-to-aero-studio.md#stu-9), [STU-8](transition-to-aero-studio.md#stu-8) |
| 14 | Aero Studio, TikTok and Instagram, then livestreams | [STU-10](transition-to-aero-studio.md#stu-10), [STU-11](transition-to-aero-studio.md#stu-11), [STU-5](transition-to-aero-studio.md#stu-5), [STU-12](transition-to-aero-studio.md#stu-12) |
| 15 | Thumbnails and Publish pages. **Talk with George first** | [PUB-3](#pub-3), [STU-3](transition-to-aero-studio.md#stu-3) |
| 16 | Ideas and research | [TRK-1](#trk-1), [TRK-2](#trk-2), [TRK-3](#trk-3), [TRK-4](#trk-4), [TRK-5](#trk-5), [TRK-6](#trk-6), [STU-6](transition-to-aero-studio.md#stu-6), [STU-7](transition-to-aero-studio.md#stu-7) |

STU-10 and the live pages come after block 13 (George, 23 Dec), since they sit inside the new home
screen. STU-10 starts from today's Export page; block 15 then gives it its own.
Items whose only work left is George's look are in [Checks waiting on George](#checks-waiting-on-george)
and in the "built" rows.

<a id="macbook-batch"></a>
## MacBook batch (George, 23 Dec)

For George on the MacBook (M1, 8 GB) while the PC does the rest: little compiling, mostly
looking, studying and deciding. Take them in this order; each stands alone.

**To start:** `git pull` on `main`, open Claude Code in the repository and say: "Do the MacBook
batch in docs/ROADMAP.md, one step at a time. Guide me through what I have to click."

| # | What | Who | Done when |
|---|---|---|---|
| 1 | **Install and first run** ([MAC-8](mac-roadmap.md#mac-8)). Take the `.dmg` from GitHub → Actions → Package → the newest run on `main` → Artifacts; nothing to compile. Install it as the [README](../README.md#install-on-a-mac) says. Then, in the installed app: start it from Finder, open a video, cut, undo and redo with the keys, save, quit and open it again; add an API key in Settings; add one graphic (it downloads its renderer, about 200 MB); get a video from a link; connect Claude Code and ask it for a small edit; export | George clicks, Claude guides one step at a time | Every step is marked worked or broken in the Mac roadmap; what broke is a row with how to see it again |
| 2 | **Sound and screens** ([Mac roadmap](mac-roadmap.md#where-the-mac-stands), "Still to prove"). Take headphones off and on while it plays, 10 minutes of playback in sync, a second display if there is one | George | Noted the same way |
| 3 | **A real Mac recording** ([MAC-13](mac-roadmap.md#mac-13)). Only if AeroShoot runs on the MacBook: record two minutes with clicks and typing, then edit and export it | George records, Claude edits | The export has the right zooms and the sound in sync |
| 4 | **Study the reference videos** ([STY-2](#sty-2), [RES-2](#res-2), [RES-3](#res-3)). With `video_research`, take Caylus and MrRoflWaffles first, then the long videos for the Aero channel, in the order of the list in STY-2. FoltynGaming is studied already. For each: cuts a minute, hook, captions, colours, letters, movement, which graphics and why each one appears, sounds. On three of them count the cuts by hand against what the tool found (RES-3 wants 10% or closer) | Claude studies; George says what he likes | One page, `docs/style-references.md`: a short part per video, then what they share for gaming shorts and for long AI videos. No copied text or pictures from the videos |
| 5 | **Pick the first style** ([STY-2](#sty-2)). From that page George says what to keep and what to leave out, for gaming and for long AI videos. **Decided 23 Dec:** styles are our own blends, not tied to a channel; Workbench and Afterglow are liked, Receipts is dropped; which is built first is open | George decides | The choice is written in STY-2; building the graphics waits for it |
| 6 | **Decisions, by talking**: how the new thumbnails are made ([PUB-3](#pub-3)), how a graphic should play the moment it is added ([GFX-13](#gfx-13)), and whether car radio and in-game songs are cut as dead time ([GAM-2](#gam-2)) | George decides | Each answer is in its row, and the question is gone from [HANDOFF](HANDOFF.md#questions-for-george) |

**Rules, so the two computers don't collide.** Work on a new branch and open one pull request at the
end. Write only in `docs/`. The PC is changing `src-tauri/`, `scripts/` and `.github/` now, so
write a bug you find into the Mac roadmap instead of fixing it; Mac fixes come after the PC's pull
request is merged. In this file change only the rows of this batch. Local models need about 3.5 GB
of free memory: close other apps first. Nothing is uploaded or exported to a channel without
George's go. Projects, research notes and keys on the PC are not on the MacBook, and the GTA 6
recording isn't either.

<a id="gta6-findings"></a>
## Then: what the first full GTA 6 edit showed (23 Dec)

George watched the whole edit (two recordings, 5:26, GTA 6 preset) on 23 Dec: "overall the video
feels good", and the new sounds are good. There is no third part: the project was the test. These
are his notes, before the older work below. The nine GTA graphics made for it are already in the
app as templates (search `gta` in Media → Graphics), so nothing is left to save.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="ui-19"></a>UI-19 | **The preview keeps the picture's shape.** Built: [Architecture](architecture.md#ui-19-built). George, 23 Dec: good in Edit in the real window. Left: Shorts ([UI-27](#ui-27)), and the bars of 1:1, 4:3 and 9:16 projects in Edit on a small window. | S |
| <a id="take-1"></a>TAKE-1 | **Repeated takes in other words.** Built: [Architecture](architecture.md#take-1-built). Checked 23 Dec on a copy of the GTA 6 edit: 15 pairs, George's four among them. He agreed to cut one line of each of the four. Left: nothing; close it with the next docs clean-up. | S |
| <a id="ovl-1"></a>OVL-1 | **Overlay library.** Nine are built: [Architecture](architecture.md#ovl-1-built). George, 23 Dec: keep all nine. Left: placing them clear of the camera by itself (`at` is chosen by the agent or the user now); they play at once with [GFX-13](#gfx-13). | S |
| <a id="mem-1"></a>MEM-1 | **Memes and B-roll that get used.** The methods say when a clip fits and the agent proposes 3 to 5: [Architecture](architecture.md#mem-1-built). Tried 23 Dec on the GTA 6 edit: four placed, George says they match, the clips are poor ([MEM-3](#mem-3)). Left: clips people know, once George picks from the [rights notes](famous-clips.md). | S-M |
| <a id="fx-7"></a>FX-7 | **An arrow in any colour.** Built: [Architecture](architecture.md#fx-7-built). George, 23 Dec: "Arrow is good". Left: from a circled note, find where the thing holds still and place the arrow there (AUTO-4, row 8). | S |
| <a id="snd-14"></a>SND-14 | **A fitting sound on every graphic in gaming videos.** Built: [Architecture](architecture.md#snd-14-built). Checked 23 Dec on a copy: a laugh sticker came with Pop, a "busted" verdict with Wrong buzzer, a check mark with Ding, and no track was added. Left: George judges the level in an edit; clips and shorts; a sound that follows its graphic when it moves. | S |
| <a id="mem-3"></a>MEM-3 | **More B-roll.** George, 23 Dec: "We need more b-roll." The library has 25 clips, nearly all old film and cartoon reactions, so a real edit soon repeats them or has nothing that fits. Four were placed in the GTA 6 edit the same day; his verdict: they match the moments, but the clips themselves are poor. So the way of choosing stays and the clips get better: sharp, modern and funny at a glance beats many, and the weakest of the first 25 go. He sees a board of the new ones before they are built in. (1) **More clips:** grow the set to about 100, first where the GTA 6 edit had few or none: money, police and chases, cars and crashes, falling, tired, waiting, "no way", city and night shots, and plain scenes (not only jokes) for lines that explain something. Free to use without credit only, each source and licence written down as for the first 25, short, tagged, with a line on when it fits. Clips people know wait on George's pick from [Famous clips](famous-clips.md). (2) **Size:** the clips are compiled into the installer, so the bigger set downloads on first use instead. (3) **Used more:** the agent goes through the whole script and proposes B-roll for every line that has a fitting clip, plus a list of the lines where nothing fits, which says what to add next. George still picks what stays. Acceptance: on the GTA 6 edit the agent proposes at least 10 fitting clips with none used twice, and the installer does not grow. | M |
| <a id="pub-4"></a>PUB-4 | **See everything before it goes up.** George, 23 Dec, while a clip was exported and its title set by the agent: "We need to be able to see this in the UI of the application because the user might want to preview something, make sure something is correct." The Export page showed only the full video's empty fields; the clip's title, description and thumbnail were behind a small arrow in the list further down, and only after the export. Wanted: the Export page says which video it is about, with a switch between the video and each clip or short; every video's title, description, tags and thumbnail can be read and changed there before, during and after its export; what an agent sets appears at once and is marked as set by the agent. Before an upload, one page shows the finished file playing, the thumbnail as YouTube shows it, title, description, the channel by name with its picture, and private or scheduled; the same page opens for an agent's upload and waits for his OK. The channel's name is on the Export page (it is only in File → Settings → Accounts: he found his AI channel connected, not the GTA one, only because we asked). After it: the link to YouTube Studio. The agent's side: `publish` names the channel and takes `release` as plain "private" too (it refused it and wanted `{"kind":"private"}`). The layout is agreed in [UI-32](#ui-32), which replaces the switch between videos: a list only when several are selected. Fits STU's Publish screen. | M |
| <a id="snd-16"></a>SND-16 | **Audio switches answer at once and show their progress.** George, 23 Dec, on the noise button: "can't click the wand. it never gets clicked." It was clicked: `project_audio_update_impl` cleans every speech file before it saves, so on 19 minutes of voice the wand took about 50 s and the voice chain over a minute to light up, with nothing on screen, and each further click queued another run. Save the setting at once and light the button; clean in the background with a progress line and a Cancel, playing the uncleaned sound until it is ready; start with the part under the playhead; a newer click replaces a waiting one. An export waits for it and says so. The same for noise method, amount, voice chain and mouth clicks. Acceptance: a click shows within 0.2 s on a long recording, five quick clicks run the work once, and a failed clean-up says so and leaves the sound as recorded. | M |
| <a id="ui-26"></a>UI-26 | **One list of everything the app does in the background.** George, 23 Dec: "We need a way to show to users that some stuff are done in the background like blurring. They can cancel those or pause them for later. Or see progress done. We need to be explainable." He chose Blur behind the person and saw nothing: the app was cutting him out of 21 minutes of camera (`face/matte.rs` knows its progress and nobody shows it) while graphics rendered beside it. The bar at the bottom of the window shows one line ("Blurring your background, 62%, about 1 min left"); a click opens the list: each job in plain words with why it runs, its progress, time left, and Pause, Resume and Cancel; paused and failed ones stay, with Try again. In it: cut-outs, noise and voice clean-up (SND-16), graphics, thumbnails and waveforms, transcription, model downloads, video research, exports. The place that waits for a job says so too (the preview: "Blur is being prepared"). One jobs store in Rust that every slow task reports to, not one event each; paused work goes on where it stopped, also after a restart. The part under the playhead goes first, so an effect can be judged in seconds; a long job leaves the preview smooth. Two causes of long waits, seen the same day: saving any style field, the camera's background too, draws every graphic again (about 40 here, one at a time, over 10 minutes), though nothing in them changes: a graphic renders again only when a value it uses changed; and a graphic the user just added waits behind all of them: what the user added or is looking at goes first. An export that first has to draw graphics says so: a 21 s vertical clip sat at "Exporting, 0%" for 5 minutes (computer busy) while its graphics were drawn again in portrait, one at a time, about 100 s each. Show "Drawing graphic 3 of 7", count it in the progress, and draw a clip's portrait graphics when the clip is made, two at once where the computer allows. Agents see the same list in `status`. Acceptance: every task over 2 s is in the list; pause, resume and cancel are tested for the cut-out, graphics and noise; George can say from the screen alone what the app is doing. | L |
| <a id="ui-27"></a>UI-27 | **The Shorts preview as small, or as tall, as wanted.** George, 23 Dec, trying UI-19 in the app (Edit is good, no lag or flash reported): in Shorts "the preview never becomes smaller than a specific point, capturing a lot of height", and "we can't make it cut the timeline, making it less lengthy, and having the short take over the full height". The full height is the default now, in [UI-29](#ui-29). Left here: the divider can make the preview much smaller, in every screen. Acceptance: `npm run screenshots` at 1280 and 1920 wide with the preview dragged small, and George's look in the app. | S |
| <a id="ui-28"></a>UI-28 | **The Agent tab: one scroll bar, and lines that say what.** George, 23 Dec: "Agent tab is great", but "it has 2 scroll buttons": the list scrolls, and so does the whole panel around it, down to empty black. Only the list scrolls; the same check on every other panel. Claude's addition from the same screenshot: seven lines in a row say "Used something from the library at 1:48" with no name; say which sound, clip or graphic ("Added the sound Pop at 1:48") and fold a run of the same kind into one line that opens ("Added 7 sounds, 1:21 to 1:55"). Acceptance: a test that no panel is taller than its dock with 60 lines in it, and screenshots. | S |
| <a id="ui-29"></a>UI-29 | **One layout for every editing screen.** Agreed with George, 23 Dec ([drawing](images/editing-layout.jpg)): "keep the layout as similar as possible across the screens, so the mental effort between learning each is minimal", with the timeline "as big as you can, to reduce scrolling/zooming". Edit, Shorts, Clips and Faceless have the same four places. **Left:** what the video is made of: Transcript, Chapters (not in Shorts and Clips), Search; Shorts and Clips have their list as the first tab, Faceless its steps. **Middle:** the tools, the same five tabs in the same order: Inspector, Media, Agent, Notes, Clean up. Clean up holds today's Jump cuts, Mouth noises, Joins and Zoom as pages; a short's Look and Style become pages of the Inspector; Notes comes to Shorts and Clips. **Right:** the preview. **Bottom:** the timeline, about half of the height. **The shape of the video decides the one difference:** a wide video has the timeline under everything; with a tall one the preview takes the full height and the timeline ends beside it. So a long Faceless video looks like Edit and a short one like Shorts, and a 9:16 project in Edit changes too. The Preview and Timeline panels lose their title bar, which gives its height to the picture and the tracks. **Users can move and resize every panel, and it stays:** kept through a restart and an update of the app (a new or renamed panel joins its group, the rest stays where the user put it), and right in another window size. Reset brings the default back. Claude's choices: one arrangement is remembered for wide videos and one for tall ones, so a change made in Edit is there in a long Faceless video too; the Transcript and Review layouts stay in the File menu for wide videos; arrangements saved before this are dropped once. Drawn at 1440×900: the timeline is 398 px high (256 today) and the picture 626 px wide (543 today). Acceptance: `npm run screenshots` of the four screens, and Faceless in both shapes, at 1440×900 and 1920×1080, with no tab cut off and the timeline at 45% of the height or more; every control of today's panels is still there; tests that a moved panel survives a restart, a new panel and another window size, and that Reset works; George edits one real video in it before it is final. | M |
| <a id="ui-30"></a>UI-30 | **One key fills the window with a panel.** George liked it, 23 Dec. Point at a panel, press the key, and it fills the window; the key again, or Esc, puts everything back as it was. For any panel, the timeline and the preview above all. The key is in Settings → Shortcuts, and a button on the panel does the same. The place in the video, the zoom of the timeline and the selection stay, and it is never saved as the user's layout. Acceptance: a test that the layout after it is the same as before it; the preview plays on while it grows; screenshots of the timeline and of a tall and a wide preview filling the window. | S |
| <a id="ui-31"></a>UI-31 | **Timeline rows fit the height by themselves.** George liked it, 23 Dec. The rows get lower or higher so every track shows without scrolling, down to a height that can still be read and clicked; only then does it scroll. Picture and voice rows get the most room, effects and music less, and empty rows are the lowest. A row the user sized by hand keeps its size, and "Fit rows" gives it back to the app. Acceptance: ten rows (captions, zooms, layouts and seven tracks) show with no scrolling at 1440×900 in the [UI-29](#ui-29) layout; a test for few, many and hand-sized rows; no slower playback. | S |
| <a id="ui-32"></a>UI-32 | **Export is a page in two steps.** Agreed with George, 23 Dec ([drawing](images/export-layout.jpg)), after a look at Premiere, DaVinci, OpusClip and YouTube Studio. It opens in place of the editor, with "Back to editing", and the preview is on the right as in [UI-29](#ui-29). **Step 1, Export the file:** quality, where to save, other files (subtitles, transcript, sound, for other editors), changes since the last export, advanced settings; the check of the edit under the preview. **Step 2, Upload to YouTube:** title, description, tags and thumbnail, open to read and change; the finished file plays on the right, over the channel with its name and picture and private, scheduled or draft. The upload button says the channel and who sees it ("Upload to The Aero, private"). Step 2 opens at any time, also before and during the export; only its upload button waits for the finished file. Someone who wants just the file stops after step 1. **One video has no list** (George: "in many cases the export will be about a single video"): its name is on the page. In Edit that is the full video, in Shorts and Clips the one that is open. **The list on the left comes only when several are selected** as Export is clicked, holds only those, and shows each one's state (not exported, exporting with its progress, changed since, ready to upload, uploaded). What the page must show and the agent's side: [PUB-4](#pub-4). Claude's choices: an agent's upload opens step 2 and waits there; past exports and the money spent on the video fold under step 1. Acceptance: `npm run screenshots` of both steps with one wide video, one tall one and three selected, at 1440×900 and 1920×1080; every control of today's Export and Publish windows is still there; a test that one video shows no list and that nothing uploads without the button. | M |
| <a id="gfx-13"></a>GFX-13 | **A graphic plays the moment it is added.** George, 23 Dec, adding the Like overlay: "It says rendering. Can we add the background rendering in low quality as we did with graphics? In Adobe Premiere, graphics are instantly ready, here it takes a long time, what's wrong? Let's check and **discuss in the future**." Why, from the code: Premiere draws its own graphics live; ours are web pages, and before one can play a hidden browser takes a picture of every frame and packs them into a WebM. Even the preview's "draft" is at the export's size and frame rate (`Quality::Draft` in `graphics/render.rs`), so a 1080p export can reuse it. **Measured that day on the GTA 6 project:** after the update to a new version the app drew the graphics already in the edit again, one after another from 15:49: 20 in 14 minutes, 40 s each on average (1.4 to 5 s long, 1920×1080 at 60 frames a second), and the Like, added at 16:01, waited behind them. So two things come before any new design: the graphic just added or under the playhead is drawn first, and an update, or a style setting that does not show in a graphic, does not redraw it (`Spec` key: HyperFrames version, files, style fingerprint; find which part changed). Then measure: seconds for a 3 s overlay, split into starting the browser, taking frames and packing. To discuss: (1) play the page itself over the preview until its video is ready, since the app's window is a browser already (it must sit in the right place, follow the playhead, and look the same); (2) a small, low frame rate version first, the full one after it in the background, which costs a second render; (3) ready videos shipped for the built-in overlays in their first text and style; (4) a browser kept open between graphics. Shows its progress in [UI-26](#ui-26). Acceptance: after the talk; the aim is something moving within a second. | M |
| <a id="chk-5"></a>CHK-5 | **The check on a real edit (23 Dec).** On the GTA 6 copy it no longer calls lines said twice on purpose a mistake (CHK-4 holds). Two things to fix: the Like overlay is warned about for "example text" because it reads "Like", which is what it should read (a template says which of its texts are real words); and the frames of the graphics, where a covered face would show, were not looked at, because they were still being drawn after 3 minutes ([GFX-13](#gfx-13)): the check should finish by itself when they are ready, and say so on the Export page. | S |
| <a id="agt-9"></a>AGT-9 | **Read the second part's words in the video.** 23 Dec, on the GTA 6 edit: once a take short exists for a recording, `transcript_get` with that recording's `stream` gives the words on the short's timeline (37 words, 232 "cut out"), and there is no way to ask for the video's. An agent then can't place anything on the second half by its words. Without `short`, read the video's timeline whenever the recording is on it, and best give both parts in one answer. Acceptance: a test with two recordings and a take short; tools that take `atWord` agree with it. | S |
| <a id="fix-12"></a>FIX-12 | **An FFmpeg left behind blocks the update.** 23 Dec: after a video was studied (`video_research` on a short), one FFmpeg that reads its sound kept waiting for two hours after the app had closed, and the installer could not replace `ffmpeg.exe`. Every FFmpeg the app starts must end with it, also when a caller gives up or the app is closed by force (a Windows job object), and the installer names and ends leftovers from its own folder. Acceptance: a test that drops a reader half way leaves no process; closing the app during research, an export and a preview leaves none. | S |
| <a id="snd-17"></a>SND-17 | **Voice chain explained in plain words.** George, 23 Dec: "What voice chain does?" and "We need more explanatory information about voice chain." Give it a plain name (such as "Polish my voice"), a line under the switch on what it does (less rumble, even loudness, softer s sounds) and when to use it, that it does not remove noise, and a before / after button on the part at the playhead. The same treatment for noise reduction's Deep, Light and Steady, and mouth clicks. Acceptance: George can say what each does from the screen alone. | S-M |
| <a id="snd-15"></a>SND-15 | **As few sound effect tracks as possible.** Built: [Architecture](architecture.md#snd-15-built). On a copy of the GTA 6 edit four tracks became two with every sound unchanged. George's edit has two effects tracks, and three sounds added to a copy made no third. Left: George hears that the edit sounds as before. | S |
| <a id="pub-3"></a>PUB-3 | **The thumbnail studio.** George, 23 Dec: "simple and fast to use and focuses on the essence. A face or an object or multiple objects, then reference, copy style". Three things go in, one picture comes out: (1) **who or what is in it:** one or more pictures of his face, a person or an object; (2) **references:** successful thumbnails, his own or another creator's, whose style is copied (layout, colours, letters, light), not their words or faces; (3) **what he wants, in words**, which AI makes into a better prompt. **Finding references is half of it:** one library of all his pictures and all reference thumbnails, searched by topic and channel, filled from a link, a file or a followed channel ([research tab](research-tab.md)). **His photos can be changed with words** ("change my shirt", "make me rich"), saved as a new picture beside the original. Already there to build on ([PUB-1](architecture.md#pub-1)): the photo library with labels, at most 4 photos a drawing, the prompt improver, drawing at about 7 cents; the references sit in a style today and can't be searched. From the test of today's screen: subjects, references and the finished thumbnail are clearly apart; choosing a picture never makes it the thumbnail by itself; any choice can be undone or removed. The price shows before each drawing. It is the Thumbnails page of [STU-3](transition-to-aero-studio.md#stu-3). The GTA 6 project still holds his photo as its thumbnail: replace it before an upload. Acceptance: from an empty page, a face, a reference found by topic and one line of words give a thumbnail in under 2 minutes without help. | M-L |

Order: see [the table at the top](#the-order-george-23-dec).

### <a id="auto-4"></a>AUTO-4: the whole AI side, reviewed for tokens and reliability (L)

**Do not build this yet: George wants to discuss it first.** 23 Dec: "The token/reliability part
must be deep, into all of AI agent side. We need to discuss it. We need to do it right."

**Before the talk, a review (reading and measuring only)** of everything an AI does in or with the app:

1. The agent's text: skill, rules, graphics rules, every preset's method, tool descriptions, server instructions.
2. The tools: which calls every edit makes, which are always made together, which answers are long, which get refused and retried, what needs `more`.
3. The app's own AI calls: filler and retake review, moments, chapters, shorts and clips, video research, packaging, the faceless pipeline.
4. Looking: frames, boards and transcripts read, how many and how large.
5. Misses: what agents forgot or got wrong in the EVAL-1 runs, the GTA 6 edit and George's corrections.
6. Clients: Claude Code, Codex, and later free local models (EVAL-3).

For each: what it costs (calls, tokens), how often it goes wrong, and one of three answers: code
in the app, a smaller AI call with a checked answer, or the agent's judgement. No numbers are
guessed: they come from recorded runs, or are marked as missing.

**For the talk, one page:** the costliest and least reliable parts, a proposal for each, and what
George decides: how much the app does without asking, which quality he won't trade for tokens,
the order, and how we prove it (which videos are rerun, what counts as better).

**First input for the review: fixed rules move from the prompt into the app**

George, 23 Dec: "A lot of stuff we have been making are rule-based or prompt/skill based. We need
to see which parts can be made in the app deterministically, so we keep token count low, and also
quality and reliability high." A first look at `gta6.md`, `rules.md` and `graphics.md`: the text
is not the main cost (the whole GTA 6 method with its rules is 19 KB). The cost is the many calls
that carry out rules with fixed numbers, and the misses when an agent forgets one.

**The line:** if a rule has a number or a fixed order, it is code. The agent says what a moment
means; the app works out where, when, how loud and on which track.

| # | Today the agent follows text | The app does it |
|---|---|---|
| 1 | Each myth takes a swoosh 0.6 s before the cut, a card on its first word, a red build-up 2 s before the verdict with a riser, the verdict or check mark, a buzzer or chime 0.2 s in, a flash cut, a chapter | One call with the list of myths (number, title, first word, settling word, result): the app places all of it as one undo step, picks the verdict graphic from the layout playing there and keeps it off the face |
| 2 | A sound on each graphic (SND-14), its level under the voice | The template names its sound (`data-cues` exists); the app adds it with the graphic when the preset wants sounds |
| 3 | Which track a sound goes on (SND-15) | The app repacks the tracks |
| 4 | Limits: a sticker every 10 s, 4 to 6 zooms a minute, 1 to 2 memes a minute, never over a card or a verdict | The app spaces them and refuses, or moves, one that breaks a limit |
| 5 | Filling "nothing changes on screen" and long silent stretches by hand | `check` offers the fix as one batch, from the preset's own moves |
| 6 | Key-line captions: emphasis word by word; keeping "δεν" on the verdict's line | Marks from the myths and moments already found; a caption line never splits after a "not" |
| 7 | Music: set the ducking, pick, place, stop on a fail, bring back | One call with the mood |
| 8 | "Point at this": find a steady moment, place an arrow (FX-7) | From a note's circle: an arrow over the moving picture where the thing holds still. No freeze frames |
| 9 | Order rules: moments, chapters and graphics after the last cut | The app knows what a cut made stale, and says so or redoes it |
| 10 | The closing summary of what ran | Written by the app from its own history |

Also: the hype pass may freeze the picture on a shock or a fail (`hype.rs`). George wants no
freezes in his GTA videos, so freezes become a preset choice, off in GTA 6.

**Stays with the agent:** which lines are a myth, its test and its verdict; what is funny; choosing
or writing a graphic for an idea; reading George's notes; looking at the frames at the end.

After the talk: one piece per PR in the order agreed, each deleting the text it replaces. Every piece can also be run by hand in the app. Acceptance: fewer calls and
tokens than the first run, the same or better edit on George's look at it, and a test for each
rule that moved.

<a id="style-copying"></a>
## Then: copying styles from videos

George, 7 Dec: perfecting copying the style of videos he gives comes first. The tools are built
(see [Architecture](architecture.md#kit-1) for the four-part graphics design). What is left is
their runs on George's references and the leftovers below.

<a id="sty-2"></a><a id="kit-5"></a>
### STY-2 / KIT-5 — First real style: the shorts style from George's references

The first style copied (KIT-10's first run), in the four-part shape: a palette, a type and
surface, a motion pack, `design.md`, and 8–12 graphics across its kinds. Waits for George to name
or drop his shorts references (`Desktop\Youtube\Shorts` is empty). **Named 23 Dec** (edit style, not content; notes in the research folder as each is studied):
  gaming shorts [FoltynGaming](https://www.youtube.com/shorts/fuQq96Gmniw) (**best**, studied),
  [Caylus](https://www.youtube.com/shorts/o8o3eoRo3wc), [MrRoflWaffles](https://www.youtube.com/shorts/-K0vhcDYr9g);
  the Aero (AI) channel, long: [Ben AI](https://youtu.be/tHhlKXpJEHE), [Duncan Rogoff](https://youtu.be/52beXO-k4lA),
  [Joseph](https://youtu.be/TxiP5B4TzTU), [Koussay Alabed](https://youtu.be/GKk_LBuHvHs), [Chase AI](https://youtu.be/EYzW3slyG24),
  [Jack Roberts](https://youtu.be/F1Ou8TWfa_8), [Goretska AI](https://youtu.be/8-iWyt-L20U), [Jad M.H](https://youtu.be/DT1e-Fo5SIU).
  All eleven are studied: [Style references](style-references.md), with suggested blends.
  **George, 23 Dec:** a style is not tied to a channel; each is unique, blending several creators.
  **Gaming needs no new style:** `GTA 6` ([GTA-1](architecture.md#gta-1-built)) already covers the long 16:9 myth videos. What the
  shorts add to it is listed on that page. **Long explainers get two new styles** (George, 23 Dec):
  [Workbench and Afterglow](style-references.md#suggested-styles-our-own-blends). Receipts is dropped.
  Aero is mainly long, shorts maybe later; The Aero (GTA) makes both. Candidates (7 Dec,
[skills for videos](skills-for-videos.md)): Lightbox, Eclipse and Motion Graphics V3
(talking-head shorts with words, shapes and clips behind the person), Graphite and Skylight
(captions with one coloured word, a card or B-roll every few seconds). George picks.

1. Break down the references into palette, typography, motion, useful graphic kinds and what to
   leave out. Keep the breakdown in the style.
2. Add portrait motion rules, kinds and linked library examples to the same style. Check fonts
   and files. The style's sound set stays opt-in; the first cues were judged weak.
3. Try one graphic on the 25 Oct take with the real face, captions and audio, through KIT-3's
   options. Over-face is settled (George, 22 Nov): captions and low panels may sit over the
   mouth to clear platform UI. Show the sample before building a full set.
4. Compare relevance, readability at phone size, timing and coherence. George must want to keep
   it. Then a full short, another topic or aspect ratio, and an EVAL-1 rerun.

### Leftovers of built items

| ID | Left to do | Size |
|---|---|---|
| <a id="kit-6"></a>KIT-6 | The agent builds from parts ([built](architecture.md#kit-6)). Left: the EVAL-1 runs (tutorial no worse on corrections and cost; one short in a non-App style uses the style's graphics for at least 80% of its graphics). | S-M |
| <a id="kit-8"></a>KIT-8 | Intake into parts ([built](architecture.md#kit-8)). Left: a run on a folder of HTML graphics George picks (every graphic passes or is listed with its reason). | S |
| <a id="kit-9"></a>KIT-9 | Look check at the start of every video ([built](architecture.md#kit-9)). Left: the EVAL-1 run showing the agent asks it once per run. | S |
| <a id="kit-10"></a>KIT-10 | Copying a style in seven steps ([built](architecture.md#kit-10)). Left: its acceptance run, which is STY-2 / KIT-5. | — |
| <a id="kit-12"></a>KIT-12 | Picture board of proposed graphics ([built](architecture.md#kit-12)). Left: the EVAL-1 run showing the agent proposes with the board. | S |
| <a id="kit-11"></a>KIT-11 | **3D in the four parts.** 3D graphics take materials from the palette's roles, a 3D finish from type and surface (clay, glass, metal, flat-shaded) and camera moves from the `turn` verb, so they swap like any graphic; the matrix gate covers them. Four to six more 3D graphics: a hero object, cards orbiting, floating icons, an isometric diagram, a globe. Objects from a small CC0 model library (Poly Haven, Kenney, Quaternius; licence kept per model) or built in code. Acceptance: each passes KIT-2 on software GL; George judges one in a real video. Only when a reference needs it; wait for George's GFX-9 verdict first. | M/L |
| <a id="kit-14"></a>KIT-14 | **Fewer styles and graphics to look through.** George, 23 Dec: "we have loads of styles and graphics right now.. We need to handle that." Counted that day: 43 built-in graphics and 4 styles (App, Broadsheet, High energy, GTA 6), before what he saved himself on the PC. **Decided:** (1) no graphics are joined: "each is unique in my eyes"; (2) the news group goes: its seven graphics (`headline`, `quote`, `picture`, `bars`, `chart`, `dates`, `verdict`) join the teaching group, already drawn in any style, and the Broadsheet style is removed; (3) `rank` joins teaching (the Clips preset counts down with it); `blank` is the empty page an agent writes a new graphic on, so it stays for agents and leaves George's list; (4) the nine overlays stay. **Before Broadsheet can go:** both Faceless presets wear it, and its pictures, thumbnail rules and tests name it (about 20 files), so they move to another style first. (5) a project's Graphics page opens on what its preset uses and the overlays, the rest behind "All"; (6) High energy stops being a style: its captions and sounds move into the High energy preset, which stays; (7) a new style dresses the graphics there are and brings at most four of its own; (8) the Faceless presets move to Afterglow. `arrow` goes with teaching too (Claude's choice). Acceptance: three groups (teaching, gaming, overlays); a faceless video renders with no Broadsheet; every preset still finds what its method names. | M |
| <a id="kit-15"></a>KIT-15 | **Grow without multiplying.** George, 23 Dec: how do we "scale the system with new graphics, while also adding new presets and new styles, across different genres of video"? Today a style holds its scene types (`Style.kinds`: which graphic, on which words) as well as its look, so each new style needs that list again for every genre, and a gaming video in another style loses its myth cards. Move it: **a graphic does one job in any look; a preset (the genre) lists the jobs and the words that call for them; a style is only the look.** Then 6 genres and 5 styles are 11 things to keep, not 30. (1) `kinds` and the playbook move from the style to the preset; a style may still say which graphic does a job in its look, at most four of its own (Workbench's board for "map of the parts"). (2) A graphic says its job; the page and the agent find it by job, genre and words. (3) A new graphic must first name a job no other does, or say how it differs. (4) The [matrix gate](architecture.md#kit-2) draws a new graphic in every built-in style, and a new style on every graphic, in 16:9 and 9:16. (5) Copying a style from a video ([KIT-10](#kit-10)) saves the look to a style and the jobs to a preset. Before the new styles are built. Acceptance: the GTA 6 preset in Afterglow still places its myth cards and verdicts, in Afterglow's look; adding a test style touches no graphic and no preset. | M |
| <a id="res-2"></a>RES-2 | Edit like a researched video ([built](architecture.md#res-2), several videos at once and graphics timing measured). Left: a run on real videos George picks, which also checks the graphics estimate. | M |
| <a id="res-3"></a>RES-3 | Cut and transition finding ([built](architecture.md#res-3)). The hand count was done on the three gaming shorts, 23 Dec: **not within 10%**, 33 of 43 cuts found and 7 that are not cuts ([the count](style-references.md#the-hand-count-res-3)). Left: find jump cuts inside one scene and the change from split to full frame, don't count flickering game lights, and read one-word captions as one word. Acceptance: the same three within 10%. | S-M |
| <a id="res-10"></a>RES-10 | Fast transitions by name ([built](architecture.md#res-10)). Left: whips and zooms by name, once a reference uses them. | S |
| <a id="res-11"></a>RES-11 | Graphics timeline ([built](architecture.md#res-11)). Left: graphics that keep moving, and fewer false plain patches. | M |
| <a id="res-7"></a>RES-7 | Music and effects under the voice ([built](architecture.md#res-7)). Left: a new song as loud as the old one, from a split music track. | S |
| <a id="res-12"></a>RES-12 | Sound effects from a split track ([built](architecture.md#res-12)). Left: telling the edit's effects from a game's when both are loud; the GTA 6 preset's sounds a minute from it. | M |

## Next: what George liked in Scarlet (10 Dec)

George installed Scarlet, another AI video editor, and named four things he likes; all four
(UI-15 to UI-18) are built in a first form, with leftovers in their rows. Build the rest in the UI-13 look. Leave out the parts that
clash with standing decisions: no chat box on these pages (AeroEdits has no built-in chat; the
user's agent works over MCP). `.cube` import is built (FX-5); colour looks are
[GRD-1](#grd-1).

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="ui-15"></a>UI-15 | Settings window and Presets page ([built](architecture.md#ui-15)). Left: a Styles page (UI-17) in the side list. | — |
| <a id="ui-16"></a>UI-16 | Preset edit page ([built](architecture.md#ui-16)). Left: nothing beyond George trying it in the app. | — |
| <a id="ui-17"></a>UI-17 | Styles page in Settings ([built](architecture.md#ui-17)), with style file import and export and each style drawn. Left: a Default toggle once it is settled what "default" means beside the preset's own style. | S |
| <a id="ui-13"></a>UI-13 | Every panel on the shared kit ([built](architecture.md#ui-13)). Nothing left. | S |

## Next: what George liked in Final Phase Lite (12 Dec)

George looked at [Final Phase Lite](https://github.com/Jadouminou/final-phase-lite) (MIT), the
free companion to the paid Final Phase Mac app: a browser window beside a Claude Code or OpenCode
session that plays a HyperFrames video live, shows the agent's steps and cost, and sends notes
about a circled spot on a frame. Take these four parts. Circle-and-note is
[NOTE-1](#note-1) below. Leave out any chat box (the user's agent works over MCP).

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="gfx-11"></a>GFX-11 | **Code places for graphic elements.** When a tool reads or checks a graphic (`graphics` read, the gate's report, `graphic_render` failures), each named element (id, or first class that isn't `clip`) comes with `file:line` for its markup, its CSS rule and its GSAP lines, at most eight lines in all, so a small model can change those lines with `graphic_write_file` `edits` without searching. Lite's `lib/locate.mjs` does this with a grep on `id="x"` / `#x` / `.x`. Acceptance: a test graphic gets the right lines for an id and a class; a local Qwen run (or a cheap OpenRouter model) makes "make the title red" on a library graphic in one edit; the tool text stays short (`the_tool_list_stays_small`). | S |
| <a id="agt-6"></a>AGT-6 | Agent activity: status, plain steps, clock, stall warning, plan ([built](architecture.md#agt-6)). Left: George watching it in the app during a real agent run. | — |
| <a id="cost-6"></a>COST-6 | **Plan usage for headless agent runs.** `claude -p --output-format stream-json` prints a `rate_limit_event` with the share of the 5-hour and weekly limits used and when each resets (not documented; Lite reads `rate_limit_info.unifiedWindows`). Where the app or a script runs Claude Code headless (EVAL-1 runner, `aeroedits` agent runs started from the app if any), record the fullest window's share and reset time with the run's tokens and API-price dollars, and show it next to the spend. Skip quietly when the line is missing. Acceptance: a parser test on a saved stream; one EVAL-1 run lists plan share used. | S |
| <a id="eval-2"></a>EVAL-2 | **Fork sessions in headless runs.** When a headless run continues an earlier session, start it with `--resume <id> --fork-session` so the original conversation stays as it was, and with `--permission-mode dontAsk --allowedTools …` so nothing waits on a permission prompt. Update [run.sh](plans/eval/run.sh) and the EVAL-1 notes in [Verification](verification.md#agent-edit-evaluation-eval-1). Acceptance: a resumed run leaves the source session's log unchanged. | S |

## Next: back from the turned-down list (12 Dec)

George, 12 Dec, after the v2.video research (Riley Brown's agent edits): bring back timed notes,
the user's words with each agent run, and colour grading. These replace the earlier "turned down"
entries for the same ideas. Nothing here starts on its own: notes wait for the user's agent.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="note-1"></a>NOTE-1 | Timed notes for the agent ([built](architecture.md#note-1)). Left: an EVAL-1 run (paid) where the agent resolves two notes, one with a circle, in one run with one check. | S |
| <a id="agt-7"></a>AGT-7 | **Agent runs as versions, with the user's words.** Each agent run (SAFE-2 run ids, a checkpoint before each) shows as a version, V1, V2…, with what the user asked in their words, the model, a one-line summary, the changes at their times (DLV-6's comparison between the run's checkpoint and its end) and the notes it resolved (NOTE-1). The MCP server does not see the chat, so the agent sends them: `request`, `model` and `summary` on a `more` action, one `request` per user message. History panel lists the versions; "Go back to V3" uses SAFE-2's run undo and is itself a new version. Kept only in the project, inside the 2 GB history. Two versions play side by side, in sync, with one playhead (23 Dec, from v2.video). Acceptance: two runs make V1 and V2 with words and change lists; going back to V1 restores its edit as V3; an EVAL-1 run records each user message once; two versions of different lengths play side by side from the same moment of the recording. | M |
| <a id="grd-1"></a>GRD-1 | **Colour grading by the agent.** The measured correction for the camera is [built](architecture.md#grd-1-built). Left: a grade per clip for footage from several takes or cameras, matching one clip to another (two clips with different white balance within ΔE 5 on skin; `gpu_cpu_graded_camera_within_tolerance` covers the per-clip grade); a gentle default look ("soft contrast, warmer skin, light vignette"). | M |

## Next: what eight AI-editing workflow videos teach (12 Dec)

George sent eight videos on editing with Claude Code (27 Nov–11 Dec): Jad M.H.
([DT1e-Fo5SIU](https://youtu.be/DT1e-Fo5SIU)), Goretska AI ([8-iWyt-L20U](https://youtu.be/8-iWyt-L20U)),
Jack Roberts ([F1Ou8TWfa_8](https://youtu.be/F1Ou8TWfa_8)), Chase AI ([EYzW3slyG24](https://youtu.be/EYzW3slyG24)),
Koussay Alabed ([GKk_LBuHvHs](https://youtu.be/GKk_LBuHvHs)), Joseph ([TxiP5B4TzTU](https://youtu.be/TxiP5B4TzTU)),
Duncan Rogoff ([52beXO-k4lA](https://youtu.be/52beXO-k4lA)) and Ben AI ([tHhlKXpJEHE](https://youtu.be/tHhlKXpJEHE)).
All of them build by hand, in skills, what AeroEdits already is: steps with an OK after each (cut,
then a plan, then stills, then motion, then sound), a live preview so nothing re-renders, graphics
rendered one at a time, a picture board and options before building, one design file for every
graphic, a library reused before writing new graphics, keep the last take, timed notes (NOTE-1),
and corrections saved as rules in the preset. Their biggest pain (re-rendering a whole video for
one change) does not exist here. Joseph's Kallaway style (text on top, graphic in the middle, the
person cut out at the bottom, 72% full-screen graphics, a change every 0.5–1 s) needs LAY-6's
cut-out. Goretska's 3D demos use rigged characters with walk cycles: GEN-3's `scene3d` maker
should take those (licence checked per model). What is new:

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="scr-1"></a>SCR-1 | Cut against the user's script ([built](architecture.md#scr-1-built)). Left: George tries it on a real scripted recording. | S |
| <a id="sync-1"></a>SYNC-1 | **Camera and mic in sync.** Duncan's "fix I always forgot": the camera picture ran a little behind his voice; Chase checks lip sync on every rough cut. Measure the offset between the webcam picture and the mic: mouth opening from the face tracks (face framing already finds the face) against the speech loudness over 30 s of talk. Over one frame, propose the fix as a stream offset (one undo step); the cause belongs in AeroShoot if it repeats. Acceptance: a fixture shifted by 120 ms is found within 20 ms; an unshifted one gives nothing; preview and export use the offset. | S-M |
| <a id="var-1"></a>VAR-1 | **Versions of one short.** Chase records three hooks for one body and posts recoloured copies as separate trial posts. A short can carry other hook takes and other palettes from its style (the four parts make a palette swap free): one call makes the versions, each its own short sharing the body's edit, named v1, v2…, each with its own package for PUB. Only when the user asks; never a batch on its own. Acceptance: two hooks × two palettes give four shorts whose bodies match frame for frame; a change to the body reaches all four. | M |
| <a id="web-1"></a>WEB-1 | **A website as B-roll.** When a line names a website, Duncan has Claude record it: scroll to the part, zoom, a box and a label. Do it without screen recording: a full-page screenshot with chrome-headless-shell (already in the graphics runtime) and the element's box, then a `webpage` graphic that scrolls, zooms and draws the box and label in the video's style. Public pages only, no sign-in; the URL and date are kept with the picture. When the user reads the page aloud (23 Dec, from Scarlet), each line is highlighted as it is said: the page gives every word's box, the transcript its time, so no screen OCR; a line read twice lights twice, and the picture stays until the last word is said. Acceptance: a local test page gives a 6 s graphic that ends with the box on the named element; it passes the gate at 16:9 and 9:16; on a read-aloud fixture each highlight starts within 0.25 s of its first word and none ends inside a word. | M |
| <a id="snd-11"></a>SND-11 | **Sound effects you feel but don't notice.** Koussay and Chase: three families (whooshes on transitions and big moves, clicks and pops when something lands, a riser and a hit for a build-up), each with its own level; a small keep list (10–15 sounds) picked by ear, not the whole library; Duncan: "if you can pick out a sound effect while talking, it's too loud". Graphic cues (SND-2) pick the family from the event (full-screen in or out, element lands, `emphasize`/`count`), sit a set number of dB under speech, and a style keeps its keep list, chosen in the Sounds panel with play buttons. Still opt-in. Acceptance: cues on a test graphic get the right family and sit at least 12 dB under speech; only kept sounds are used. | S |
| <a id="res-9"></a>RES-9 | **Learn from an edit made by hand.** Koussay gave Claude Premiere's XML of two shorts he sound-designed himself, since Claude can't hear. Read FCP7 XML, FCPXML and OTIO files (read-only): cut lengths, each sound effect's name, time and level, music level, graphic times. Feed them as measures into the RES-2 preset draft and RES-7's sound rules, like a researched video but exact. Acceptance: a Premiere-exported fixture with two sound effects gives their times and levels in the draft within one frame and 0.5 dB. | S-M |
| <a id="eval-3"></a>EVAL-3 | **An edit driven by a free local model.** Jad edits with Qwen 4 on a Mac Mini through Ollama, slower but free. Run the EVAL-1 tutorial with a local open model through an MCP client that supports it (OpenCode, or Codex with a local provider) on George's RTX 3060: tool-call errors, wrong arguments, corrections, time. List where the tool text trips a small model and fix the worst ones (GFX-11 helps). Acceptance: a report in Verification beside the Claude baseline. | S-M |
| <a id="agt-8"></a>AGT-8 | **A second pair of eyes, and the model split.** Chase has a fresh subagent that didn't build the graphics check the rendered frames; Jack runs critics until they agree; Ben plans on the strongest model and makes small revisions on a cheaper one. In the skill text, said once: when the client has subagents, one that didn't build the graphics checks the boards (`storyboard`, `frame_render`) against the style and the reference, and the builder fixes; plan on the strongest model, small changes may go to a cheaper one. All the reviews (`check`, boards, heard joins) run together on one version and their findings go into one repair pass, not a fix after each (23 Dec, from Scarlet); the repair leaves alone what the user kept or changed by hand. Acceptance: an EVAL-1 run with the text misses fewer planted faults (a covered face, a cut-off word) at no more than 15% more cost; the findings are fixed in one repair pass. | S |

## Next: what Scarlet, Final Phase Lite and v2.video did since (23 Dec)

George, 23 Dec, after a look at 30 days of [Scarlet](https://github.com/Forward-Future/scarlet)
(MIT), Final Phase Lite and [v2](https://github.com/agentnativeinc/v2) (MIT): add all of these.
Read from their code and changelogs, not from running them. HEAR-1 and DIR-1 come first of the
four. Four more parts are in [WEB-1](#web-1), [NOTE-1](#note-1), [AGT-7](#agt-7) and
[AGT-8](#agt-8). Left out: speeding through waits, watch folders and screen OCR (turned down
before), linked computers, team features, and using v2 itself (no native Windows version).

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="hear-1"></a>HEAR-1 | **Listen to the edit without the transcript.** A transcript can join a false start to the line after it, and every check that reads the transcript then misses it. Send the edited speech in overlapping passages to a model that hears, through OpenRouter, asking only for every word as it sounds, with hesitations and cut-off words; never show it the transcript or say what to look for (Scarlet's `heardSlips.ts` says naming the fault makes a listener find it). Compare the answer with the kept words: a broken-off word, a repeat or a word the transcript lacks becomes a finding with its time and both texts, and joins the Joins list. Evidence only: the agent proposes the cut or says why it stays. Runs when the user or their agent asks, price shown first; after a fix only the changed passages are heard again. Acceptance: a fixture with a planted false start that its transcript hides is found; a clean edit gives no finding; tests mock the model; one live run in English and one in Greek lists hits, false alarms and cost. | S-M |
| <a id="dir-1"></a>DIR-1 | Spoken directions, "editor, zoom in here" ([built](architecture.md#dir-1-built)). Closed by George 23 Dec without a spoken trial (a direction typed into the transcript became a note; hearing the word in a real recording was not tried). Left, only if it is wanted: an EVAL-1 run where an agent does two directions, in English and in Greek (paid, not run); a place to change the word in the preset page. | S |
| <a id="eval-4"></a>EVAL-4 | **A list of past mistakes, tested again.** Every mistake George reports in an edit can become an entry: what was wrong, where, its cause (our code, what the agent could not see, or the agent's choice) and a check. Mistakes in our code get an ordinary test; the agent's choices get a small headless case beside the EVAL-1 runner. Rerun when a prompt, a tool text or the model changes, and compare with the last run; an entry the current model passes without its rule lets that rule be removed. George approves each entry; nothing is learned on its own ([LOOP-1](#loop-1)). Private recordings and transcripts stay out of the repository. Acceptance: five mistakes from his past feedback are entries; one command runs the free ones and names what got worse; the cost of the paid ones is listed. | S to start |
| <a id="chk-3"></a>CHK-3 | Flashes and twitches, in `check` ([built](architecture.md#chk-3-built)). Left: a look at its notes on a real edit. | — |

## Next: Research tab (TRK)

<a id="trk"></a>
Track YouTube channels per niche (GTA 6 first), see what works, get the next video to make and
a plan to replicate one. Design, channels, the data sources measured on 12 Dec and questions for
George: [Research tab](research-tab.md). Order: TRK-1, TRK-2, TRK-6, TRK-3, TRK-4, TRK-5, TRK-7.

| ID | Work and acceptance | Size |
|---|---|---|
| <a id="trk-1"></a>TRK-1 | **Profiles and refresh.** Profiles in the app data folder (GTA 6 seeded from [channels.json](gaming-research/channels.json)); refresh on request from RSS (exact new views and dates) and yt-dlp's flat listing (subscribers, length, last 30 long uploads); shorts with views (one yt-dlp call per recent short), ranked apart from long videos; add a channel from any link; daily snapshots; the numbers (× median, views a day, growth, on-topic share). A `ChannelSource` trait with the keyless source built and a YouTube Data API source stubbed behind an empty `youtubeApiKey` setting, for George to fill later. Acceptance: tests on saved feeds and a saved API answer with no network; a live refresh of the 18 channels under 3 minutes the first time, under 1 after ([details](research-tab.md#trk-1-profiles-and-refresh-back-end--m)). | M |
| <a id="trk-2"></a>TRK-2 | **Formats.** The agent names each on-topic video's format from a list kept per profile; the app counts score, channels and saturation. Acceptance: the first GTA run finds the six formats of the first read and names every video over 3× median. | M |
| <a id="trk-3"></a>TRK-3 | **Suggestions.** The agent reads the dashboard in layers and writes 5 ideas, each with sources, numbers, what to record and a thumbnail line; ideas keep a status and say long or short; The Aero (*mine*, Greek) keeps ideas off what George made, and titles come in Greek in his style. Acceptance: an idea citing a video not in the snapshot is refused. | M |
| <a id="trk-4"></a>TRK-4 | **Replicate a video.** From a row or idea: `video_research get`, beats with times, the hook in full, frame boards per beat, a record list of what to do in the game, RES-2's recipe, title pattern and thumbnail. Acceptance: on one HJDoogan and one FoltynGaming video, the record list covers every beat. | M |
| <a id="trk-5"></a>TRK-5 | **The Research tab.** A workspace beside Edit, Shorts and Clips, open with no project: videos table, format cards, ideas with "Make it" (new project with the record list in `plan.md`), a channels page. Acceptance: `npm run screenshots` of every area at phone and desktop width on a canned 18-channel profile. | L |
| <a id="trk-6"></a>TRK-6 | **MCP access.** Ops on `video_research` (`profiles`, `refresh`, `channels`, `dashboard`, `formats`, `suggest`, `idea`), one short skill section. Acceptance: `the_tool_list_stays_small`; a headless run asked "what GTA 6 video next?" cites real videos; cost listed. | S |
| <a id="trk-7"></a>TRK-7 | **More profiles.** Stickman documentaries, mini-drama stories, automations; faceless niches start a faceless production ([GEN](#gen)). None for now: a niche is added with its channels when George wants it. | S each |

## Next: Aero Studio (STU)

One app for ideas, recording, streaming, editing, thumbnails and publishing, for several channels
and formats (George, 23 Dec). The plan, steps
and open decisions are in [Transition to Aero Studio](transition-to-aero-studio.md); it takes in
the Research tab above as its Ideas section. George, 23 Dec: the name and the mockup are OK.
Planned, not started: building waits for his word.

## Next: FCL faceless videos

<a id="fcl"></a>
The Rust faceless foundation, research/script validators, narration import, visual checks,
package integration and Broadsheet assets are built. See [Architecture](architecture.md#faceless-productions-and-publishing)
for the data flow and [Verification](verification.md#faceless-and-publish-acceptance) for untried paths.
FCL-0, FCL-2, FCL-3, FCL-8 and FCL-13 to FCL-16 are done; their IDs stay reserved.

| ID | Left to do | Acceptance / dependencies |
|---|---|---|
| FCL-1 | Improve event grouping and calibrate fit/attention only from labelled examples or our own outcomes | Preserve manual join/separate/triage and visible score parts; low-shared-word event splits remain a tuning limitation, not a failed new test. Needs labelled groups/outcome data. |
| FCL-4 | Real-script voice acceptance | No new TTS implementation needed. Follow the voice run in Verification; George listens and approves. |
| FCL-5 | Finish the dedicated Broadsheet parts | Left to decide: artifact (a screenshot with its line marked), gates (pass/fail checks), tiles (a grid of names), anchor and flip3d have no definition here; build one when a real story needs it. STY-2 reference approval and runtime compatibility constrain visual work. |
| FCL-6 | Agent-run real-film visual acceptance | Intake is built (`library` `kind: image` `use`/`draw`). Left: verify gap fill, word/action cues, reading time and visual variety on a complete production. Requires accepted voice and source assets. |
| FCL-7 | Faceless openings and bed | Built 17 Nov (CL-11). Left: George listens to a real production's bed and opening before the defaults stay. |
| FCL-9 | Made-list and status acceptance | Recheck built 17 Nov (CL-12, mocked). Left: an approved private upload (PUB-2) showing the made-list and status outcomes, and a scheduled one. |
| FCL-10 | EVAL-1 for long and short | Preset Run follows a production's stage. Left: EVAL-1; both formats reach approved private upload with correction/time/cost evidence. Requires preceding FCL/PUB acceptance. |

<a id="pub-2"></a>
### PUB-2 — Validate the existing upload workflow

Zernio account/channel selection, private/scheduled/draft requests, journal and lost-reply
lookup exist in `publish/{mod,zernio}.rs` and `commands/publish.rs`. Left: a real private
upload approved and performed by George, with saved package, correct disclosure/channel,
real visibility, Studio link, retry and status behavior. Do not infer success from a returned
post alone. FCL-9 owns faceless release-time/source checks. No live upload was performed yet.

## Checks waiting on George

Built and tested; each needs George's eyes, ears or machine. They do not block other work.

- <a id="snd-8"></a>**SND-8** ([built](architecture.md#snd-8)): the bug where adding music stopped
  the app's playback (9 Dec) is closed: on 23 Dec George added music to the GTA 6 edit in the
  installed app and playback was fine. Left: he listens to a repeat join (a bed shorter than the
  video, where it starts again).
- <a id="snd-5"></a>**SND-5** ([built](architecture.md#snd-5)): each noise model's cleaned audio
  is kept in the project (9 Dec); he checks that switching back is quick.
- <a id="pub-1"></a>**PUB-1** ([built](architecture.md#pub-1)): the thumbnail photo library and
  prompt improver (9 Dec). He adds his photos, draws real thumbnails and judges them; a style gets
  example thumbnails once he has ones he likes.
- <a id="lay-4"></a>**LAY-4** ([built](architecture.md#lay-4)): "not good enough" (9 Dec): the
  background is not removed well. The fix is [LAY-6](#lay-6).
- <a id="lay-5"></a>**LAY-5** ([built](architecture.md#lay-5)): graphics behind the person; an
  STY-2 sample on the 25 Oct take that he keeps.
- <a id="fcl-11"></a>**FCL-11** ([built](architecture.md#fcl-11)) and <a id="fcl-12"></a>**FCL-12**
  ([built](architecture.md#fcl-12)): his look at a faceless short with the depth push, and his
  listen to a full faceless short on the free draft voice (drafts only, or more).
- How to test, written out for him (9 Dec, [Verification](verification.md#georges-checks)):
  FCL-11, FCL-12, LAY-5, <a id="fx-1"></a>FX-1, <a id="gfx-9"></a>GFX-9, <a id="snd-2"></a>SND-2,
  <a id="lay-3"></a>LAY-3 and <a id="ftg-2"></a>FTG-2. They stay here until he has tried them.
- New on 23 Dec: DIR-1, NOTE-1, AGT-6, SAY-1, CHK-3, the camera frame and the Mac app, with click
  paths in the same [list](verification.md#georges-checks).
- Greek: a longer test recording is not needed (George, 23 Dec); his GTA 6 parts (13 and 6 min, Greek) cover it.

## Later: a better person cut-out (LAY-6)

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="lay-6"></a>LAY-6 | **Remove the background properly** (George, 9 Dec: "Background is not removed well" in the Presenter cut-out, LAY-4; the same matte drives FX-1 and LAY-5). Seen on his 8 Dec recording: the cut-out keeps his black gaming chair, half-clear smudges of the bag and bed behind him and faint pillows. 23 Dec, Blur on the GTA 6 edit: "the overall quality is not good enough. Even zoom/skype realtime was better. We need a better process/model for this." At 0:13.6 the chair and a piece of the sofa stay sharp beside his shoulder, a thin bright line runs round his hair and shoulders, and the blur itself is blocky (squares instead of smooth light). Until this is done, blur, remove and Presenter are not offered to him or used by agents in his videos. Causes: MediaPipe selfie segmentation (450 KB) is a small model; the camera picture is squashed from 16:9 to 256×256; each matte is blended 35% with the last (it lags a move); its soft values are used as they come, so a 30% "maybe person" shows the room through. Work: try MODNet (Apache-2.0, 26 MB, CPU) and BiRefNet lite (MIT, 115 MB fp16, needs the GPU pack for a long recording) on his recording with the `matte_probe` sheet (frame beside its cut-out over magenta); keep the one that drops the chair and the clutter; keep the camera's shape (pad, not squash), sharpen the edge against the full-size frame, drop the lag, and store a finer matte. Also look for a model made for video, which stays steady from frame to frame, with a licence that lets the app ship it; take the room's colour out of the edge (the bright line); draw the blur smoothly; run on the graphics card where there is one, the part under the playhead first (UI-26). **Tested 23 Dec** on 10 s of his camera and 7 stills: BiRefNet lite is the best (clean hair and hands, sofa and bag gone, about a fifth of today's flicker) but **no model drops the chair**, and a fast hand vanished in one frame. MODNet is out: pieces of the room and holes in the shirt. BiRefNet runs at 0.38–0.44 s a matte on his RTX 3060 (CUDA pack, about 3 GB more GPU memory), so about 1.5 h for 20 min of camera at 10 a second; on the CPU it is not practical, so without an NVIDIA card today's model stays, with the new edge and blur. Settings: 1024×1024 stretched, ImageNet normalisation, sigmoid; no blending with the last matte; keep every large piece, fill small holes; room colour taken out of the edge; blur the room with him left out. Only the kept parts of the timeline are done; export must wait longer than today's 20 min; mattes take about 250 MB for 20 min. Dropping the chair by depth (Depth Anything) failed. **The chair comes off with SAM 2.1 tiny** (Meta, Apache-2.0, 156 MB, downloaded with George's OK): two clicks on the chair and four on him (each the other's "not this") in the first frame, then it followed the chair through the whole 10 s from 3 frames a second. The chair's shape, blended between those frames, is taken out of the BiRefNet matte, and thin strips cut off from the body are dropped. On a light background hair, neck and hoodie stay clean; a speck by the ear and a small point on the shoulder are left, and the first frame's own mask is messy (start from the next). Measured only on the processor with PyTorch (5–8 s a frame for both objects, computer busy); the app needs an ONNX export and a graphics card timing. In the app: "Click what should go" once per recording, asked again when the camera moves. Not tried: a long recording, leaving the frame, the other shirt. Acceptance: on the 8 Dec recording at 5, 15, 30 and 45 s and the GTA 6 edit at 0:13.6 the chair and the clutter are gone and the hair and shoulders keep a clean edge, in a probe sheet George sees; preview and export match (`gpu_cpu_camera_backdrops_within_tolerance`). | M |

<a id="gen"></a>
## Later: faceless genres (GEN)

George, 9 Dec: styles for kinds of faceless video (documentary, mini-drama, stickman, 3D, AI
video, 3D in a blocky game look), improved over time as the baseline for faceless videos. The
architecture first; the topic of a video is not part of it. Not started: he gives one reference
video of the first genre when this begins.

Faceless had one genre, the checked news explainer, with fixed stages, writing rules and
visuals check. GEN-1 split the genre from the pipeline ([`faceless/genre.rs`](../src-tauri/src/faceless/genre.rs));
the writing rules and visuals check are still the explainer's. The plan:

- **A genre is a preset** (method, rules, choices, default style), with a new `faceless` part.
  Format (long, short) stays on the production, so genres and formats don't multiply.
- **The `faceless` part decides**: story source (checked facts, research, fiction), script kind
  (narrated, or lines by character), voices (one narrator or a cast), shot makers, pace (seconds
  a shot), and which stages run (fiction skips research, a cast adds a cast stage; stage IDs stay).

| Genre | Story | Script | Voices | Shot makers | Pace |
|---|---|---|---|---|---|
| Explainer (today) | news, checked facts | narrated | narrator | graphics, pictures | 5–8 s |
| Documentary | research, facts | narrated | narrator | pictures + depth push, maps, dates | 6–10 s |
| Mini-drama | fiction | lines | cast | AI stills → AI video | 2–4 s |
| Stickman | either | lines or narrated | cast or narrator | stickman rig | 2–4 s |
| 3D / blocky game | either | lines or narrated | cast | three.js scenes | 3–5 s |

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="gen-1"></a>GEN-1 | **Genre part and one script model: what is left.** Built ([Architecture](architecture.md#gen-1-built)): the preset's `faceless` part (story, script kind, voices, shot makers, pace), the stage list from it (fiction skips research, a cast adds the cast stage), scenes with `lines` and `shots`, narration as the narrator's line, fact checks only when the genre researches; the explainer is the first genre. Left: nothing for GEN-1; a genre of one's own is written as a preset (the Faceless tab picks it). | S |
| <a id="gen-2"></a>GEN-2 | **Characters: what is left.** Built ([Architecture](architecture.md#gen-2-built)): `library` `kind: character` (name, voice, look references, one block per shot maker), `faceless` `cast` `characters`, a cast voiced line by line in each speaker's voice, the free draft too (a Kokoro voice per speaker), Settings › Characters with a voice list. Left: a line's `emotion` reaches only a voice that takes instructions (OpenAI gpt-4o-mini-tts), so Eleven v4 Turbo reads it plainly; the makers reading their blocks come with GEN-3. | M |
| <a id="gen-3"></a>GEN-3 | **Shot makers: what is left.** Built ([Architecture](architecture.md#gen-3-built)): the contract (a shot spec in, a timeline clip out), `graphics` and `still` over today's templates, `faceless` `shots`, the visuals check on the genre's pace and makers. Left: `stickman` (an SVG rig in HyperFrames: poses, walk and talk cycles, props; local, free, deterministic), `scene3d` (three.js with CC0 models, KIT-11 with characters), `aivideo` (paid image-to-video from a character's still, price shown first); they refuse as not built until George picks a genre. Acceptance: each maker passes the graphics gate at 16:9 and 9:16; one shot of each in a contact sheet. One maker per genre, as the genres come. | L |
| <a id="gen-4"></a>GEN-4 | **Genres from reference videos.** `video_research` `recipe` drafts a genre (shot types and shares from RES-8, pace, how many voices, music, style) the user accepts, like RES-2 drafts a preset. Acceptance: a recipe from George's reference gives a genre whose test production matches its pace within 20%. | M |
| <a id="gen-5"></a>GEN-5 | **First new genre end to end**, from George's reference. Suggested: stickman (tests cast, lines, shots and a new maker with no paid video). Then documentary (closest to today), then mini-drama and 3D once AI video and 3D scenes are judged good enough for their cost. A blocky game look uses our own low-poly characters and worlds, never a game's own avatars or art. Acceptance: a short in the genre renders; George judges it. | M/L |

## Later: gaming

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="gam-1"></a>GAM-1 | **Gameplay clip formats: what is left.** Built ([Architecture](architecture.md#gam-1-built)): pieces by time, per-clip framing, slow replays, two clips stacked in step, rank and verdict cards on a clip, and Clips tab controls for framing, replay and stacking. Left: a check on a real gameplay recording. | S |
| <a id="gam-2"></a>GAM-2 | **Keep game moments: what is left.** Steps 1 and 2 are built ([Architecture](architecture.md#gam-2-built)): `silence` `protect` with `keepGameMoments` keeps game speech and action (input bursts, game loudness spikes) and cuts only dead time. The Jump cuts panel has the switch and the action sensitivity (13 Dec). Left: (2) a check on a real fullscreen gameplay recording that AeroShoot captures keys and mouse in fullscreen, and tuning of the 4 s minimum and the spike level on it; George, 23 Dec, on car radio and in-game songs: "it should be okay", so nothing changes now and it is no longer a question. (3) screen motion or a short-clip check ([GAM-6](#gam-6)) only for unclear stretches such as car radio vs cutscene. | S |
| <a id="gam-4"></a>GAM-4 | **Gaming captions: what is left.** Built so far ([Architecture](architecture.md#gam-4-built)): camera only while talking, the blurred-screen background, a shortest time on screen, captions kept off the camera, split/join counts on the caption track, caption looks that differ clearly (outline width, word colour, position by layout; 13 Dec). Left: George judges the looks on [the contact sheet](architecture.md#gam-4-built) and picks which a preset or style should wear. | S |
| <a id="gam-6"></a>GAM-6 | **Multimodal payloads for in-app passes (optional).** Built so far ([Architecture](architecture.md#gam-6-built)): game speech, inputs and game loudness in storyboards and `timeline_view`, and `timeline_view` `slice` for agents that hear. Left: send audio or video in `ai/client.rs` if an in-app pass calls Gemini through OpenRouter directly. | S |

## Next: edit for watch time (RET)

George (13 Dec) guessed the agent is never told to edit like a professional editor whose goal
is high view duration. Right for the long video: `mcp/skill/rules.md` frames the agent as running
passes in order and reporting back; the Tutorial and Gaming methods never name the viewer's
watch time; the app's filler prompt says "be conservative". Only the clips/shorts prompt (hook
first, payoff last) and the faceless script reviews (`leave_points`, `hook_score`) aim at it. RET-1 (built 13 Dec, [Architecture](architecture.md#ret-1-built)) now says the goal once in `rules.md` and the two methods. RET-2 (built 13 Dec, [Architecture](architecture.md#ret-2-built)) adds the retention review before export.

## Next: high-energy edits (HYP)

George (13 Dec) likes the dense gaming edits of Caylus and Foltyn: a sound, a snap zoom, a
pop-up word or a shake on every joke, fail or win. He likes doing it as passes, "how editors
work". Analysis: [High-energy edit style](https://claude.ai/artifact/8CpakX5Dcw2Sf7XHDZSBxr).
Build the general style, never their branding or assets. HYP-1 to HYP-6 need nothing from
George; HYP-7 waits for his references and picks. HYP-2 (snap zoom, shake and flash) is built
([Architecture](architecture.md#hyp-2-built)), and HYP-4 pop words
([Architecture](architecture.md#hyp-4-built)); so is HYP-6 (freeze frame with a spotlight and an
arrow, music drop, pitch up, echo and bleep: [Architecture](architecture.md#hyp-6-built)).

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="hyp-1"></a>HYP-1 | **Moment finder pass: what is left.** Built 13 Dec ([Architecture](architecture.md#hyp-1-built)): `moments` finds jokes, fails, wins, shocks and reactions with a strength, from loud lines and phrases, game spikes, sudden quiet, laughter, input bursts and one AI pass; kept per project, cleared by a cut, named in `status`. Left: a check on a real gameplay recording, and tuning of the spike and quiet levels on it. | S |
| <a id="hyp-5"></a>HYP-5 | **High-energy preset and style: what is left.** Built so far: [Architecture](architecture.md#hyp-5-built). Left: its numbers (HYP-7). The headless dogfood of a longer made-up gameplay take (1:32, game sound, transcript) ran 14 Dec ([#158](https://github.com/CreaperLost/Automated-Editor/pull/158)). | S |
| <a id="hyp-7"></a>HYP-7 | **Waits on George (after 20 Dec).** His 2-3 video links per creator measured through RES-2 (cuts, zooms and sound hits a minute; needs a small sound-hit counter) to set HYP-5's numbers; the meme sound and sticker pack (free lookalikes, his own pack, or both); gaming only or tutorials too; the default density. | M |
| <a id="gta-2"></a>GTA-2 | **GTA 6 beta on real gameplay.** Built so far: [Architecture](architecture.md#gta-1-built). The first real edit was made and watched on 23 Dec ([what it showed](#gta6-findings)). Left: the numbers (pace 4 s and 8 s, graphics 3 a minute, sound 12 a minute) and the templates' look checked on another edit; a pixelate reveal (left out of the beta); the soft-edged face-left split; confetti; Greek text in every template checked by eye. | M |

## Deferred work

Order within the table is the suggested order. None supersedes the shorts style or George's next
real edit.

| ID | Work and acceptance boundary | Size |
|---|---|---|
| <a id="loop-1"></a>LOOP-1 | Use accepted/rejected proposals, restored cuts and redone graphics to propose improvements to methods, styles and templates. Built so far: [Architecture](architecture.md#loop-1). Left: across projects, and proposals for style and template changes (their own review step), once George has corrections to learn from. | L |
| <a id="cost-3"></a>COST-3 | Cheaper narrow reviewers, retained only if EVAL-1 quality holds. Built so far: [Architecture](architecture.md#cost-3). Left: rerun the English cases (their transcripts are on George's disk) and EVAL-1. | M |
| <a id="ver-1"></a>VER-1 | Repeat Windows bridge-to-export verification on macOS when macOS work resumes. Built so far: [Architecture](architecture.md#ver-1). Left: needs a real Mac: the windowed app (preview window, Swift playback bridges, audio out), the installed app's socket with a real agent (Claude app, Codex), and a real `.aero` from AeroShoot. | M |
| <a id="ftg-5"></a>FTG-5 | Import external word transcripts only if trivially small; not currently needed. | S |
| <a id="gen-6"></a>GEN-6 | **Generated shots on the user's own footage** (Ben and Jack, 12 Dec videos): relight, a new background, a second camera angle, extending a clip from its last frame, and AI B-roll for a line no real clip can show, through a paid video model on the user's key. Price shown first, one short sample before the rest, each clip as long as the one it replaces, lips kept in sync. Behind GEN-3's `aivideo` contract. Waits for George: faces and lip sync are the same bar that paused re-voicing on 18 Oct. Acceptance: a sample angle change on the 25 Oct take that George keeps, with its cost. | L |
| <a id="dep-2"></a>DEP-2 | Quarterly dependency review, next February 2027 (early round done 28 Nov for open advisories: see [Verification](verification.md#dependency-review)), or sooner for an advisory or measured gain; follow Verification. | S |
| <a id="dep-4"></a>DEP-4 | `ort` 2.0 and parakeet-rs 0.4, when `ort` leaves release candidates (28 Nov: still none; rc.15 is the newest, parakeet-rs is at 0.4.4): one ONNX Runtime environment handed to every model (seven call sites), a CUDA pack matching the newer ONNX Runtime, then the Parakeet, face detection and pack probes. | S-M |

<a id="unscheduled-capabilities"></a>
### Unscheduled capabilities

Promote only when a real job needs them.

| Capability / affected paths | Acceptance and dependency |
|---|---|
| Resume stopped long analysis (`mcp/tools.rs`, job-owning command) | First identify a job expensive to restart; persist inputs/progress safely and prove resume equals a fresh run. Cancellation already exists. |
| Spend report: time and tokens (`spend.rs`) | Paid calls the app makes are already counted per project (`spend.json`, Export page). Left: time spent, the agent's tokens and story discovery. |

Also unscheduled: alternate review timelines, narration fixes, relinking/media bins,
cross-project copying, arbitrary reference-range export, reduced motion, versioned delivery safe
zones, music-beat boards, cuts or graphics on the beat. Do not resurrect dropped scope listed in
[Product](product.md#out-of-scope).

AeroShoot work belongs in the recorder repo: exact segment boundaries (O03, overlap up to one
frame) and removal of the 10 ms system-audio gap at boundaries (O04). The editor tolerates both.

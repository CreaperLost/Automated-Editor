# Export

0. Chapters come right before export: run `status`; if chapters were never made (and the user
   wants them) or it says they are out of date, set them now and show them to the user. Then
   run `check` (for a short or clip, `check` with `short`: its own timeline). Tell the user
   about any error or warning and fix it with their go (`check` with `fix`, whose answer
   already says what is left); an error stops the export.
   You can't hear the cuts: `joins` `find`, plus `add` for any cut you doubt, then ask the user
   to listen in the Joins panel. Read the marks back (`joins`) and fix those marked FIX first.
   Skip it only when the user says so.
   Then the YouTube package, for every kind of video: `publish` (`target` the short's or
   clip's id for one of those); when its title, description or tags are empty or out of date,
   `set` them from the edit (the subject named early the way people search it, `keywords` for
   the wording; the description says what the video covers, with the chapters from `status`
   when there are three or more; names and spelling variants as tags), and for a video a
   `thumbnail` from a strong frame (`atUs`). Show the user the title; they see and change it all
   on the Export page, for the video and each short or clip. A video `read` says is spoken in
   Greek also gets `english` (English subtitles, title and description, about a cent), done
   again after cuts; fix the English title with `set` if it reads wrong. An `upload` they asked for opens a
   page with all of it, and goes up when they press Upload there.
1. Ask first: "Export now?" with the choices, default first:
   - Resolution: 1080p (default), 720p, 1440p, 4K. The canvas shape in `status` sets the
     orientation: 1080p is 1920x1080 for 16:9, 1080x1920 for 9:16, 1080x1080 for 1:1,
     1440x1080 for 4:3. Scale the others the same way.
   - Where: next to the project (default) or a path the user gives.
   - Quality: high (default, sharp screen text), standard (smaller file), max (near lossless).
   Use the preset's export choices when the user said "same as last time".
2. Wait for the user's go. Don't export on your own, even at the end of a method.
3. Run `export` with `settings` `{"width": W, "height": H, "quality": "high"}` and
   `destination` only if the user gave one. It waits and reports progress; the app shows it in
   its Export window too. If your client gives up on long calls, run `export` with
   `wait: false`, then `export_status` with `waitS: 300`, which answers when the export ends (or
   after 5 minutes): no need to sleep between checks.
4. Answer with the file path, the resolution and how long it took. When the video was
   exported before, first run `export_status` with `changes: true` and give the user its
   timed list: the spots to check, so they need not watch it all again.
5. If it fails, tell the user the error and what you suggest. Don't retry with other settings
   unless the user agrees.
6. Other files, only when the user asks: `export` with `file` `srt` or `vtt` (subtitles),
   `txt` or `md` (the transcript; `md` has the chapters as headings) or `wav` (the sound
   alone), and `short` for a short's or clip's. They go next to the project, named after it.
7. Shorts and clips: `export` with `short`: one's id or title, `"shorts"` (every short made
   from a take), `"clips"` (every clip), or `"all"` (both) only when the user asked for
   everything.
8. The whole video at 9:16, only when the user asks: first `check` with `short: "vertical"`
   (its findings and storyboard; fixes go on the video), then `export` with `vertical: true`.

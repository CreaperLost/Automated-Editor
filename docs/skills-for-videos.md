# Skills for videos

Links from the open Brave tabs on 7 Dec 2026. YouTube tabs and the local watch-later page are left out.

## Articles and notes

- [How To Make VIRAL Faceless Shorts Using Claude Code](https://higgsfield.ai/@adilinthewildtempo/blogs/how-to-make-viral-faceless-shorts-using-claude-code?utm_source=yt&utm_medium=video&utm_category=yt&utm_campaign=faceless-shorts&utm_creator=higgsfieldai%D0%B0&utm_content_type=de&utm_post=IYvYnx&invite_code=faceless-shorts-higgsfieldai-IYvYnx)
- [Markdown file (no title)](https://d2ol7oe51mr4n9.cloudfront.net/user_3DiY2MbHSIvzM3FG2DOgC6Cf2MM/04bf7a4d-3474-48b6-b26c-cb2f3d5fe8c3.md)
- [Prompt (Google Doc)](https://docs.google.com/document/d/1Gbi1Gl9hmdGh8errI6gtPsXGZ2epFh1eXoYXkqMPT9A/edit?tab=t.0)

## GitHub

- [bradautomates/claude-video](https://github.com/bradautomates/claude-video): lets Claude watch a video (download, frames, transcript).
- [JuneYaooo/rea-video](https://github.com/JuneYaooo/rea-video): reverse-engineer a video shot by shot, VIDEO.md format.
- [CloudAI-X/threejs-skills](https://github.com/CloudAI-X/threejs-skills)
- [AustinZ21/cinematic-skills](https://github.com/AustinZ21/cinematic-skills): camera language, shot planning, still-to-film.
- [anthropics/skills: webapp-testing](https://github.com/anthropics/skills/tree/main/skills/webapp-testing)

## Free skills (Google Drive)

- [Canvas](https://drive.google.com/drive/u/3/folders/13tdmSIloNlbH0sePaLch3-Tpuju-vTow)
- [Skylight](https://drive.google.com/drive/folders/1eoeFQKOTJ8IDDCpgtKWhz9ExG622jLaZ)
- [AI Short Drama Autopilot](https://drive.google.com/drive/folders/1FOPljXnhjRbP9KLHIsB_Jg9dR2u1TPMV)
- [Niche Machine (7 GTA 6 Shorts niches)](https://drive.google.com/drive/folders/13VopG42FjNnApJqq-__tTkz6FVCu7nW2)
- [Roblox Shorts v2](https://drive.google.com/drive/folders/1rs2HajtR4vlyQrRBDPg618hIwG_ii440)
- [Graphite](https://drive.google.com/drive/folders/1Lfw6qp4o_5OPyPNaMPFOGs_vMliMt7_p)
- [Eyeshine](https://drive.google.com/drive/folders/1Ly_KYaTGmZFG3qeQMVGQ7rgygL0XQOZn)
- [Lightbox](https://drive.google.com/drive/folders/186LqoI9tNJJ9-a-HdmOtJtbrGLT4Er6i)
- [Eclipse](https://drive.google.com/drive/folders/1uLZoJ6ol_dd-0Cg_ffT2F5SJxo0Ne93D)
- [3 Free Skills: Roblox, Arcade, Motion Graphics V3](https://drive.google.com/drive/folders/1poWNKgtWD6k3dOEwuwUMcaPsnLSk6Jnt)
- [Faceless Videos Skill v2 (5 styles)](https://drive.google.com/drive/folders/1xQ3pafb6-C-L970X7UKEWulQkQe_ZTsi)

## What each one is (read 7 Dec)

The Drive skills are zips. They were not downloaded. What is below comes from each folder's
install prompt, README or PDF. Niche Machine was also shared unzipped, so its SKILL.md was read.

| Link | What it is |
|---|---|
| Higgsfield article + `.md` | "Code Video Pipeline V2": a skill for narrated 9:16 faceless shorts in three looks (2D stick figures in a 3D world, 8-bit, full 3D). Steps: brief → fact-checked script (hook, build, payoff) → voice first, timing measured from the audio → shot list (start/end, narration, subject, camera, transition, sound) → seeded, time-based renders: one still, then a short moving test, then the full film → captions on the words, music about 16 LU under the voice → check the real MP4 (length, size, fps, black frames, clipping, captions over content, whether the ending answers the hook). The comments say the 3D results fall short of the demo. |
| Google Doc "Prompt" | One paragraph: study a reference video frame by frame and write a detailed prompt to copy its style in 3D code. |
| bradautomates/claude-video | `/watch`: yt-dlp, the site's captions first, then frames (keyframes or scene changes, capped at 50/100 frames, uniform at most 2 fps), dedup on 16×16 thumbnails, 512 px frames (1024 for text on screen), focus windows (`--start/--end`), and "cue frames" at times taken from the transcript. Optional Gemini path that sends the whole video to one model. Treats text in the video as data, not instructions. |
| JuneYaooo/rea-video | Takes a video apart shot by shot. Cuts: HSV histogram + pixel difference with a local adaptive threshold. Dissolves: are the middle frames a blend of the two ends? Pans/zooms on stills: LK optical flow fitted to a similarity transform with RANSAC. Rendered vs filmed: flat 8×8 blocks, colour count, straight edges, noise. Audio: HPSS, BPM, key. Output is VIDEO.md in layers: a card (~few hundred tokens), a body with a map of files and their token sizes, a one-line-per-shot timeline (~4k), then per-shot files. It also writes rhythm.md: cuts a minute, shot lengths and a change curve. |
| CloudAI-X/threejs-skills | 13 three.js r186 skills (fundamentals, materials, post-processing, performance…), each with a "Common mistakes" list. Nothing on rendering to video. |
| AustinZ21/cinematic-skills | `shot-director`: 22 camera moves; 9 pairs that are easy to confuse (zoom vs dolly, pan vs truck…); six layers per shot; a shot list table; rules: one main move per shot with a start, end and speed; static when unsure; 9:16 favours tilts and depth over pans. `still-to-film`: still → 4× upscale + Depth Anything V2 depth map → WebGL depth-parallax camera inside HyperFrames, cut to a beat grid, then a flash check, loudness check and contact sheet. |
| anthropics webapp-testing | Playwright from Python, `with_server.py` to start the dev server, look first (screenshot/DOM after networkidle), then act. |
| Canvas | Edits your own recording (16:9 or 9:16) into a paper/blue "painted cut-out" style with HyperFrames, GSAP, local speech model and a sound kit. Renders a 10 s preview and a contact sheet at install. |
| Skylight | Podcast → premium 9:16 clip: thin captions with one bold word, white animations, B-roll with arrows, objects floating in a sky. HyperFrames + yt-dlp. |
| Graphite | Talking head → white captions with one red glowing word, and a grey graph-paper card with a turning 3D object every couple of seconds. 9:16 and 16:9, "cut my mistakes". |
| Lightbox | Talking head → vertical short: the person cut out in their real colour, two-word captions, huge words and their own clips *behind the head*, a white circle that opens light-grey scenes with one object acting on the words. Person cut-out model. |
| Eclipse | Same idea in black, white and red posters: big shapes behind the head, every other phrase its own poster, ends on a red eclipse. Works from a video, a voice note or just a topic. |
| Eyeshine | Faceless horror in Blender: foggy forest, silhouettes, two glowing eyes. Hours per minute of render. |
| AI Short Drama Autopilot | Writes episodes and makes them through the Higgsfield MCP (paid AI video). |
| Niche Machine | Gaming shorts from your own gameplay in 7 formats: commentary (free Kokoro voice, a moving stretch picked by itself, pictures popping in from Wikimedia), comparison (two clips stacked, lined up on the same moment), stunts (attempts split at restarts, fails first, landing with a 0.5× replay), myths (question, try, BUSTED/CONFIRMED), moments, rankings (5 to 1), skits (shot list, you film). Every clip has `focus`, `focus_y` and `zoom` to keep a facecam, chat or burned-in game subtitles out of 9:16. Never picks CC BY-SA pictures for a monetised short. Each short comes with a cover, a post text and its own check. |
| Roblox Shorts v2 | Code-built blocky 3D town, Kokoro voice, music and effects made in code. "Checks a preview of every step" so characters don't sink into the ground. |
| 3 Free Skills (Arcade, Motion Graphics V3, Roblox) | Arcade: a 30 s story as an 8-bit game (health bar = progress, coin counter, photos scanned into pixels). Motion Graphics V3: real people cut out rising from cards with their name behind their head, real pages with a highlighter on the exact words, each word landing as it is said; motion "measured with a motion tool" from 4 reference reels. |
| Faceless Videos Skill v2 | 5 faceless styles, all local and $0 (Kokoro voice, Whisper timings, code renders): Lamplit Ink, Red Ghost, Sunlit 3D explainer, Stickman, Clay Atlas (you make ~12 stills from prompts Claude writes; a 3D depth camera adds the motion). |

## What AeroEdits takes from them

The ideas are in the [Roadmap](ROADMAP.md): STY-2 candidate references, LAY-5, RES-3,
RES-4, RES-5, FCL-11, FCL-12, FCL-13, GFX-10, QUAL-8 and GAM-1. Left out on purpose:
Niche Machine's moments scan (a gaming highlight finder, turned down), a whole-video model pass
with sound (turned down), paid AI video (Higgsfield, Drama Autopilot), Blender renders
(Eyeshine) and Playwright testing (we already screenshot the UI).

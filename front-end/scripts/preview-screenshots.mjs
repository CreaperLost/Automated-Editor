// Screenshots of the preview build (`npm run build:preview`, mocked backend) at phone and
// desktop widths: Home and its New video menu (STU-2), one channel picked and Settings' Channels page (STU-9) with a channel's names list (NAM-1), Edit with no video open, Ideas and its five tabs (TRK-5, STU-7), Live with a planned and a finished stream (STU-11), the Record page (ready, its 10-second check and what it found (TRY-1), its settings, recording, an old recorder), Thumbnails (no video, its pictures, a style to copy, refining one, grabbing one, a channel's videos to pick, the gallery), the Faceless page and its genre picker, the editor with the canned project, its Preset menu, Settings' Presets page and a
// built-in and a saved preset's edit page (with its newer built-in), the removed presets and styles, the General, Accounts, AI agents and Shortcuts pages, the Styles page and one style's page, the Characters page, one character's page and its voice list, the timeline's right-click menu (clip, range, gap, graphic, caption, layout), Zoom, the Notes list, a circled note and one being written (NOTE-1),
// Jump cuts, the other dock panels and Inspector pages (UI-13), an agent at work (AGT-6: a running call, a stalled one, its plan, the top bar's pill, a rewritten graphic), the Shorts workspace, the Clips tab's tools (GAM-1), the Graphics and Images pages of Media and the Export page in both steps, for one video and for three, and its list of
// changes since the last export.
//
//   node scripts/preview-screenshots.mjs [out-dir=preview-screenshots] [build-dir=dist-preview]
//
// Needs Playwright with Chromium (`npm i --no-save playwright && npx playwright install chromium`).
// Fails when the page throws or the mocked backend is asked something it has no answer for,
// so a new command shows up here before it shows up as a blank panel.
import { createServer } from "node:http";
import { readFile, mkdir } from "node:fs/promises";
import { extname, join, resolve } from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const out = resolve(process.argv[2] ?? "preview-screenshots");
const root = resolve(process.argv[3] ?? "dist-preview");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml",
  ".png": "image/png", ".jpg": "image/jpeg", ".woff2": "font/woff2", ".json": "application/json" };

const server = createServer(async (req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = join(root, path === "/" ? "index.html" : path);
  try {
    const body = await readFile(file);
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const url = `http://127.0.0.1:${server.address().port}/`;
await mkdir(out, { recursive: true });

const sizes = [
  { name: "phone", viewport: { width: 390, height: 844 } },
  // The smallest the app's window goes.
  { name: "small", viewport: { width: 960, height: 640 } },
  { name: "desktop", viewport: { width: 1440, height: 900 } },
  { name: "large", viewport: { width: 1920, height: 1080 } },
];
const problems = [];
const browser = await chromium.launch();
try {
  // The sizes side by side: each in a window of its own.
  await Promise.all(sizes.map(async ({ name, viewport }) => {
    const page = await browser.newPage({ viewport, deviceScaleFactor: 2 });
    page.on("pageerror", (e) => problems.push(`${name}: page error: ${e.message}`));
    page.on("console", (m) => {
      const text = m.text();
      if (text.startsWith("[mock]") || m.type() === "error") problems.push(`${name}: ${text}`);
    });
    const shot = async (step) => {
      await page.waitForTimeout(600);
      const file = join(out, `${name}-${step}.png`);
      await page.screenshot({ path: file });
      console.log(file);
    };
    try {
    await page.goto(url);
    // Home (STU-2): every video with its stage and next step, then the ways to start one.
    const sections = page.getByRole("navigation", { name: "Sections" });
    const smoke = page.getByRole("button", { name: "Open Smoke" });
    await smoke.waitFor();
    await shot("1-home");
    // FIND-1: one search over every video and recording.
    await page.getByRole("searchbox", { name: "Search every video and recording" }).fill("settings");
    await page.getByRole("list", { name: "Found" }).waitFor();
    await shot("1-home-find");
    await page.getByRole("searchbox", { name: "Search every video and recording" }).fill("");
    await page.getByRole("button", { name: "New video" }).click();
    await shot("1-home-new-video");
    await page.keyboard.press("Escape");
    // Channels (STU-9): The Aero picked shows only its own videos, and a new video starts with its look.
    const channelMenu = name === "phone" ? page.getByRole("button", { name: "All channels", exact: true }) : page.getByRole("button", { name: /^Channel: all channels/ });
    await channelMenu.click();
    await page.getByRole("menuitemcheckbox", { name: /^The Aero/ }).click();
    await page.getByRole("button", { name: "Open Smoke" }).waitFor({ state: "detached" });
    await shot("1-home-channel");
    await page.getByRole("button", { name: "New video" }).click();
    await shot("1-home-channel-new-video");
    await page.keyboard.press("Escape");
    await (name === "phone" ? page.getByRole("button", { name: "The Aero", exact: true }) : page.getByRole("button", { name: /^Channel: The Aero/ })).click();
    await shot("1-channel-menu");
    await page.getByRole("menuitemcheckbox", { name: /^All channels/ }).click();
    await smoke.waitFor();
    // Record (STU-4, STU-5) with no video open, and with a recorder too old to be driven.
    await sections.getByRole("button", { name: "Record" }).click();
    await page.getByRole("button", { name: "Start recording" }).waitFor();
    await shot("1-record");
    // The 10-second check (TRY-1): counting down, then what it found.
    await page.getByRole("button", { name: "10-second check" }).click();
    await page.getByRole("status", { name: "10-second check" }).waitFor();
    await shot("1-record-check");
    await page.getByRole("region", { name: "What the check found" }).waitFor({ timeout: 15000 });
    await page.waitForTimeout(600);
    await shot("1-record-check-found");
    await page.getByRole("region", { name: "What the check found" }).getByRole("button", { name: "Close" }).click();
    await sections.getByRole("button", { name: "Home" }).click();
    await page.evaluate(() => window.__mock.recorder("old"));
    await sections.getByRole("button", { name: "Record" }).click();
    await page.getByRole("button", { name: "Open recorder" }).waitFor();
    await shot("1-record-old");
    await page.evaluate(() => window.__mock.recorder("ready"));
    // Ideas (TRK-5): five kept ideas, the videos table, format cards and the channels.
    await sections.getByRole("button", { name: "Ideas" }).click();
    await page.getByRole("button", { name: "Make it" }).first().waitFor();
    await shot("1-ideas");
    for (const tab of ["Yours", "Videos", "Formats", "Channels"]) {
      await page.getByRole("tab", { name: tab }).click();
      await shot(`1-ideas-${tab.toLowerCase()}`);
    }
    // A starter niche (TRK-7): Stickman stories, whose ideas become faceless videos.
    await page.getByRole("combobox", { name: "Niche" }).selectOption("add:stickman");
    await page.getByText("Stickman stories: 12 channels followed").waitFor();
    await page.getByRole("tab", { name: "Formats" }).click();
    await shot("1-ideas-stickman-formats");
    await page.getByRole("combobox", { name: "Niche" }).selectOption("gta6");
    await page.getByRole("tab", { name: /^Ideas/ }).click();
    await page.getByRole("button", { name: "Make it" }).first().waitFor();
    // Live (STU-11): a planned stream's run list, then a finished one ready for its best moments.
    await sections.getByRole("button", { name: "Live" }).click();
    await page.getByRole("button", { name: "Save the plan" }).or(page.getByRole("button", { name: "Saved" })).waitFor();
    await shot("1-live");
    await page.getByRole("navigation", { name: "Streams" }).getByRole("button", { name: /Sunday GTA 6 stream/ }).click();
    await page.getByRole("button", { name: "Find the best moments" }).waitFor();
    await shot("1-live-streamed");
    await page.getByRole("button", { name: "Plan a stream" }).click();
    await shot("1-live-new");
    await page.getByRole("button", { name: "Cancel" }).click();
    await sections.getByRole("button", { name: "Thumbnails" }).click();
    await page.getByRole("button", { name: "Pick a video" }).waitFor();
    await shot("1-thumbnails-no-video");
    await sections.getByRole("button", { name: "Publish" }).click();
    await page.getByText(/^No video is open\. Open one on Home/).waitFor();
    await shot("1-publish-no-video");
    await sections.getByRole("button", { name: "Edit" }).click();
    await page.getByText("No video is open").waitFor();
    await shot("1-edit-no-video");
    await page.getByRole("button", { name: "New video" }).click();
    // The Faceless tab (GEN-1): short videos, the explainer genre, then a genre of the user's.
    await page.getByRole("menuitem", { name: /Faceless video/ }).click();
    await page.getByRole("radiogroup", { name: "Format" }).getByRole("radio", { name: /Short/ }).click();
    await page.getByText("Researchers hijacked Copilot").waitFor();
    await shot("1-faceless");
    await page.getByRole("combobox", { name: "Genre" }).selectOption("Bedtime stories");
    await shot("1-faceless-genre");
    // A built-in stickman genre (GEN-5): only the short one is offered for a short.
    await page.getByRole("combobox", { name: "Genre" }).selectOption("Stickman short");
    await shot("1-faceless-stickman");
    await page.getByRole("button", { name: "Back" }).click();
    await smoke.waitFor();
    // A new project asks for its resolution and frame rate until they are confirmed (FPS-1).
    await page.evaluate(() => window.__mock.askFormat(true));
    await smoke.click();
    await page.getByRole("button", { name: /export/i }).first().waitFor({ timeout: 15000 });
    await shot("2-editor-format");
    await page.getByRole("button", { name: "Confirm", exact: true }).click();
    await page.getByText("You recorded at").waitFor({ state: "detached", timeout: 5000 });
    await shot("2-editor");
    // Home over the open video, which is as it was on the way back.
    await sections.getByRole("button", { name: "Home" }).click();
    await page.getByText("Open now").waitFor();
    await shot("2-home-video-open");
    // Publish (STU-3): the video and its shorts with where each stands, the posts so far, and the
    // same Upload step as the Export page; then a clip, with TikTok and Instagram beside YouTube.
    await sections.getByRole("button", { name: "Publish" }).click();
    await page.getByRole("region", { name: "Posts so far" }).waitFor();
    await shot("2-publish");
    // English for a Greek video (SUB-1): the part before, then after making the subtitles.
    const english = page.getByRole("group", { name: "English version" }).or(page.locator("[aria-label='English version']"));
    await english.scrollIntoViewIfNeeded();
    await shot("2-publish-english-before");
    await english.getByRole("button", { name: "Make English subtitles" }).click();
    await english.getByText(/^214 lines translated/).waitFor();
    await english.scrollIntoViewIfNeeded();
    await shot("2-publish-english");
    // Uploaded: the English title waits on Zernio's job, and Refresh says when it is on YouTube.
    const goUp = page.getByRole("button", { name: /^Upload to The Aero, private/ });
    if (await goUp.isEnabled()) {
      await goUp.click();
      const sent = page.getByText(/English title: Zernio is adding it/).first();
      await sent.waitFor();
      await sent.scrollIntoViewIfNeeded();
      await shot("2-publish-english-uploading");
      await page.getByRole("button", { name: "Read the status again" }).first().click();
      await page.getByText("· English title: on YouTube").first().waitFor();
      await shot("2-publish-english-on-youtube");
    } else problems.push("2-publish-english-uploading: the upload button is off");
    await page.getByRole("navigation", { name: "Videos to publish" }).getByRole("button", { name: /^Stunt attempts \d/ }).click();
    await page.getByRole("group", { name: "Where it goes" }).getByRole("checkbox", { name: "Send to TikTok" }).waitFor();
    await shot("2-publish-clip");
    // Thumbnails (PUB-3): the video's pictures, one chosen, then a style to copy picked.
    await sections.getByRole("button", { name: "Thumbnails" }).click();
    await page.getByRole("button", { name: "Look at thumbnail 2" }).click();
    await shot("2-thumbnails");
    await page.getByRole("button", { name: "Use this one" }).click();
    await page.getByText("This is the video's thumbnail now.").waitFor();
    await page.getByRole("button", { name: "Add a person or thing" }).click();
    await page.getByRole("button", { name: "Use My face, smiling" }).click();
    await page.getByRole("button", { name: "Done" }).click();
    await page.getByRole("button", { name: "Add a thumbnail you like" }).click();
    await page.getByRole("button", { name: "Use Big yellow words" }).click();
    await shot("2-thumbnails-style");
    await page.getByRole("button", { name: "Done" }).click();
    // The layout sketch: the picture and the words placed, and a line drawn.
    await page.getByRole("button", { name: "Sketch the layout" }).click();
    await page.getByRole("button", { name: "@1 My face, smiling" }).click();
    await page.getByRole("button", { name: "Words", exact: true }).click();
    await page.getByRole("radio", { name: "Draw" }).click();
    const paper = await page.getByRole("application").boundingBox();
    await page.mouse.move(paper.x + paper.width * 0.1, paper.y + paper.height * 0.8);
    await page.mouse.down();
    await page.mouse.move(paper.x + paper.width * 0.5, paper.y + paper.height * 0.7, { steps: 5 });
    await page.mouse.up();
    await shot("2-thumbnails-sketch");
    await page.getByRole("button", { name: "Done" }).click();
    await page.getByRole("button", { name: "Improve", exact: true }).first().click();
    await page.getByRole("button", { name: "Put mine back" }).waitFor();
    await shot("2-thumbnails-improved");
    // Refine one, grab one from a link, and the gallery with one picture large.
    await page.getByRole("button", { name: "Refine", exact: true }).click();
    await page.getByRole("button", { name: "Bigger words" }).click();
    await page.getByRole("button", { name: /^Refine, about/ }).click();
    await page.getByRole("button", { name: "Look at change 1" }).waitFor();
    await shot("2-thumbnails-refine");
    const parts = page.getByRole("tablist", { name: "Parts of the thumbnail studio" });
    await parts.getByRole("tab", { name: "Character" }).click();
    await page.getByRole("button", { name: "Add pictures, several at once" }).click();
    await page.getByLabel("Name", { exact: true }).fill("Mara");
    await shot("2-thumbnails-character");
    await page.getByRole("button", { name: /^Make the sheet/ }).click();
    await page.getByText("Mara, character sheet").first().waitFor();
    await shot("2-thumbnails-character-sheet");
    await parts.getByRole("tab", { name: "Grab" }).click();
    await page.getByLabel("YouTube links").fill("https://youtu.be/dQw4w9WgXcQ");
    await page.getByRole("button", { name: "Grab", exact: true }).click();
    await page.getByRole("list", { name: "Grabbed thumbnails" }).waitFor();
    await shot("2-thumbnails-grab");
    // A channel's link: its latest videos to pick from, two picked, then kept.
    await page.getByLabel("YouTube links").fill("https://www.youtube.com/@samplechannel");
    await page.getByRole("button", { name: "Grab", exact: true }).click();
    const videos = page.getByRole("list", { name: "The channel's videos" });
    await videos.waitFor();
    await videos.getByRole("button", { name: /^Pick I drove/ }).click();
    await videos.getByRole("button", { name: /^Pick 100 days/ }).click();
    await shot("2-thumbnails-channel");
    await page.getByRole("button", { name: "Keep 2 in the gallery" }).click();
    await videos.getByRole("button", { name: /100 days in the desert, kept/ }).waitFor();
    await shot("2-thumbnails-channel-kept");
    await parts.getByRole("tab", { name: "Gallery" }).click();
    await shot("2-thumbnails-gallery");
    await page.getByRole("button", { name: /^Look at Sample Channel: I drove/ }).first().click();
    await shot("2-thumbnails-gallery-large");
    await page.keyboard.press("Escape");
    await parts.getByRole("tab", { name: "Make" }).click();
    // An idea made into a video (STU-6): the Record page shows its record list as a checklist.
    await sections.getByRole("button", { name: "Ideas" }).click();
    await page.getByRole("button", { name: "Make it" }).first().click();
    const toRecord = page.getByRole("region", { name: "To record" });
    await toRecord.getByRole("checkbox").first().click();
    await toRecord.getByText("1 of 3 done").waitFor();
    await shot("2-record-idea");
    // Record for the open video: gaming with its settings, then a recording that shows in Edit too.
    await sections.getByRole("button", { name: "Record" }).click();
    await page.getByRole("radio", { name: /^Gaming/ }).click();
    await page.getByRole("region", { name: "New recording" }).getByRole("button", { name: /^More settings/ }).click();
    await shot("2-record");
    await page.getByRole("button", { name: "Start recording" }).click();
    await page.getByRole("button", { name: "End recording" }).waitFor();
    await shot("2-record-recording");
    await sections.getByRole("button", { name: "Edit" }).click();
    await page.getByText("Open now").waitFor({ state: "detached" });
    await shot("2-editor-recording");
    await page.evaluate(() => window.__mock.recorder("ready"));
    // The Preset menu (UI-14): every name whole, long hints on their own line.
    const preset = page.getByTitle("What the app and the agent do for this kind of video").first();
    if (await preset.isVisible()) {
      await preset.click();
      await shot("2-preset-menu");
      await page.keyboard.press("Escape");
    }
    // Settings (UI-15): its Presets page, then the agent's tools with their names.
    await page.getByRole("button", { name: "File", exact: true }).click();
    await page.getByRole("menuitem", { name: /^Settings/ }).click();
    await page.getByRole("tab", { name: "Presets" }).click();
    await page.getByRole("list", { name: "Whole videos" }).waitFor();
    await shot("2-settings-presets");
    // Removed presets wait to be brought back (ORG-2).
    await page.getByText("Removed presets").click();
    await page.getByRole("list", { name: "Removed presets" }).scrollIntoViewIfNeeded();
    await shot("2-presets-removed");
    await page.getByText("Removed presets").click();
    await page.getByText("What the agent can do").scrollIntoViewIfNeeded();
    await page.getByText("What the agent can do").locator("xpath=ancestor::section[1]").locator("details summary").first().click();
    await page.getByRole("switch", { name: "Show tool names" }).click();
    await shot("2-settings-tools");
    // A preset's edit page (UI-16): a built-in read with its chips, then a saved one being edited.
    await page.getByRole("list", { name: "Whole videos" }).getByRole("button", { name: /^Tutorial/ }).click();
    await page.getByRole("form", { name: "Tutorial preset" }).waitFor();
    await page.getByText("1. Project (automatic)").scrollIntoViewIfNeeded();
    await shot("2-preset-builtin");
    await page.getByRole("button", { name: "All presets" }).click();
    // A saved preset whose built-in changed since it was copied (ORG-2): what is new, and what changed in both.
    await page.getByRole("list", { name: "Your presets" }).getByRole("button", { name: /^Bedtime stories/ }).click();
    await page.getByRole("region", { name: "Faceless short is newer" }).waitFor();
    await page.getByRole("heading", { name: "Bedtime stories", exact: true }).scrollIntoViewIfNeeded();
    await shot("2-preset-newer");
    await page.getByRole("button", { name: "All presets" }).click();
    await page.getByRole("list", { name: "Your presets" }).getByRole("button", { name: /^Gaming/ }).click();
    await page.getByRole("radio", { name: "Edit" }).click();
    await page.getByRole("textbox", { name: "Rules" }).fill("- Never cut a round's end.\n- Keep the game's sound.");
    await shot("2-preset-saved-edit");
    // The limits the app keeps for the agent (AUTO-4).
    await page.getByRole("spinbutton", { name: "A sticker at most every (seconds)" }).fill("10");
    await page.getByRole("spinbutton", { name: "Snap zooms and camera punches (a minute)" }).fill("6");
    await page.getByText("Limits for your agent").scrollIntoViewIfNeeded();
    await shot("2-preset-limits");
    await page.getByRole("button", { name: "Take back" }).click();
    await page.getByRole("button", { name: "All presets" }).click();
    // Which graphics a kind of video uses, and when (KIT-15): read, then edited.
    await page.getByRole("list", { name: "Whole videos" }).getByRole("button", { name: /^GTA 6/ }).click();
    await page.getByRole("region", { name: "Graphics" }).scrollIntoViewIfNeeded();
    await shot("2-preset-graphics");
    await page.getByRole("radio", { name: "Edit" }).click();
    await page.getByRole("list", { name: "Graphics it uses" }).scrollIntoViewIfNeeded();
    await shot("2-preset-graphics-edit");
    await page.getByRole("button", { name: "All presets" }).click();
    // The other Settings pages (UI-15): General, Accounts, AI agents, Shortcuts.
    // Channels (STU-9): both, then one channel's page.
    await page.getByRole("tablist", { name: "Settings pages" }).getByRole("tab", { name: "Channels" }).click();
    await page.getByRole("list", { name: "Your channels" }).waitFor();
    await shot("2-settings-channels");
    await page.getByRole("list", { name: "Your channels" }).getByRole("button", { name: /^The Aero/ }).click();
    await page.getByRole("region", { name: "The Aero channel" }).waitFor();
    await shot("2-settings-channel");
    // NAM-1: its names list and two names waiting for a yes.
    await page.getByRole("list", { name: "Names to check" }).scrollIntoViewIfNeeded();
    await shot("2-settings-channel-names");
    await page.getByRole("button", { name: "All channels", exact: true }).click();
    for (const [tab, step] of [["General", "2-settings-general"], ["Accounts", "2-settings-accounts"],
      ["AI agents", "2-settings-agents"], ["Shortcuts", "2-settings-shortcuts"]]) {
      await page.getByRole("tablist", { name: "Settings pages" }).getByRole("tab", { name: tab }).click();
      await page.getByRole("tabpanel", { name: tab }).waitFor();
      await shot(step);
    }
    // Styles (UI-17): every style as a card (the built-ins drawn), then one style's page with its parts.
    await page.getByRole("tab", { name: "Styles" }).click();
    await page.getByRole("list", { name: "Built-in styles" }).waitFor();
    await shot("2-settings-styles");
    await page.getByText("Removed styles").click();
    await page.getByRole("list", { name: "Removed styles" }).scrollIntoViewIfNeeded();
    await shot("2-styles-removed");
    await page.getByText("Removed styles").click();
    await page.getByRole("list", { name: "Your styles" }).getByRole("button", { name: "Gaming neon" }).click();
    await page.getByRole("region", { name: "Gaming neon style" }).waitFor();
    await shot("2-style-page");
    // A built-in's page with its chapter title, card and caption as drawn.
    await page.getByRole("button", { name: "All styles" }).click();
    await page.getByRole("list", { name: "Built-in styles" }).getByRole("button", { name: "App", exact: true }).click();
    await page.getByRole("list", { name: "App as drawn" }).waitFor();
    await shot("2-style-page-drawn");
    // A part's play button (UI-17): the caption plays in place of the stills.
    await page.getByRole("region", { name: "Captions" }).getByRole("button", { name: "Play the captions" }).click();
    await page.getByRole("list", { name: "App playing" }).waitFor();
    await shot("2-style-page-playing");
    // Suggestions (LOOP-1): changes learned across videos, each with Accept and Skip; then one
    // accepted, with the decided list open.
    await page.getByRole("tablist", { name: "Settings pages" }).getByRole("tab", { name: "Suggestions" }).click();
    await page.getByRole("list", { name: "Waiting suggestions" }).waitFor();
    await shot("2-settings-suggestions");
    await page.getByRole("list", { name: "Waiting suggestions" }).getByRole("button", { name: "Accept" }).first().click();
    await page.getByText("Decided", { exact: true }).click();
    await page.getByRole("list", { name: "Decided suggestions" }).scrollIntoViewIfNeeded();
    await shot("2-suggestions-decided");
    // Characters (GEN-2): the cast with their first look pictures, then one character's page.
    await page.getByRole("tablist", { name: "Settings pages" }).getByRole("tab", { name: "Characters" }).click();
    await page.getByRole("list", { name: "Your characters" }).waitFor();
    await shot("2-settings-characters");
    await page.getByRole("list", { name: "Your characters" }).getByRole("button", { name: /^Mara/ }).click();
    await page.getByRole("list", { name: "Look pictures" }).getByRole("img").first().waitFor();
    await shot("2-character-page");
    // The voice list (GEN-2): every voice to pick, by provider; typing filters it.
    await page.getByRole("button", { name: "Voices to pick from" }).click();
    await page.getByRole("listbox", { name: "Voices" }).waitFor();
    await shot("2-character-voices");
    await page.getByRole("textbox", { name: "Voice" }).fill("british");
    await shot("2-character-voices-filtered");
    await page.getByRole("button", { name: "All characters" }).click();
    await page.keyboard.press("Escape");
    // The bar under the preview (UI-20): the effects and the quality behind a button each.
    for (const [button, step] of [[/^Screen effects/, "2-bar-effects"], [/^Preview quality/, "2-bar-quality"], [/^Playback speed/, "2-bar-speed"]]) {
      await page.getByRole("button", { name: button }).click();
      await shot(step);
      await page.keyboard.press("Escape");
    }
    // The timeline's right-click menu (UI-18) on a clip, then on a range (Shift+drag on the ruler).
    // Scrolled into view first: Playwright's own scroll would land after the menu opens and close it.
    const rightClick = async (target) => {
      await target.scrollIntoViewIfNeeded();
      await page.waitForTimeout(300);
      await target.click({ button: "right" });
      await page.getByRole("menu").waitFor();
    };
    const clip = page.locator('[data-track-row="track:t1"] [data-clip]').first();
    if (await clip.isVisible()) {
      await rightClick(clip);
      await page.getByRole("menu").waitFor();
      await shot("2-timeline-menu-clip");
      await page.keyboard.press("Escape");
      const box = await clip.boundingBox();
      await page.keyboard.down("Shift");
      await page.mouse.move(box.x + 4, box.y - 30);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2, box.y - 30, { steps: 5 });
      await page.mouse.up();
      await page.keyboard.up("Shift");
      // In the gap above the clip: the top of the lanes can be scrolled under the ruler (UI-21).
      const row = await clip.boundingBox();
      await page.mouse.click(row.x + 10, row.y - 3, { button: "right" });
      await page.getByRole("menu", { name: "Range" }).waitFor();
      await shot("2-timeline-menu-range");
      await page.keyboard.press("Escape");
      // Empty time: with the recording's clips gone, the gap before the graphic can be closed.
      if (name !== "phone") {
        await rightClick(clip);
        await page.getByRole("menuitem", { name: /^Delete/ }).click();
        await clip.waitFor({ state: "detached" });
        const lane = await page.locator('[data-track-row="track:t1"]').first().boundingBox();
        await page.mouse.click(lane.x + 20, lane.y + lane.height / 2, { button: "right" });
        await page.getByRole("menuitem", { name: /^Close this gap/ }).waitFor();
        await shot("2-timeline-menu-gap");
        await page.getByRole("menuitem", { name: /^Close this gap/ }).click();
        await clip.waitFor();
      }
    }
    // A clip's own colour (GRD-1), under the clip's More settings.
    if (name !== "phone" && await clip.isVisible()) {
      await clip.click();
      const own = page.getByText("Own colour for this clip");
      if (!(await own.isVisible())) await page.getByRole("button", { name: "More settings" }).first().click();
      await own.click();
      await page.getByRole("button", { name: "Auto", exact: true }).click();
      await page.getByText("Set from this clip's picture.").scrollIntoViewIfNeeded();
      await shot("2-clip-colour");
    }
    // On a graphic clip: its menu starts with "New version of the graphic".
    const graphic = page.locator('[data-track-row="track:g1"] [data-clip]').first();
    await rightClick(graphic);
    await shot("2-timeline-menu-graphic");
    await page.keyboard.press("Escape");
    // The same menu on a caption and on a layout section (folded lanes open on hover).
    for (const [selector, name] of [["[data-caption-index]", "caption"], ["[data-layout-section]", "layout"]]) {
      const block = page.locator(selector).first();
      // Scrolling can take the pointer off the lane, which folds it and takes the block away: hover
      // again right before each try.
      for (let tries = 1; ; tries++) {
        try {
          await block.scrollIntoViewIfNeeded({ timeout: 5000 });
          await block.hover({ force: true, timeout: 5000 });
          await page.waitForTimeout(300);
          await block.click({ button: "right", timeout: 5000 });
          await page.getByRole("menu").waitFor({ timeout: 5000 });
          break;
        } catch (error) {
          if (tries === 3) throw error;
          await page.mouse.move(0, 0);
        }
      }
      await shot(`2-timeline-menu-${name}`);
      await page.keyboard.press("Escape");
    }
    // A dock tab, also when it sits in the tab overflow.
    const openTab = async (name) => {
      const tab = page.locator(".dv-tab", { hasText: new RegExp(`^${name}( \\(\\d+\\))?$`) }).first();
      if (await tab.isVisible()) return tab.click();
      await page.evaluate((title) => {
        const tab = [...document.querySelectorAll(".dv-tab")].find((t) => t.textContent.trim().replace(/ \(\d+\)$/, "") === title);
        tab?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
        tab?.click();
      }, name);
    };
    // The Zoom panel (UI-11): the mock has two zooms and two suggestions.
    const cleanUp = async (name) => {
      await openTab("Clean up");
      await page.getByRole("tablist", { name: "Clean up page" }).getByRole("tab", { name }).click();
    };
    await cleanUp("Zoom");
    await shot("2-zoom");
    // Jump cuts (UI-10) before and after Find (the mock finds four pauses).
    await cleanUp("Jump cuts");
    await shot("2-jump-cuts");
    // Its settings popover, kept inside the window though the panel sits at its edge.
    await page.getByRole("button", { name: "More settings and help" }).first().click();
    await shot("2-jump-cuts-settings");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Find", exact: true }).click();
    await page.getByRole("listbox", { name: "Quiet parts found" }).waitFor();
    await shot("2-jump-cuts-found");
    // Every other panel in the shared kit (UI-13).
    for (const [tab, step] of [
      ["Inspector", "2-inspector"],
      ["Mouth noises", "2-noises"],
      ["Chapters", "2-chapters"],
      ["Transcript", "2-transcript"],
      ["Agent", "2-agent"],
      ["Joins", "2-joins"],
      ["Search", "2-search"],
    ]) {
      await (["Mouth noises", "Joins"].includes(tab) ? cleanUp(tab) : openTab(tab));
      await shot(step);
    }
    // The rules layouts are picked by (LAY-8), with the shots picked from what is said.
    await openTab("Inspector");
    const rules = page.getByRole("button", { name: "Rules", exact: true });
    const section = page.getByRole("button", { name: "Layouts", exact: true }).first();
    if ((await section.getAttribute("aria-expanded")) === "false") await section.click();
    await rules.click();
    await page.getByText("My face full screen when I react (games)").click();
    await page.getByText("Picked from what you say").scrollIntoViewIfNeeded();
    await shot("2-layout-rules");
    await rules.click();
    // The video's parts (AUTO-4): the list, then placed after a change.
    await openTab("Chapters");
    await page.getByRole("tab", { name: /^Parts/ }).click();
    await page.getByRole("textbox", { name: "What it says" }).first().fill("Υπάρχει τέρας στη λίμνη;");
    await shot("2-parts");
    await page.getByRole("button", { name: "Place them" }).click();
    await page.getByRole("list", { name: "What to know" }).waitFor();
    await shot("2-parts-placed");
    // One key fills the window with the panel under the pointer, and puts it back (UI-30).
    if (name !== "phone") {
      for (const [selector, step] of [["[data-lanes-stack]", "2-fill-timeline"], ["[data-native-preview-host]", "2-fill-preview"]]) {
        await page.locator(selector).first().hover({ force: true });
        await page.keyboard.press("f");
        await shot(step);
        await page.keyboard.press("Escape");
      }
    }
    // Notes for the agent (NOTE-1): the open list, a click showing its circle on the frame, the
    // done ones, then a new note with a box drawn on the picture.
    await openTab("Notes");
    const openNotes = page.getByRole("listbox", { name: "Open notes" });
    await openNotes.waitFor();
    await shot("2-notes");
    await openNotes.getByRole("option", { name: /Blur this name/ }).click();
    await shot("2-notes-circled");
    await page.getByRole("radio", { name: /^Done/ }).click();
    await page.getByRole("listbox", { name: "Done notes" }).waitFor();
    await shot("2-notes-done");
    // The script the user records from (SCR-1).
    await page.getByRole("radio", { name: "Script", exact: true }).click();
    await page.getByRole("textbox", { name: "Your script" }).waitFor();
    await shot("2-notes-script");
    await page.getByRole("radio", { name: /^Open/ }).first().click();
    await page.getByRole("radio", { name: /^Open/ }).click();
    await page.getByRole("button", { name: /^Note:/ }).click();
    const noteForm = page.getByRole("form", { name: "New note" });
    await noteForm.getByRole("radio", { name: "Box" }).click();
    await noteForm.getByRole("textbox").fill("Make this part bigger");
    const picture = await page.locator("[data-note-drawing]").boundingBox();
    await page.mouse.move(picture.x + picture.width * 0.55, picture.y + picture.height * 0.2);
    await page.mouse.down();
    await page.mouse.move(picture.x + picture.width * 0.85, picture.y + picture.height * 0.6, { steps: 5 });
    await page.mouse.up();
    await noteForm.getByRole("button", { name: "Remove the mark" }).waitFor();
    await shot("2-note-new");
    await noteForm.getByRole("button", { name: "Save" }).click();
    await noteForm.waitFor({ state: "detached" });
    await page.getByRole("slider", { name: "Place in the video" }).press("Home");
    // The agent runs as versions (AGT-7), one opened.
    const history = page.getByRole("button", { name: "History and checkpoints" });
    await history.click();
    await page.getByText("What changed (3)").click();
    await shot("2-history");
    await history.click();

    // An agent at work (AGT-6): a running call with the plan open and the pill in the top bar,
    // then a call with no news for 6 minutes, then a graphic it rewrote.
    await openTab("Agent");
    // One list of its changes (UI-23), with a decided one opened.
    await page.getByRole("button", { name: /Added a freeze at 0:02/ }).click();
    await shot("2-agent-changes");
    const agent = (scene) => page.evaluate((s) => window.__mock.agent(s), scene);
    await agent("running");
    await page.getByRole("status", { name: "What the agent is doing" }).getByText("Cutting silences").waitFor();
    await page.getByRole("button", { name: /^Plan/ }).click();
    await page.getByRole("list", { name: "The agent's plan" }).waitFor();
    await shot("2-agent-running");
    await agent("stalled");
    await page.getByRole("status", { name: "What the agent is doing" }).getByText("No news for 6 min").waitFor();
    await shot("2-agent-stalled");
    await page.evaluate(() => {
      window.__mock.playhead(2_000_000);
      return window.__mock.emit("aeroedits-agent-graphic", { graphic: "graphic-key-point", name: "Key point" });
    });
    await page.getByText("Updated: Key point").waitFor({ timeout: 10000 });
    await shot("2-agent-graphic-updated");
    await page.evaluate(() => window.__mock.playhead(0));
    await agent("off");
    // The Inspector's other pages: Audio and Captions (Style is shot below).
    await openTab("Inspector");
    for (const [tab, step] of [["Audio", "2-inspector-audio"], ["Captions", "2-inspector-captions"]]) {
      await page.getByRole("tablist", { name: "Inspector page" }).getByRole("tab", { name: tab }).click();
      await shot(step);
    }
    await page.getByRole("tablist", { name: "Inspector page" }).getByRole("tab", { name: "Video" }).click();
    // The Shorts workspace with its list of shorts.
    await page.getByRole("tablist", { name: "Workspace" }).getByRole("tab", { name: "Shorts" }).click();
    await shot("4-shorts");
    await page.getByRole("tablist", { name: "Workspace" }).getByRole("tab", { name: "Edit" }).click();
    // The Clips tab (GAM-1): a clip's framing, slow replay and stacking, then back to Edit.
    await page.getByRole("tablist", { name: "Workspace" }).getByRole("tab", { name: "Clips" }).click();
    const clips = page.getByRole("listbox", { name: "Clips" });
    await clips.waitFor();
    // On its title: an open clip lists its versions (VAR-1), each with buttons.
    await clips.getByRole("option", { name: /Stunt attempts/ }).click({ position: { x: 60, y: 16 } });
    await openTab("Inspector");
    await page.getByRole("tablist", { name: "Inspector page" }).getByRole("tab", { name: "Video" }).click();
    const look = page.getByRole("complementary", { name: "Short settings" });
    await look.getByRole("button", { name: "Apply framing" }).scrollIntoViewIfNeeded();
    await look.getByRole("button", { name: /^Framing/ }).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await shot("4-clips-framing");
    await look.getByRole("button", { name: "Make stacked clip" }).scrollIntoViewIfNeeded();
    await shot("4-clips-replay-stack");
    // The Export page (UI-32): the open clip alone, then three ticked ones with their list.
    const exportButton = page.getByRole("button", { name: "Export", exact: true });
    const step2 = page.getByRole("button", { name: /^2\s*Upload$/ }).first();
    const back = page.getByRole("button", { name: "Back to editing" });
    await exportButton.click();
    await shot("7-export-clip");
    await step2.click();
    await shot("7-upload-clip");
    // One short to three places (STU-10): tick TikTok and Instagram, schedule, post (mocked replies).
    const places = page.getByRole("group", { name: "Where it goes" });
    await places.getByRole("checkbox", { name: "Send to TikTok" }).check();
    await places.getByRole("checkbox", { name: "Send to Instagram" }).check();
    await shot("7-upload-places");
    // Scheduled on all three, with mocked replies.
    await page.getByRole("radiogroup", { name: "Release" }).getByText("Scheduled", { exact: true }).click();
    await page.getByRole("button", { name: /^Schedule on YouTube, TikTok and Instagram/ }).click();
    await page.getByText(/^YouTube: Scheduled\. TikTok: Scheduled\. Instagram: Scheduled\.$/).waitFor();
    await page.getByRole("button", { name: /Open on Instagram/ }).first().scrollIntoViewIfNeeded();
    await shot("7-upload-posted");
    await back.click();
    for (const box of await clips.getByRole("checkbox").all()) await box.click({ force: true });
    await exportButton.click();
    await shot("7-export-three");
    await step2.click();
    await shot("7-upload-three");
    await back.click();
    // An account Zernio wants reconnected says so on its row and holds the post.
    await page.evaluate(() => window.__mock.accountTrouble("needs reconnecting in Zernio"));
    await exportButton.click();
    await step2.click();
    await places.getByRole("checkbox", { name: "Send to Instagram" }).check();
    await places.getByText(/@theaero\.gr: needs reconnecting in Zernio/).waitFor();
    await shot("7-upload-reconnect");
    await page.evaluate(() => window.__mock.accountTrouble());
    await back.click();
    for (const box of await clips.getByRole("checkbox").all()) await box.click({ force: true });
    await page.getByRole("tablist", { name: "Workspace" }).getByRole("tab", { name: "Edit" }).click();
    // The Graphics page of Media (UI-12): template cards drawn in the project's look.
    await openTab("Media");
    await page.getByRole("tab", { name: "Graphics" }).click();
    await page.getByRole("list", { name: "Graphics to add" }).waitFor();
    await shot("3-graphics");
    // Behind All: every graphic, in its groups (KIT-14).
    await page.getByRole("radiogroup", { name: "Which graphics" }).getByText("All", { exact: true }).click();
    await shot("3-graphics-all");
    // The meme clips (a page of Media).
    await page.getByRole("tab", { name: "Memes" }).click();
    await page.getByText("No clips yet").waitFor();
    await shot("5-memes");
    // The image library (a page of Media), with a picture picked.
    await page.getByRole("tab", { name: "Images" }).click();
    await page.locator("[role=listitem]").nth(1).click();
    await shot("5-images");
    // The style, with its sketch of the frame, a graphic card and a caption.
    await page.locator(".dv-tab", { hasText: /^Inspector$/ }).first().click();
    await page.getByRole("tablist", { name: "Inspector page" }).getByRole("tab", { name: "Style" }).click();
    await shot("6-style");
    // Its graphics coming in (KIT-9), shot while they play.
    await page.getByRole("button", { name: /^Play this style's graphics/ }).click();
    await page.getByRole("list", { name: /graphics playing$/ }).waitFor();
    await shot("6-style-graphics-playing");
    // Its captions: a row of five choices wraps in the panel instead of cutting words.
    await page.getByRole("radiogroup", { name: "Words appear" }).first().scrollIntoViewIfNeeded();
    await shot("6-style-captions");
    // Its sound hit numbers (HYP-3): how dense graphic cues and the hype pass's hits get.
    await page.getByRole("slider", { name: "Hits a minute, at most" }).scrollIntoViewIfNeeded();
    await shot("6-style-sound-hits");
    // Its motion and the few graphics of its own, editable by hand (KIT-15).
    await page.getByRole("list", { name: "Graphics of its own" }).scrollIntoViewIfNeeded();
    await shot("6-style-kinds");
    await exportButton.click();
    await shot("7-export");
    await step2.click();
    await shot("7-upload");
    await page.getByRole("button", { name: /Export the file$/ }).first().click();
    // What changed since the last video export (DLV-6).
    await page.getByText(/Changed since the last video export/).click();
    await page.getByRole("list", { name: "Changes since the last video export" }).scrollIntoViewIfNeeded();
    await shot("8-export-changes");
    // Where real viewers left the posted video, beside the AI's guesses (VIEW-1).
    await page.getByRole("list", { name: "Where real viewers left" }).scrollIntoViewIfNeeded();
    await shot("8-export-viewers");
    } catch (error) {
      problems.push(`${name}: ${error.message.split("\n").slice(0, 3).join(" / ")}`);
      await shot("failed");
    }
    await page.close();
  }));
} finally {
  await browser.close();
  server.close();
}
const unique = [...new Set(problems)];
if (unique.length) {
  console.error(`\n${unique.length} problem(s):\n${unique.join("\n")}`);
  process.exit(1);
}

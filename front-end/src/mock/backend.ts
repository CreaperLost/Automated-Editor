// Canned answers for the preview build's mocked backend (see install.ts). `backend.json` and
// `frame.jpg` hold what the real commands answered for the smoke test's fixture project
// (`cd src-tauri && cargo test --lib preview_mock -- --ignored` writes them).
import data from "./backend.json";
import frameUrl from "./frame.jpg";
import keyPoint0 from "./cards/key-point-0.jpg";
import keyPoint1 from "./cards/key-point-1.jpg";
import keyPoint2 from "./cards/key-point-2.jpg";
import keyPoint3 from "./cards/key-point-3.jpg";
import quote0 from "./cards/quote-0.jpg";
import quote1 from "./cards/quote-1.jpg";
import quote2 from "./cards/quote-2.jpg";
import quote3 from "./cards/quote-3.jpg";
import appTitle from "./cards/style-app-title.jpg";
import appCard from "./cards/style-app-card.jpg";
import appCaption from "./cards/style-app-caption.png";
import broadsheetTitle from "./cards/style-broadsheet-title.jpg";
import broadsheetCard from "./cards/style-broadsheet-card.jpg";
import broadsheetCaption from "./cards/style-broadsheet-caption.png";
import { PREVIEW_FRAME_HEADER } from "../lib/ipc";
import type { Suggestion, SuggestionsView } from "../lib/types";
import ideasData from "./ideas.json";
import stickmanData from "./ideas-stickman.json";

export const PROJECT_PATH = "/home/george/AeroEdits/Smoke";

const answers = data as Record<string, unknown>;
let madeIdea: (Record<string, unknown> & { record: string[]; done: number[] }) | null = null;
const ideasPage = structuredClone(ideasData) as { ideas: { title: string; status: string }[] };

const DAY = 86_400_000;
const video = (name: string, stage: string, daysAgo: number, more: object = {}) => ({
  path: `/home/george/AeroEdits/${name}`,
  name,
  stage,
  missing: false,
  changedAtMs: Date.now() - daysAgo * DAY,
  durationUs: 0,
  recordings: [],
  shorts: 0,
  clips: 0,
  changedSinceExport: false,
  ...more,
});
/** `days` from today at `hour`:00, the computer's own time, as a date and time field gives it. */
function localTime(days: number, hour: number) {
  const t = new Date(Date.now() + days * DAY);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())}T${two(hour)}:00`;
}
/** Home (STU-2): a video in every stage, and one whose folder is gone. */
const HOME_VIDEOS = [
  video("Smoke", "editing", 0, { durationUs: 6_000_000, recordings: ["/home/george/Smoke.aero"], shorts: 1, clips: 2 }),
  video("GTA 6: \u03a3\u03c0\u03ac\u03bc\u03b5 \u03bc\u03cd\u03b8\u03bf\u03c5\u03c2", "ready", 1, { durationUs: 322_000_000, exportedAt: "2026-12-24 01:03", clips: 2, channel: "the-aero" }),
  video("Build an agent that books meetings", "recorded", 2, { durationUs: 1_052_000_000, recordings: ["/a", "/b"], channel: "aero" }),
  video("How your heart valves work", "idea", 4, { faceless: "short" }),
  video("Claude Code from your phone", "published", 9, { durationUs: 668_000_000, upload: "published", visibility: "private", channel: "aero" }),
  video("Rob every bank", "idea", 12, { channel: "the-aero" }),
  video("Old laptop project", "idea", 0, { missing: true, changedAtMs: 0 }),
  // Live (STU-11): a stream planned for the day after tomorrow, and one streamed last night.
  video("GTA 6 myths, live", "idea", 3, {
    channel: "the-aero",
    stream: {
      startsAt: localTime(2, 20),
      steps: [
        { text: "Hello, and what today is about", minutes: 5 },
        { text: "Myth 1: the hidden bunker under Vice City", minutes: 25 },
        { text: "Myth 2: the ghost train at 3 am", minutes: 25 },
        { text: "Chat picks the next myth", minutes: 20 },
        { text: "What is next, and goodbye", minutes: 5 },
      ],
      notes: "Bring the map. Ask chat for myths to test on Sunday.",
    },
  }),
  video("Sunday GTA 6 stream", "recorded", 5, {
    channel: "the-aero",
    durationUs: 7_412_000_000,
    recordings: ["/home/george/Documents/AeroShootRec/GTA 6 - Part 3.aero"],
    stream: { startsAt: localTime(-1, 20), steps: [{ text: "Rob every store in Leonida", minutes: 120 }], notes: "", link: "https://www.youtube.com/live/abc123" },
  }),
];
const HOME_PICTURES: Record<string, string> = { Smoke: frameUrl, "GTA 6: \u03a3\u03c0\u03ac\u03bc\u03b5 \u03bc\u03cd\u03b8\u03bf\u03c5\u03c2": keyPoint2, "Build an agent that books meetings": quote1, "Claude Code from your phone": keyPoint0 };

/** The channels (STU-9), as the first read writes them. */
let channels = [
  {
    id: "the-aero", name: "The Aero", topic: "GTA 6 and myths", language: "el", colour: "#e0533d", preset: "GTA 6", style: "", profile: "gta6", accounts: {},
    names: ["Jason", "Lucia", "Vice City", "Λος Σάντος", "Rockstar"],
    namesWaiting: [
      { name: "Leonida Keys", heard: "leonida keys", video: "GTA 6 myths 4" },
      { name: "Μαϊάμι", heard: "μαιάμι", video: "GTA 6 myths 4" },
    ],
    namesRefused: [] as string[],
  },
  {
    id: "aero", name: "Aero", topic: "AI education", language: "en", colour: "#3d8be0", preset: "Tutorial", style: "", accounts: {},
    names: ["Claude Code", "Codex"],
    namesWaiting: [] as { name: string; heard: string; video: string }[],
    namesRefused: [] as string[],
  },
];
const channelSave = (channel: (typeof channels)[number]) => {
  if (!channel.name.trim()) throw new Error("Give the channel a name");
  if (channel.id) channels = channels.map((c) => (c.id === channel.id ? channel : c));
  else channels = [...channels, { ...channel, id: channel.name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-") }];
  return structuredClone(channels);
};

/** The Record page (STU-4, STU-5): AeroShoot as a stand-in, `window.__mock.recorder` sets how it is. */
const RECORDING_FILES = ["GTA 6 - Part 3", "GTA 6 - Part 2", "smoke", "Untitled 10 Dec 2026"].map((name, i) => ({
  path: `/home/george/Documents/AeroShootRec/${name}.aero`,
  name,
  createdAtMs: Date.now() - i * DAY,
  durationUs: [860_000_000, 346_000_000, 6_000_000, 792_000_000][i],
  finished: true,
  screen: true,
  camera: i !== 2,
  microphone: true,
  computerSound: true,
}));
const DEVICES = {
  sources: [
    { id: "display:1", name: "Display 1", sourceType: "display", width: 2560, height: 1440 },
    { id: "display:2", name: "Display 2", sourceType: "display", width: 1920, height: 1080 },
    { id: "window:7", name: "Grand Theft Auto VI", sourceType: "window", width: 2560, height: 1440 },
  ],
  cameras: [{ id: "cam1", name: "Logitech Brio", isDefault: true }],
  mics: [{ id: "mic1", name: "Microphone (Shure MV7)", isDefault: true }],
};
export type RecorderScene = "ready" | "recording" | "old";
let recorderScene: RecorderScene = "ready";
export const setRecorderScene = (scene: RecorderScene) => {
  recorderScene = scene;
};
const recorderSession = () => ({
  state: recorderScene === "recording" ? "recording" : "idle",
  elapsedUs: recorderScene === "recording" ? 83_000_000 : 0,
  projectPath: recorderScene === "recording" ? "/home/george/Documents/AeroShootRec/Smoke - Part 1.aero" : null,
  window: false,
  armed: false,
  keys: true,
  problem: null,
  finished: null,
});
const recorderView = () =>
  recorderScene === "old" ? { installed: true, version: "0.1.0", driven: false } : { installed: true, version: "0.2.0", driven: true, session: recorderSession() };
function recorderAnswer(cmd: string): unknown {
  if (cmd === "devices") return DEVICES;
  // The live preview (REC-1): a screen picture, a voice at a good level and a quiet game.
  if (cmd === "preview") return { on: true };
  if (cmd === "nvidia") return { shortcut: "Alt+F9", folder: "C:\\Users\\George\\Videos", fps: 60 };
  if (cmd === "look") return { sequence: 1, picture: frameUrl, micPeakDb: -16, systemAudioPeakDb: -34 };
  if (cmd === "start") recorderScene = "recording";
  if (cmd === "stop") recorderScene = "ready";
  return recorderSession();
}

/** Commands answered with another's canned answer. */
const SAME_AS: Record<string, string> = {
  preview_layout: "preview_attach",
  preview_detach: "preview_attach",
  preview_status: "preview_attach",
};

/** Commands that answer nothing (or nothing the UI reads). */
// Cancelled dialogs answer null too.
const QUIET = new Set(["set_window_title", "window_close", "style_export", "style_import"]);

/** A finished export whose file check found two things, so the list shows them. */
const CHECKED_EXPORT = {
  jobId: "preview-done",
  label: "Video",
  request: { settings: {} },
  state: "completed",
  revision: 1,
  width: 1920,
  height: 1080,
  progress: 1,
  outputPath: `${PROJECT_PATH}/Smoke.mp4`,
  finishedAt: "2026-11-23 18:10",
  findings: [
    { title: "The sound peaks too high", detail: "Its true peak is -0.4 dBTP, over -1: it can distort when a player or site re-encodes it. Lower the loudest part or the target." },
    { title: "No sound", detail: "From 0:03.5 to 0:07.2 (4 s).", atUs: 3500000 },
  ],
  older: false,
  missing: false,
};

/** The first clip exported upright, ready to post to three places (STU-10). */
const CLIP_EXPORT = {
  ...CHECKED_EXPORT,
  jobId: "preview-clip-done",
  label: "Stunt attempts",
  request: { settings: {}, shortId: "clip-0" },
  width: 1080,
  height: 1920,
  outputPath: `${PROJECT_PATH}/Stunt attempts.mp4`,
  findings: [],
};

/** Three versions: two agent runs, and going back to the first. */
const HISTORY = {
  projectHandle: "",
  versions: [
    { number: 3, agent: "claude-code", endedAt: "2026-12-23T17:12:00Z", changes: ["Back to V1"], backTo: 1, current: true, undone: false },
    { number: 2, agent: "claude-code", endedAt: "2026-12-23T17:05:00Z", changes: ["Graphics (3 times)", "Zooms"], current: false, undone: false },
    {
      number: 1,
      agent: "claude-code",
      words: "cut the silences and the ums, and put captions on it",
      model: "Opus 5.6",
      summary: "Silences and 14 fillers out, captions on",
      endedAt: "2026-12-23T16:48:00Z",
      changes: ["Silence cuts", "Cuts", "Captions"],
      current: false,
      undone: false,
    },
  ],
  checkpoints: [{ id: "c-1", name: "Before claude-code's run", by: "agent", agent: "claude-code", auto: true, at: "2026-12-23T16:41:00Z", graphics: 0 }],
  steps: [
    { label: "Back to V1", by: "agent", agent: "claude-code", at: "2026-12-23T17:12:00Z", undone: false },
    { label: "Graphics", by: "agent", agent: "claude-code", at: "2026-12-23T17:05:00Z", undone: false },
  ],
};

const CHANGES = {
  noneYet: false,
  jobId: "preview-done",
  finishedAt: "2026-11-23 18:10",
  changes: [
    { atUs: 12400000, kind: "cut", text: "Cut 2.3 s: \u201cso um what we are going to do\u201d" },
    { atUs: 31000000, endUs: 36000000, kind: "graphic", text: "Added graphic \u201cLower third\u201d" },
    { atUs: 48200000, endUs: 55000000, kind: "layout", text: "Layout section \u201cCamera big\u201d added" },
    { atUs: 61500000, endUs: 63000000, kind: "zoom", text: "Zoom changed (1.8\u00d7)" },
    { kind: "setting", text: "Captions" },
  ],
  more: 0,
};

/** A preset of the user's own next to the built-ins, so Settings shows one (UI-15, UI-16). */
function presets(): unknown {
  const view = structuredClone(answers.presets) as { presets: Array<Record<string, unknown> & { preset: Record<string, unknown> }> };
  const tutorial = view.presets[0];
  view.presets.push({
    ...tutorial,
    name: "Gaming",
    builtin: false,
    folder: "/home/george/.config/AeroEdits/presets/Gaming",
    preset: {
      ...tutorial.preset,
      description: "My gaming videos: keep every round's end, captions on, Shorts from the best kills.",
      version: 3,
      savedAt: "2026-12-10T19:42:00Z",
    },
    method:
      "# Preset: Gaming\n\nA gameplay video with my voice. Start as Tutorial does, then:\n\n" +
      "1. `transcribe`, then `status`.\n2. Cut silences, never in the last 5 s of a round.\n" +
      "3. Make three Shorts from the best kills.\n\n<!-- auto -->\nRunning automatically: skip the questions.\n<!-- /auto -->",
    rules: "- Never cut a round's end.\n- **Keep** the game's sound under my voice.",
  });
  // A genre of the user's own (GEN-1), so the Faceless tab's genre picker has a choice.
  const short = view.presets.find((p) => p.name === "Faceless short") ?? tutorial;
  view.presets.push({
    ...short,
    name: "Bedtime stories",
    builtin: false,
    folder: "/home/george/.config/AeroEdits/presets/Bedtime stories",
    preset: {
      ...short.preset,
      description: "Short made-up stories told by a cast of characters.",
      faceless: FICTION,
    },
    method: "# Preset: Bedtime stories\n\nA made-up story, lines by a cast.",
    rules: "",
  });
  // ORG-2: Faceless short changed since Bedtime stories was copied from it, and a preset waits to come back.
  Object.assign(view, {
    newer: {
      "Bedtime stories": {
        builtin: "Faceless short",
        parts: [
          { part: "checks", label: "Checks before export", yours: false },
          { part: "description", label: "When to use it", yours: true },
          { part: "method", label: "The agent's method", yours: true },
          { part: "values.captions", label: "Captions", yours: false },
        ],
      },
    },
    removed: [{ id: "20261224213600000000000-a1b2c3", name: "Story Gameplay", removedAt: "2026-12-24T21:36:00Z" }],
  });
  return view;
}

/** Settings › Characters (GEN-2). */
/** VIEW-1 on the 6 s smoke edit: two real drops, one the AI guessed, one guess where viewers stayed. */
const VIEWERS = {
  youtubeId: "abcdefghijk",
  title: "Smoke: set up the project",
  fetchedAt: "2026-12-28 17:40 UTC",
  againstSimilar: "about as well as videos of its length",
  marks: [
    { startUs: 1_800_000, endUs: 2_400_000, videoStartUs: 1_800_000, videoEndUs: 2_400_000, leftPercent: 18, fromPercent: 82, toPercent: 64, words: "then we wait for the install to finish", guessed: "slow opening" },
    { startUs: 4_100_000, endUs: 4_600_000, videoStartUs: 4_100_000, videoEndUs: 4_600_000, leftPercent: 7, fromPercent: 61, toPercent: 54, words: "open the settings page" },
  ],
  guesses: [
    { startUs: 1_500_000, endUs: 2_500_000, kind: "slow opening", why: "The result shows only after the install.", words: "then we wait for the install", right: true },
    { startUs: 3_000_000, endUs: 3_600_000, kind: "tangent", why: "A side story about the old version.", words: "back in the old version", right: false },
  ],
  notes: [],
};

const CHARACTERS = [
  {
    id: "mara",
    name: "Mara",
    voice: "Luna",
    note: "A tired inventor who talks to her machines",
    looks: ["mara-front.png", "mara-side.png", "mara-workshop.png"],
    makers: ["stickman", "still"],
    picture: keyPoint0,
  },
  { id: "bolt", name: "Bolt", voice: "Edward", note: "The robot who could not sleep", looks: ["bolt.png"], makers: [], picture: quote1 },
  { id: "grandpa-joe", name: "Grandpa Joe", voice: "", note: "", looks: [], makers: [], picture: null },
];

/** The voices a character can pick (`faceless::voices::choices`), as id:about. */
const voices = (provider: string, model: string, list: string) =>
  list.split(" ").map((entry) => {
    const [id, about] = entry.split(":");
    const name = id.replace(/^[ab][fm]_/, "");
    return { id, name: name.charAt(0).toUpperCase() + name.slice(1), provider, model, about: about.replace(/-/g, ", ") };
  });
const VOICE_CHOICES = [
  ...voices(
    "ElevenLabs",
    "elevenlabs/eleven-v4-turbo",
    "adam:male-American alice:female-British bella:female-American bill:male-American brian:male-American callum:male-Transatlantic charlie:male-Australian chris:male-American daniel:male-British eric:male-American george:male-British harry:male-American jessica:female-American laura:female-American liam:male-American lily:female-British matilda:female-American river:American roger:male-American sarah:female-American will:male-American",
  ),
  ...voices(
    "Inworld",
    "inworld/inworld-tts-2",
    "Alex:male-American Ashley:female-American Blake:male-American Craig:male-British Deborah:female-American Edward:male-American Hades:male-American Luna:female-American Mark:male-American Olivia:female-British Ronald:male-British Theodore:male-American Wendy:female-British",
  ),
  ...voices(
    "Free draft",
    "kokoro-82m",
    "am_adam:male-American af_bella:female-American bf_emma:female-British am_fenrir:male-American bm_george:male-British af_heart:female-American bm_lewis:male-British am_michael:male-American af_nicole:female-American",
  ),
];

/** The Faceless tab (GEN-1): a fiction genre with a cast, and one production of each genre. */
const FICTION = { story: "fiction", script: "lines", voices: "cast", shotMakers: ["still"], pace: [6, 10] };
const EXPLAINER = { story: "facts", script: "narrated", voices: "narrator", shotMakers: ["graphics", "still"], pace: [5, 8] };
const stages = (ids: string[], done: number) =>
  ids.map((id, i) => ({ id, label: id.charAt(0).toUpperCase() + id.slice(1), state: i < done ? "done" : "todo" }));
const FACELESS_LIST = [
  {
    path: "/home/george/Documents/AeroEdits/Faceless/Copilot hijacked",
    name: "Copilot hijacked",
    format: "short",
    topic: "Researchers hijacked Copilot with one hidden line of text",
    links: [],
    createdAt: "2026-12-12T09:00:00Z",
    genre: EXPLAINER,
    stages: stages(["research", "script", "review", "voice", "visuals", "package", "publish"], 3),
    next: "voice",
  },
  {
    path: "/home/george/Documents/AeroEdits/Faceless/The robot who could not sleep",
    name: "The robot who could not sleep",
    format: "short",
    topic: "The robot who could not sleep",
    links: [],
    createdAt: "2026-12-13T20:00:00Z",
    genre: FICTION,
    stages: stages(["script", "review", "cast", "voice", "visuals", "package", "publish"], 1),
    next: "review",
  },
];

/** A style of the user's own next to the built-ins, so Settings › Styles shows one (UI-17). */
function styles(): unknown {
  const view = structuredClone(answers.styles) as { styles: Array<Record<string, unknown> & { style: Record<string, unknown> }> };
  const app = view.styles[0];
  const look = structuredClone(app.style) as Record<string, Record<string, unknown>>;
  look.captions = { ...look.captions, style: "pop", weight: 800, emphasisColor: "#39FF14", box: { on: true, color: "#000000", opacity: 0.6 } };
  look.frame = { ...look.frame, background: { type: "gradient", preset: "aurora", colorStart: "#0B0F1A", colorEnd: "#1B2B4A" } };
  view.styles.push({
    ...app,
    name: "Gaming neon",
    builtin: false,
    folder: "/home/george/.config/AeroEdits/styles/Gaming neon",
    design: "# Gaming neon\n\nDark with one neon green word in big captions. Cards stay off the game's own score.",
    style: {
      ...look,
      ownGraphics: [{ kind: "verdict", graphic: "neon-stamp" }],
      sound: { policy: "Short and punchy, no risers.", cues: [{ role: "pop", sound: "pop-soft" }, { role: "whoosh", sound: "whoosh-short" }] },
    },
  });
  Object.assign(view, {
    removed: [
      { id: "20261225101500000000000-d4e5f6", name: "My gta 6 3", removedAt: "2026-12-25T10:15:00Z" },
      { id: "20261220090000000000000-a7b8c9", name: "My app 2", removedAt: "2026-12-20T09:00:00Z" },
    ],
  });
  return view;
}

/** Four pauses in the 6 s smoke project, so Jump cuts shows a list after Find. */
function silences(trackId: string): unknown {
  const pause = (n: number, startUs: number, endUs: number) => ({
    id: `preview-pause-${n}`,
    startUs,
    endUs,
    durationMs: (endUs - startUs) / 1000,
    selected: n !== 3,
  });
  return {
    trackId,
    sampleRate: 48000,
    channels: 1,
    channelPolicy: "mono",
    suggestions: [pause(1, 0, 280_000), pause(2, 1_900_000, 2_600_000), pause(3, 3_400_000, 3_700_000), pause(4, 5_100_000, 6_000_000)],
    diagnostics: [],
    thresholds: [{ trackId, thresholdDb: -46.2 }],
    transcriptDependencies: [],
  };
}

/** A zoom or suggestion in the smoke project, so the Zoom panel shows both kinds of row. */
function zoom(id: string, startUs: number, endUs: number, scale: number, origin: string, source?: string) {
  return {
    id,
    sourceStartUs: startUs,
    sourceEndUs: endUs,
    centerX: 0.4,
    centerY: 0.45,
    scale,
    transitionUs: 400_000,
    origin,
    contributingEventSeqs: [],
    editedRanges: [{ startUs, endUs }],
    ...(source ? { source } : {}),
  };
}
const ZOOMS = [zoom("preview-zoom-1", 300_000, 1_800_000, 1.5, "click", "generated"), zoom("preview-zoom-2", 4_000_000, 5_600_000, 2, "click", "manual")];
const ZOOM_SUGGESTIONS = [zoom("preview-suggest-1", 2_000_000, 3_200_000, 1.8, "cluster"), zoom("preview-suggest-2", 3_300_000, 3_900_000, 1.4, "dwell")];

/** The Graphics page (UI-12): a few templates, the renderer installed, and two real cards
 * (key-point and quote in the App style, from `graphic_card`); the rest show the video's frame. */
const TEMPLATES = [
  ["key-point", "Key point", "Fix one idea to remember", "One sentence to remember", "any card text"],
  ["quote", "Quote", "Show a source's own words", "A sourced quote with its point marked", "story news text"],
  ["step", "Step", "Say which step this is", "A numbered step", "tutorial step card"],
  ["headline", "Headline", "Say what happened", "A big line over the video", "story news opener text"],
  ["count-up", "Count up", "Pin one number", "A number that counts up", "any number"],
  ["subscribe", "Subscribe and bell", "Ask to subscribe", "The channel with a button that is pressed", "any overlay subscribe bell"],
  ["like", "Like", "Ask for a like", "A thumb that is pressed", "any overlay like"],
  ["swoosh-title", "Swoosh title wipe", "Open a myth over a cut", "A sunset wipe with a myth's number", "gaming gta myth opener transition"],
].map(([name, label, job, description, tags]) => ({
  name,
  label,
  job,
  description,
  tags: tags.split(" "),
  // As `Template::group` sorts them.
  group: tags.includes("overlay") ? "overlay" : tags.includes("gaming") ? "gaming" : "teaching",
  lengthUs: 4_000_000,
  variables: [],
}));
const CARDS: Record<string, string[]> = {
  "key-point": [keyPoint0, keyPoint1, keyPoint2, keyPoint3],
  quote: [quote0, quote1, quote2, quote3],
};
/** The Styles page (UI-17): the built-ins drawn (from `style_stills`, light); "Gaming neon" not
 * yet, so its card keeps the sketch. */
const STYLE_STILLS: Record<string, [string, string, string]> = {
  App: [appTitle, appCard, appCaption],
  Broadsheet: [broadsheetTitle, broadsheetCard, broadsheetCaption],
};
function styleStills(name: string): unknown {
  const drawn = STYLE_STILLS[name];
  if (!drawn) throw new Error(`style_stills: ${name} is not drawn in the preview`);
  const [title, card, caption] = drawn;
  return { key: name, caption, graphics: [{ label: "Chapter title", image: title }, { label: "Card", image: card }], note: null };
}
function stylePlay(name: string, part: string): unknown {
  const drawn = STYLE_STILLS[name];
  if (!drawn) throw new Error(`style_play: ${name} is not drawn in the preview`);
  const [title, card, caption] = drawn;
  return part === "caption"
    ? [{ label: "Caption", frames: [caption] }]
    : [
        { label: "Chapter title", frames: [title] },
        { label: "Card", frames: [card] },
      ];
}
const RUNTIME = { installed: true, outdated: false, dir: "/preview", downloadMb: 180, hyperframes: "0.4", node: "22", chrome: "1" };

/** The Clips tab (GAM-1): a gathered clip of two pieces, framed by hand, and a clip of one stretch. */
const CLIP_LAYOUT = {
  cameraClips: {},
  screenZoom: 1,
  followZooms: true,
  followAction: true,
  screenPanX: 0,
  screenPanY: 0,
  captions: true,
  captionSpot: "seam",
  captionMaxWords: 0,
  captionLines: 1,
  captionSizePct: 0,
};
const CLIPS = [
  {
    id: "clip-0",
    title: "Stunt attempts",
    sourceStartUs: 0,
    sourceEndUs: 5_500_000,
    layout: { ...CLIP_LAYOUT, screenClips: { "clip-0-screen": { focusX: 0.35, focusY: 0.6, zoom: 1.5 } } },
    pieces: [
      { sourceStartUs: 0, sourceEndUs: 2_500_000, editedStartUs: 0 },
      { sourceStartUs: 3_000_000, sourceEndUs: 5_500_000, editedStartUs: 3_000_000 },
    ],
    edit: {},
    lengthUs: 5_000_000,
    // Two hooks by two palettes over the clip (VAR-1).
    versions: [
      { id: "v1", name: "hook 1, gta 6", hook: { sourceStartUs: 0, sourceEndUs: 1_400_000 }, palette: "gta6", lengthUs: 6_400_000 },
      { id: "v2", name: "hook 1, workbench", hook: { sourceStartUs: 0, sourceEndUs: 1_400_000 }, palette: "workbench", lengthUs: 6_400_000 },
      { id: "v3", name: "hook 2, gta 6", hook: { sourceStartUs: 1_500_000, sourceEndUs: 2_900_000 }, palette: "gta6", lengthUs: 6_400_000 },
      { id: "v4", name: "hook 2, workbench", hook: { sourceStartUs: 1_500_000, sourceEndUs: 2_900_000 }, palette: "workbench", lengthUs: 6_400_000 },
    ],
  },
  { id: "clip-1", title: "The landing", sourceStartUs: 1_000_000, sourceEndUs: 5_000_000, layout: CLIP_LAYOUT, lengthUs: 4_000_000, editedStartUs: 1_000_000, editedEndUs: 5_000_000 },
  { id: "clip-2", title: "One more try", sourceStartUs: 0, sourceEndUs: 3_000_000, layout: CLIP_LAYOUT, lengthUs: 3_000_000, editedStartUs: 0, editedEndUs: 3_000_000 },
];

/** A graphic on its own Graphics track and a layout section, so the timeline's right-click menus
 * for both are shot (UI-13). The graphic is the key-point template, drawn by `graphic_card`. */
const GRAPHIC_ID = "graphic-key-point";
const GRAPHIC = {
  assetId: GRAPHIC_ID,
  name: "Key point",
  template: "key-point",
  folder: "/home/george/AeroEdits/Smoke/graphics/key-point",
  variables: { text: "Cut the pauses first" },
  declarations: [{ id: "text", type: "string", label: "Text", default: "One sentence to remember" }],
  render: { state: "idle", progress: 1 },
  style: null,
};
type MockProject = {
  assets: unknown[];
  sequence: { tracks: unknown[] };
  layouts: { sections: unknown[] };
};
/** Whether the project still asks for its resolution and frame rate (FPS-1), set by the
 * screenshots through `window.__mock.askFormat`; Confirm answers it. */
let formatAsked = false;
export const askFormat = (ask: boolean) => {
  formatAsked = ask;
};
/** What is wrong with the Instagram account in Zernio, set by the screenshots through
 * `window.__mock.accountTrouble`: none by default. */
let instagramTrouble: string | undefined;
export const accountTrouble = (trouble?: string) => {
  instagramTrouble = trouble;
};
/** The canned project with the graphic, the layout section, the zooms and the clips. */
function project(): unknown {
  const opened = structuredClone(answers.open_project) as MockProject;
  opened.assets.push({
    id: GRAPHIC_ID,
    name: GRAPHIC.name,
    kind: "graphic",
    path: GRAPHIC.folder,
    streams: [{ id: "picture", kind: "picture", role: "overlay", name: "Picture" }],
    durationUs: 3_600_000_000,
    width: 1920,
    height: 1080,
  });
  opened.sequence.tracks.splice(1, 0, {
    id: "g1",
    kind: "video",
    name: "Graphics",
    clips: [{ id: "gc1", asset: GRAPHIC_ID, stream: "picture", startUs: 1_000_000, inUs: 0, durationUs: 2_000_000 }],
  });
  opened.layouts.sections.push({
    id: "section-1",
    sourceStartUs: 3_500_000,
    sourceEndUs: 5_500_000,
    layout: { kind: "cameraOnly", sizePct: 100, punchIn: 1.2 },
    name: "Camera big",
    transition: "auto",
    editedRanges: [{ startUs: 3_500_000, endUs: 5_500_000 }],
  });
  const format = { resolution: "1080p", fps: 30, ask: formatAsked, graphics: formatAsked ? 0 : 1 };
  return { ...opened, format, zooms: structuredClone(ZOOMS), shorts: structuredClone(CLIPS), partKinds: ["myth"], parts: parts(opened) };
}

/** Two myths of the canned project (AUTO-4), the first one answered. */
function parts(opened: MockProject): unknown[] {
  const media = (opened.assets[0] as { id: string }).id;
  const at = (us: number) => ({ media, sourceUs: us, editedUs: us });
  return [
    { id: "p1", kind: "myth", number: 3, title: "Υπάρχει τέρας στη λίμνη", at: at(200_000), answers: [{ at: at(2_600_000), isTrue: false }] },
    { id: "p2", kind: "myth", number: 4, title: "Τα τρένα σταματάνε", at: at(3_800_000), answers: [] },
  ];
}

/** What the agent is doing (AGT-6), picked by the screenshots through `window.__mock.agent`:
 * nothing, a call running, or that call with one that stopped sending news. */
export type AgentScene = "off" | "running" | "stalled" | "busy";
let agentScene: AgentScene = "off";
export const setAgentScene = (scene: AgentScene) => {
  agentScene = scene;
};
/** Where the engine says the playhead is. */
let playheadUs = 0;
export const setPlayhead = (us: number) => {
  playheadUs = us;
};
const sinceMs = (seconds: number) => Date.now() - seconds * 1000;
function agentStatus(): unknown {
  const base = structuredClone(answers.mcp_status) as object;
  if (agentScene === "off") return base;
  const call = { client: "claude-code", fraction: null, message: null, mayBeQuiet: false, stopping: false };
  const step = { client: "claude-code", ok: true, stopped: false };
  const silence = {
    ...call,
    id: 11,
    tool: "silence",
    label: "Cutting silences",
    startedAtMs: sinceMs(42),
    newsAtMs: sinceMs(2),
    fraction: 0.6,
    message: "Finding silence in the microphone",
  };
  const stuck = { ...call, id: 10, tool: "video_research", label: "Studying a video", startedAtMs: sinceMs(560), newsAtMs: sinceMs(370) };
  return {
    ...base,
    enabled: true,
    running: true,
    connected: ["claude-code"],
    working: agentScene === "stalled" ? [stuck] : [silence],
    activity: [
      { ...step, id: 9, at: "18:04:10", endedAtMs: sinceMs(50), tool: "graphic_write_file", label: "Writing the graphic Key point", millis: 1200 },
      { ...step, id: 8, at: "18:03:31", endedAtMs: sinceMs(90), tool: "frame_render", label: "Rendering a frame at 1:12", millis: 4300 },
      { ...step, id: 7, at: "18:02:02", endedAtMs: sinceMs(180), tool: "fillers", label: "Finding filler words", ok: false, error: "Not transcribed yet", millis: 80 },
      { ...step, id: 6, at: "18:01:15", endedAtMs: sinceMs(230), tool: "transcribe", label: "Transcribing the speech", millis: 72_000 },
    ],
  };
}
const PLAN = [
  { text: "Transcribe the speech", done: true },
  { text: "Cut silences and filler words", done: true },
  { text: "Add a key point card at 0:01", done: false },
  { text: "Zoom in on the settings page", done: false },
  { text: "Chapters, then check the video", done: false },
];

/** The Agent tab's list (UI-23): one change waiting, one accepted, one refused, one taken back. */
function proposals(): unknown {
  const at = (minutes: number) => new Date(sinceMs(minutes * 60)).toISOString();
  const batch = { agent: "claude-code", baseRevision: 1, appliedRevision: null, auto: false, summary: [], items: [], stale: false, canUndo: false };
  const cut = { firstWordId: "w-1", lastWordId: "w-1", wordIds: ["w-1"], alreadyCut: false, stale: false, state: "pending" };
  return {
    ...(answers.proposals_list as object),
    batches: [
      // A long run (UI-28): 60 lines, many of a kind.
      ...(agentScene === "busy"
        ? Array.from({ length: 60 }, (_, i) => {
            const said = i % 12 < 7 ? `Placed pop at 1:${20 + (i % 12)}.00 as clip clip-${i} (media m-1).` : i % 12 < 10 ? `Added graphic "Key point" at 2:${10 + (i % 50)}.` : `Zoomed in at 3:${10 + (i % 40)}`;
            return { ...batch, id: `p-busy-${i}`, kind: "action", action: i % 12 < 7 ? "library" : i % 12 < 10 ? "graphic_add" : "zooms", status: "accepted", createdAt: at(41 + i), decidedAt: at(41 + i), reason: said, summary: [said] };
          })
        : []),
      { ...batch, id: "p-5", kind: "action", action: "effects", status: "accepted", createdAt: at(4), decidedAt: at(4), canUndo: true, appliedRevision: 5,
        reason: "Added freeze fx-3, 0:02.0-0:03.5 on what the recording shows there.",
        summary: ["Added freeze fx-3, 0:02.0-0:03.5 on what the recording shows there.", "Revision 5; `undo` takes it back."] },
      { ...batch, id: "p-4", kind: "cuts", status: "pending", createdAt: at(3), reason: "The line is said again right after.",
        items: [
          { ...cut, id: "i-1", kind: "filler", text: "um", editedStartUs: 1_200_000, editedEndUs: 1_500_000 },
          { ...cut, id: "i-2", kind: "retake", text: "Today we cut the", reason: "Said in full right after", editedStartUs: 2_400_000, editedEndUs: 3_100_000 },
        ] },
      { ...batch, id: "p-3", kind: "edits", status: "rejected", createdAt: at(20), decidedAt: at(18), reason: "Move the music in to start with the title.", summary: ["~ A2 clip-7 0:00.0 → 0:01.0"] },
      { ...batch, id: "p-2", kind: "action", action: "silence", status: "undone", createdAt: at(40), decidedAt: at(35), reason: "Cut 3 pauses.", summary: ["Cut 3 pauses.", "Length 0:09.10 → 0:06.00.", "Revision 3; `undo` takes it back."] },
    ],
  };
}

let frame: Promise<ArrayBuffer> | undefined;

/** The preview's one picture, behind the 16-byte header (sequence 1, generation 0). */
async function previewFrame(after: number, waitMs: number): Promise<ArrayBuffer> {
  if (after >= 1) {
    // Nothing new: wait as the app would, so the preview does not spin.
    await new Promise((done) => setTimeout(done, Math.max(waitMs, 100)));
    return new ArrayBuffer(0);
  }
  frame ??= fetch(frameUrl).then((r) => r.arrayBuffer());
  const jpeg = new Uint8Array(await frame);
  const out = new Uint8Array(PREVIEW_FRAME_HEADER + jpeg.byteLength);
  new DataView(out.buffer).setBigUint64(0, 1n, true);
  out.set(jpeg, PREVIEW_FRAME_HEADER);
  return out.buffer;
}

/** The canned film-strip thumbnail nearest each time asked for. */
function thumbnails(timesUs: number[]): unknown[] {
  const canned = answers.project_clip_thumbnails as { timesUs: number[]; thumbnails: unknown[] };
  return timesUs.map((at) => {
    let best = 0;
    canned.timesUs.forEach((t, i) => {
      if (Math.abs(t - at) < Math.abs(canned.timesUs[best] - at)) best = i;
    });
    return canned.thumbnails[best];
  });
}

/** Five mouth noises in the canned microphone: one near words, one breath. */
function mouthNoises(key: string, config: unknown): unknown {
  const noise = (at: number, kind: string, ms: number, nearSpeech = false) => ({
    sourceStartUs: at,
    sourceEndUs: at + ms * 1000,
    startUs: at,
    endUs: at + ms * 1000,
    kind,
    contrastDb: 14,
    nearSpeech,
    count: 1,
    parts: [{ startUs: at, endUs: at + ms * 1000 }],
    muted: false,
  });
  return {
    key,
    revision: 1,
    config,
    guarded: true,
    diagnostics: [],
    noises: [
      noise(420_000, "click", 80),
      noise(1_190_000, "mouth", 120),
      noise(2_350_000, "breath", 410, true),
      noise(3_100_000, "knock", 60),
      noise(4_760_000, "mouth", 100),
    ],
  };
}

/** Notes for the agent (NOTE-1): one with a circle, one without, one whose moment was cut, one done. */
let notes: Array<Record<string, unknown>> = [
  { id: "n1", text: "Blur this name, it is a customer's", media: "recording", sourceUs: 1_000_000, editedUs: 1_000_000, mark: { shape: "circle", x: 0.3, y: 0.32, w: 0.2, h: 0.3 } },
  { id: "n2", text: "Too slow here, tighten it", media: "recording", sourceUs: 4_200_000, editedUs: 4_200_000 },
  { id: "n3", text: "Say what the button does", media: "recording", sourceUs: 2_300_000, editedUs: null },
  { id: "n4", text: "Zoom in on the menu", media: "recording", sourceUs: 3_000_000, editedUs: 3_000_000,
    closed: { by: "claude-code", did: "Added a 1.8x zoom on the menu from 0:03.0 to 0:04.5", at: "2026-12-23T10:00:00Z" } },
].map((n) => ({ createdAt: "2026-12-23T09:00:00Z", ...n }));

/** The note commands, kept while the page is open. */
function noteAnswer(cmd: string, args: Record<string, unknown>): unknown {
  const change = (part: Record<string, unknown>) => {
    notes = notes.map((n) => (n.id === args.id ? { ...n, ...part } : n));
  };
  if (cmd === "project_note_anchor") return { media: "recording", sourceUs: args.editedUs };
  if (cmd === "project_note_add") {
    const at = args.at as { sourceUs: number };
    notes = [...notes, { id: `n${notes.length + 1}`, ...at, text: args.text, ...(args.mark ? { mark: args.mark } : {}), createdAt: "2026-12-23T11:00:00Z", editedUs: at.sourceUs }];
  }
  if (cmd === "project_note_edit") change({ text: args.text });
  if (cmd === "project_note_close") change({ closed: args.done ? { at: "2026-12-23T11:00:00Z" } : undefined });
  if (cmd === "project_note_delete") notes = notes.filter((n) => n.id !== args.id);
  return structuredClone(notes);
}

/** What runs in the background (UI-26): two at work, one paused, one that failed. */
let jobs: Array<Record<string, unknown>> = [
  { id: 1, kind: "matte", title: "Blurring your background", why: "You are cut out of the camera picture so what is behind you can be blurred.", state: "running", fraction: 0.62, leftS: 64, canPause: true, canRetry: false },
  { id: 2, kind: "voice", title: "Cleaning up your voice", why: "For the noise, voice and mouth-click settings under Audio. Until it is done you hear the sound as recorded.", state: "paused", fraction: 0.3, canPause: true, canRetry: false },
  { id: 3, kind: "graphics", title: "Drawing graphic 3 of 7", why: "The preview shows a graphic once it is drawn.", state: "running", fraction: 0.35, detail: "Key point", leftS: 42, canPause: true, canRetry: false },
  { id: 4, kind: "transcribe", title: "Transcribing Voice 2", why: "The words are used for cuts, captions and chapters.", state: "failed", detail: "No connection to OpenRouter", canPause: false, canRetry: true },
];

function jobsAsk(id: number, ask: string) {
  if (ask === "cancel" || ask === "dismiss") jobs = jobs.filter((j) => j.id !== id);
  const state = { pause: "paused", resume: "running", again: "running" }[ask];
  if (state) jobs = jobs.map((j) => (j.id === id ? { ...j, state, detail: undefined } : j));
  return structuredClone(jobs);
}

/** Each video's YouTube package; the full video's was written by an agent. */
const packages: Record<string, Record<string, unknown>> = {
  video: {
    title: "I tested 5 GTA 6 myths so you don't have to",
    description: "Five things people say about GTA 6, tried one by one.\n\n0:00 Intro\n0:42 Myth 1\n2:10 Myth 2",
    tags: ["gta 6", "gta 6 myths", "the aero"],
    aiDisclosure: false,
    agentSet: ["title", "description", "tags"],
  },
  "clip-0": {
    title: "Three stunt tries, one landing",
    description: "The stunt from the GTA 6 myths video, three tries.",
    tags: ["gta 6", "gta 6 stunts", "the aero"],
    aiDisclosure: false,
    captions: { instagram: "Third try lands it 🚗 #gta6 #theaero" },
  },
};

function packageOf(target: string, next?: object) {
  if (next) packages[target] = { ...(next as Record<string, unknown>), agentSet: [] };
  const p = packages[target] ?? { title: "", description: "", tags: [], aiDisclosure: false };
  const uploads = [...(posted[target] ?? [])].reverse();
  // The video is spoken in Greek (SUB-1): English subtitles until the user makes them.
  const english = target === "video" ? { spoken: "Greek", lines: 214, missing: englishMade ? 0 : 214, made: englishMade } : undefined;
  return { target, package: structuredClone(p), thumbnailData: target === "video" ? frameUrl : undefined, problem: p.title ? undefined : "It needs a title", uploads, english };
}

/** English subtitles made once (SUB-1), as `publish_english` answers. */
let englishMade = false;
function makeEnglish(target: string) {
  const p = (packages[target] ??= { title: "", description: "", tags: [], aiDisclosure: false }) as Record<string, unknown>;
  const titled = !p.english;
  if (titled) p.english = { title: "GTA 6: How big is the map, really?", description: "The GTA 6 map next to GTA 5's, from the trailers.\n\n0:00 Start\n0:42 Vice City\n2:10 The Keys" };
  englishMade = true;
  return { view: packageOf(target), translated: 214, kept: 0, titled, model: "openai/gpt-6-luna", costUsd: 0.006 };
}

/** Posts sent from the Upload step (STU-10), answered as Zernio would. */
const posted: Record<string, object[]> = {};
function postTo(target: string, place: string, release: { kind: string }) {
  const at = new Date().toISOString();
  const status = release.kind === "draft" ? "draft" : release.kind === "scheduled" ? "scheduled" : "published";
  const upload = {
    id: `u-${posted[target]?.length ?? 0}-${place}`, target, place, file: "", title: "", channel: "", release, attemptedAt: at, status, postId: `p-${place}`,
    ...(place === "youtube" ? { youtubeId: "abcdefghijk", ...(release.kind === "private" ? { visibility: "private" } : {}) } : { link: `https://www.${place}.com/@theaero/video/1` }),
    // SUB-1: a Greek video's English title goes on as a Zernio job after the post.
    ...(place === "youtube" && (packages[target] as { english?: object } | undefined)?.english ? { spoken: "el", english: "Zernio is adding it: press Refresh in a minute" } : {}),
  };
  (posted[target] ??= []).push(upload);
  return upload;
}

/** Each place's check (STU-10), as `publish/places.rs` makes it. */
function checksOf(target: string, release: { kind: string }) {
  const p = (packages[target] ?? { title: "", tags: [] }) as { title: string; tags: string[]; captions?: Record<string, string> };
  const made = [p.title, p.tags.slice(0, 5).map((t) => `#${t.replace(/\s+/g, "")}`).join(" ")].filter(Boolean).join("\n\n");
  const caption = (place: string) => p.captions?.[place]?.trim() || made;
  return [
    { place: "youtube", caption: "", captionMade: false, problems: p.title ? [] : ["Give it a title"], notes: [] },
    {
      place: "tiktok", caption: caption("tiktok"), captionMade: !p.captions?.tiktok, problems: [],
      notes: release.kind === "private" ? ["TikTok business accounts can't post privately: it goes to your TikTok inbox as a draft, and you post it from the TikTok app"] : [],
    },
    {
      place: "instagram", caption: caption("instagram"), captionMade: !p.captions?.instagram,
      problems: release.kind === "private" ? ["Instagram has no private posts: schedule it, or keep it as a draft in Zernio"] : [], notes: [],
    },
  ];
}

/** The Thumbnails page (PUB-3): three pictures, none chosen yet; drawing adds another. */
type SamplePhoto = { id: string; file: string; label: string; added: string; kind: string; topic?: string; sheet?: string };
let photos: SamplePhoto[] = [
  { id: "my-face-smiling", file: "my-face-smiling.jpg", label: "My face, smiling", added: "2026-12-09T10:00:00Z", kind: "thing", topic: "Me" },
  { id: "aeroshoot-logo", file: "aeroshoot-logo.png", label: "AeroShoot logo", added: "2026-12-09T10:01:00Z", kind: "thing" },
  { id: "gta-6-map", file: "gta-6-map.jpg", label: "GameTalk: The GTA 6 map is bigger than you think", added: "2026-12-25T10:00:00Z", kind: "look" },
  { id: "big-yellow-words", file: "big-yellow-words.jpg", label: "Big yellow words", added: "2026-12-26T10:00:00Z", kind: "look", topic: "GTA 6" },
];
const PHOTO_PICTURES: Record<string, string> = { "my-face-smiling": quote1, "aeroshoot-logo": keyPoint0, "big-yellow-words": quote3, "gta-6-map": keyPoint2 };
const DRAWN = [frameUrl, keyPoint2, quote2];
const drawingOf = (number: number, kind: string, about: object = {}) => ({
  id: `video-${number}`, target: "video", number, kind, at: "2026-12-26T10:00:00Z", inUse: false,
  about: { asked: "", words: "", pictures: [], notes: [], ...about },
});
let drawings = [
  drawingOf(3, "changed", { asked: "Bigger car, my face on the left", from: "video-2", costUsd: 0.04 }),
  drawingOf(2, "drawn", { words: "5 MYTHS", asked: "Me in front of a burning car", costUsd: 0.04 }),
  drawingOf(1, "frame"),
];
let removedDrawing: (typeof drawings)[number] | undefined;

function photoAdded(id: string, label: string, kind: string, picture: string, sheet?: string) {
  const had = photos.find((p) => p.id === id);
  if (had) return had;
  const photo = { id, file: `${id}.jpg`, label, added: new Date().toISOString(), kind, sheet };
  PHOTO_PICTURES[id] = picture;
  photos = [...photos, photo];
  return photo;
}

function thumbnailAnswer(cmd: string, args: Record<string, unknown>): unknown {
  const id = args.id as string | null;
  const add = (kind: string, about: object = {}) => {
    const next = drawingOf(Math.max(0, ...drawings.map((d) => d.number)) + 1, kind, about);
    drawings = [next, ...drawings];
    return next.id;
  };
  if (cmd === "thumbnail_improve") {
    const ask = args.ask as { from: string | null; fromPhoto: string | null };
    const brief = ask.from || ask.fromPhoto
      ? "Make the car about twice as large, filling the right half. Keep the rest of @1 as it is."
      : "@1, close and shocked, fills the left third and looks at the car. Behind him a sports car burns in the middle of a palm-lined street at sunset, with sparks and smoke. Warm orange light on the face, dark sky above, and clear space at the top right for the words.";
    return { brief, by: "openrouter/sample", costUsd: 0.001 };
  }
  if (cmd === "thumbnail_save") return photoAdded(`saved-${id}`, String(args.label), "look", DRAWN[(Number(id?.split("-").pop()) - 1) % DRAWN.length]);
  if (cmd === "thumbnail_picture") return DRAWN[(Number(id?.split("-").pop()) - 1) % DRAWN.length];
  if (cmd === "thumbnail_add_file") return add("picture");
  if (cmd === "thumbnail_add_frame") return add("frame");
  if (cmd === "thumbnail_draw") {
    const ask = args.ask as { brief: string; words: string; from: string | null; fromPhoto: string | null; count: number };
    const about = { asked: ask.brief, words: ask.words, costUsd: 0.04, from: ask.from ?? undefined, fromPhoto: ask.fromPhoto ?? undefined };
    return { made: Array.from({ length: ask.count }, () => add(ask.from || ask.fromPhoto ? "changed" : "drawn", about)), failed: [] };
  }
  if (cmd === "thumbnail_use") drawings = drawings.map((d) => ({ ...d, inUse: d.id === id }));
  if (cmd === "thumbnail_remove") {
    removedDrawing = drawings.find((d) => d.id === id);
    drawings = drawings.filter((d) => d.id !== id);
  }
  if (cmd === "thumbnail_restore" && removedDrawing) {
    drawings = [...drawings, removedDrawing].sort((a, b) => b.number - a.number);
    removedDrawing = undefined;
  }
  return { target: "video", drawings: structuredClone(drawings), title: packages.video.title, style: "App", canDraw: true, priceUsd: 0.04 };
}

/** The videos of the channel a link in Grab lists. */
const CHANNEL_TITLES = ["I drove across the whole map", "Every secret in the new city", "I tried the hardest heist", "100 days in the desert", "The fastest car in the game", "Breaking every rule for 24 hours", "I found the hidden island", "Racing a plane with a bike"];

export function answer(cmd: string, args: Record<string, unknown>): unknown {
  if (cmd.startsWith("thumbnail_")) return thumbnailAnswer(cmd, args);
  // A clip edited on its own still plays words cut from the video since (DRIFT-1).
  if (cmd === "project_check" && args.shortId) {
    return {
      durationUs: 6000000,
      revision: 1,
      findings: [
        {
          id: "short_drift-2000",
          kind: "short_drift",
          severity: "warning",
          title: "3 words you cut from the video still play here",
          detail: "This short has its own edit, so cuts made in the video since don't reach it. The first is at 0:02.0. Cut them here too, or keep them if they belong in the short.",
          startUs: 2000000,
          endUs: 3500000,
          fixLabel: "Cut them here too",
        },
      ],
    };
  }
  if (cmd === "photo_add_link") {
    const video = /[\w-]{11}(?=$|[?&])/.exec(String(args.url))?.[0];
    if (!video) throw "Paste the link of a YouTube video";
    const fromChannel = CHANNEL_TITLES[Number(/^sample(\d)/.exec(video)?.[1] ?? NaN)];
    return photoAdded(`grabbed-${video.toLowerCase()}`, `Sample Channel: ${fromChannel ?? "I drove across the whole map"}`, "look", quote2);
  }
  if (cmd === "photo_channel") {
    return {
      name: "Sample Channel",
      videos: CHANNEL_TITLES.map((title, i) => ({ id: `sample${i}abcd`.slice(0, 11), title, published: `2026-12-${String(24 - i * 3).padStart(2, "0")}T17:00:00+00:00`, views: Math.round(2_400_000 / (i + 1)), preview: [quote0, quote1, quote2, quote3][i % 4] })),
    };
  }
  if (cmd === "photo_change") {
    const from = photos.find((p) => p.id === args.id);
    return photoAdded(`changed-${photos.length}`, `${from?.label}, ${String(args.words)}`, from?.kind ?? "thing", quote2);
  }
  if (cmd === "photo_remove") {
    const gone = photos.find((p) => p.id === args.id);
    photos = photos.filter((p) => p.id !== args.id);
    return gone;
  }
  if (cmd === "photo_add") return photoAdded(`added-${String(args.path).replace(/\W+/g, "-").toLowerCase()}`, String(args.label), String(args.kind), quote1);
  if (cmd === "photo_sheet") {
    const { name } = args.ask as { name: string };
    return photoAdded(`sheet-${photos.length}`, `${name}, character sheet`, "thing", quote2, name);
  }
  if (cmd === "character_from_sheet") return { ...CHARACTERS[0], name: photos.find((p) => p.id === args.id)?.sheet };
  if (cmd === "photo_save_as") return true;
  if (cmd === "photo_picture") return PHOTO_PICTURES[String(args.id)] ?? frameUrl;
  if (cmd === "home_videos") return structuredClone(HOME_VIDEOS);
  if (cmd === "find_everywhere") {
    // FIND-1: what a search for "settings" finds over Home's videos and the recordings.
    const at = (name: string) => `/home/george/AeroEdits/${name}`;
    const hits = [
      { kind: "said", path: at("Claude Code from your phone"), name: "Claude Code from your phone", project: true, atUs: 312_000_000, sourceUs: 340_000_000, text: "…so now open the [settings] and turn on remote…", exact: true },
      { kind: "window", path: at("Claude Code from your phone"), name: "Claude Code from your phone", project: true, atUs: 318_000_000, sourceUs: 346_000_000, text: "Settings in front for 42 s", exact: true },
      { kind: "click", path: at("Claude Code from your phone"), name: "Claude Code from your phone", project: true, atUs: 321_000_000, sourceUs: 349_000_000, text: "6 clicks in Settings", exact: true },
      { kind: "said", path: at("Build an agent that books meetings"), name: "Build an agent that books meetings", project: true, atUs: 64_000_000, sourceUs: 71_000_000, text: "…the calendar [settings] page, where the…", exact: true, status: "cut" },
      { kind: "window", path: "/home/george/Documents/AeroShootRec/Wi-Fi fix.aero", name: "Wi-Fi fix", project: false, atUs: 12_000_000, sourceUs: 12_000_000, text: "Settings in front for 1 min 5 s", exact: true },
      { kind: "said", path: at("Smoke"), name: "Smoke", project: true, atUs: 2_400_000, sourceUs: 2_400_000, text: "…check the [setting] for the…", exact: false },
    ].filter((hit) => hit.text.toLowerCase().includes(String(args.query).toLowerCase().slice(0, 5)));
    return { hits, total: hits.length, projects: 7, recordings: 2, notTranscribed: ["How your heart valves work", "Rob every bank", "Wi-Fi fix"] };
  }
  if (cmd === "live_plan_create") {
    const made = video(String(args.title), "idea", 0, { stream: args.plan, channel: args.channel ?? undefined });
    HOME_VIDEOS.push(made);
    return structuredClone(made);
  }
  if (cmd === "live_plan_save") {
    const kept = HOME_VIDEOS.find((v) => v.path === args.path);
    if (kept) Object.assign(kept, { stream: args.plan });
    return structuredClone(kept);
  }
  if (cmd === "channels_list") return structuredClone(channels);
  if (cmd === "channel_save") return channelSave(args.channel as (typeof channels)[number]);
  if (cmd === "channel_name_answer") {
    channels = channels.map((c) => {
      if (c.id !== args.id || !c.namesWaiting) return c;
      const ask = c.namesWaiting.find((w) => w.name === args.name);
      if (!ask) throw new Error("That name is not waiting any more");
      return {
        ...c,
        namesWaiting: c.namesWaiting.filter((w) => w !== ask),
        names: args.yes ? [...c.names, ask.name] : c.names,
        namesRefused: args.yes ? c.namesRefused : [...c.namesRefused, ask.name],
      };
    });
    return structuredClone(channels);
  }
  if (cmd === "channel_remove") {
    channels = channels.filter((c) => c.id !== args.id);
    return structuredClone(channels);
  }
  if (cmd === "project_channel_set") {
    const found = HOME_VIDEOS.find((v) => v.path === args.path) as { channel?: string } | undefined;
    if (found) found.channel = (args.channel as string | null) ?? undefined;
    return null;
  }
  if (cmd === "recordings_list") return structuredClone(RECORDING_FILES);
  if (cmd === "recorder_view" || cmd === "recorder_connect") return recorderView();
  if (cmd === "recorder_ask") return recorderAnswer(String((args.request as { cmd: string }).cmd));
  if (cmd === "recorder_let_go" || cmd === "recorder_open") return null;
  // The 10-second check (TRY-1): two seconds here, and a quiet mic with a head cut off at the top.
  if (cmd === "recording_try_plan") return { folder: "/tmp/AeroEdits 10-second check", seconds: 2 };
  if (cmd === "recording_try_check")
    return {
      problems: [
        { id: "quiet", what: "The mic is too quiet: your voice is at -34 dB, it should be near -18 dB.", fix: "Move the mic closer, or raise Microphone level in More settings by about 16 dB." },
        { id: "headCut", what: "Your head is cut off at the top.", fix: "Tilt the camera down a little, or sit lower, so there is a little room above your head." },
      ],
      good: ["The room is quiet."],
      notChecked: [],
    };
  if (cmd === "home_picture") return HOME_PICTURES[String(args.path).split("/").pop() ?? ""] ?? null;
  if (cmd === "detect_mouth_noises") return mouthNoises(String(args.key ?? ""), args.config ?? null);
  if (cmd === "short_preview_frame") return fetch(frameUrl).then((r) => r.arrayBuffer());
  if (cmd === "preview_frame") return previewFrame(Number(args.after ?? 0), Number(args.waitMs ?? 0));
  if (cmd === "project_clip_thumbnails") return thumbnails((args.timesUs as number[]) ?? []);
  if (cmd === "pick_project_folder") return PROJECT_PATH;
  // The engine marks the preview available once it has drawn a frame; here one is always ready.
  if (cmd === "playback_seek") playheadUs = Number(args.editedUs ?? 0);
  if (cmd === "playback_compare") return { ...(answers.playback_status as object), previewAvailable: true, positionUs: playheadUs };
  if (cmd === "playback_status" || cmd === "playback_seek")
    return { ...(answers.playback_status as object), previewAvailable: true, positionUs: playheadUs };
  if (cmd === "mcp_status") return agentStatus();
  if (cmd === "project_plan_steps") return { projectHandle: args.projectHandle, items: agentScene === "off" ? [] : PLAN };
  if (cmd === "export_deliveries") return [CHECKED_EXPORT, CLIP_EXPORT];
  if (cmd === "export_changes") return CHANGES;
  if (cmd === "publish_viewers" || cmd === "publish_viewers_fetch") return VIEWERS;
  if (cmd === "project_history") return { ...structuredClone(HISTORY), projectHandle: args.projectHandle };
  if (cmd === "graphic_live_waiting") return [];
  if (cmd === "export_playable") return null;
  if (cmd === "jobs_list") return structuredClone(jobs);
  if (cmd === "jobs_ask") return jobsAsk(Number(args.id), String(args.ask));
  if (cmd === "publish_english") return makeEnglish(String(args.target));
  if (cmd === "publish_package" || cmd === "publish_package_save") return packageOf(String(args.target), args.package as object | undefined);
  if (cmd === "project_sequence_edit" && (args.edit as { kind: string }).kind === "setColour") {
    const edit = args.edit as { clipIds: string[]; grade: object | null };
    const opened = structuredClone(project()) as unknown as { revision: number; sequence: { tracks: { clips: { id: string; grade?: object }[] }[] } };
    for (const clip of opened.sequence.tracks.flatMap((t) => t.clips)) {
      if (edit.clipIds.includes(clip.id)) clip.grade = edit.grade ?? undefined;
    }
    opened.revision = Number(args.expectedRevision) + 1;
    return opened;
  }
  // Deleting leaves the hole, so the gap menu can be shot; closing it answers with the whole project again.
  if (cmd === "project_sequence_edit" && (args.edit as { kind: string }).kind === "delete") {
    const edit = args.edit as { clipIds: string[] };
    const opened = structuredClone(project()) as unknown as { revision: number; sequence: { tracks: { clips: { id: string }[] }[] } };
    for (const track of opened.sequence.tracks) track.clips = track.clips.filter((c) => !edit.clipIds.includes(c.id));
    opened.revision = Number(args.expectedRevision) + 1;
    return opened;
  }
  if (cmd === "project_sequence_edit" && (args.edit as { kind: string }).kind === "closeGaps")
    return { ...(project() as object), revision: Number(args.expectedRevision) + 1 };
  // A layout setting changed (LAY-8): the rules and the movement as set.
  if (cmd === "project_layouts_change" && (args.change as { op: string }).op === "settings") {
    const { op: _op, ...set } = args.change as { op: string };
    const opened = structuredClone(project()) as unknown as { revision: number; layouts: object };
    opened.layouts = { ...opened.layouts, ...set };
    opened.revision = Number(args.expectedRevision) + 1;
    return opened;
  }
  if (cmd === "graphic_live_close") return null;
  if (cmd === "clip_colour") {
    const grade = { exposure: 0, contrast: 0, saturation: 0, warmth: 0, tint: 0, lut: "", lutAmount: 1 };
    return { grade: args.from === "look" ? grade : { ...grade, exposure: 0.35, warmth: 0.2 }, balanced: true };
  }
  if (cmd === "camera_colour") return { exposure: 0.4, contrast: 0.12, warmth: -0.35, tint: 0.1, balanced: true };
  if (cmd === "project_script") return "# Intro\nToday we build an agent that books meetings. [show the app]\n\nFirst you open the settings page. Then paste your key there.";
  if (cmd === "project_script_save") return null;
  if (cmd === "project_notes" || cmd.startsWith("project_note_")) return noteAnswer(cmd, args);
  if (cmd === "presets") return presets();
  if (cmd === "faceless_list") return structuredClone(FACELESS_LIST);
  if (cmd === "faceless_made" || cmd === "faceless_watchlist") return [];
  if (cmd === "faceless_ideas") return { profile: "Aero", about: "AI news", stories: 0, ideas: [] };
  if (cmd === "styles") return styles();
  if (cmd === "suggestions" || cmd === "suggestion_accept" || cmd === "suggestion_skip") return suggestionAnswer(cmd, args);
  if (cmd === "graphics_templates") return TEMPLATES;
  if (cmd === "graphics_runtime_status") return RUNTIME;
  if (cmd === "graphics_library") return [];
  if (cmd === "project_graphics_list") return [{ ...structuredClone(GRAPHIC), clips: [["gc1", 1_000_000, 2_000_000]] }];
  if (cmd === "project_graphic_get") return structuredClone(GRAPHIC);
  // The frame under the graphic: its drawn card.
  if (cmd === "project_frame_thumbnail") return keyPoint1;
  if (cmd === "style_stills") return styleStills(String(args.name));
  // A part playing: its drawn stills as one-frame samples.
  if (cmd === "style_play") return stylePlay(String(args.name), String(args.part));
  if (cmd === "meme_library_preview") return "";
  if (cmd === "graphic_card") return { key: String(args.id), frames: CARDS[String(args.id)] ?? [frameUrl], stale: false };
  if (cmd === "graphic_cards_drawn") return {};
  if (cmd === "detect_silence" || cmd === "detect_non_speech_gaps") return silences(String(args.trackId ?? "speech"));
  // The Style panel: no graphics plan their look in line in the canned project.
  if (cmd === "graphics_in_line_plan") return [];
  // The photo library (PUB-1, PUB-3): two things and a style to copy.
  if (cmd === "photos_list") return structuredClone(photos);
  // Settings › Characters (GEN-2): a cast of three, two with look pictures.
  if (cmd === "characters_list") return structuredClone(CHARACTERS);
  if (cmd === "character_pictures") {
    const c = CHARACTERS.find((x) => x.id === args.id);
    return (c?.looks ?? []).map((file, i) => ({ file, src: [keyPoint0, quote1, keyPoint2][i % 3] }));
  }
  if (cmd === "character_save") return { ...(CHARACTERS.find((x) => x.id === args.id) ?? CHARACTERS[0]), ...args };
  if (cmd === "pick_look_pictures") return ["C:/Pictures/front.png", "C:/Pictures/back view.png"];
  if (cmd === "character_voices") return structuredClone(VOICE_CHOICES);
  if (cmd === "project_zoom_suggestions")
    return { ...(answers.project_zoom_suggestions as object), diagnostics: [], suggestions: structuredClone(ZOOM_SUGGESTIONS) };
  // Ideas (TRK-5): a live refresh of the GTA 6 profile, 27 Dec, with five ideas an agent kept.
  // A starter niche added from the Niche list (TRK-7): Stickman stories, refreshed 27 Dec, no ideas yet.
  if (cmd === "ideas_add_niche" || (cmd === "ideas_page" && args.profile === "stickman")) {
    const gta = ideasPage as unknown as { profiles: unknown[]; starters: { slug: string }[] };
    gta.profiles = stickmanData.profiles;
    gta.starters = gta.starters.filter((p) => p.slug !== "stickman");
    return structuredClone(stickmanData);
  }
  if (cmd === "ideas_page") return structuredClone(ideasPage);
  if (cmd === "ideas_refresh") return "Read 18 channels in 11 s: 1,089 videos, 405 of them shorts.";
  if (cmd === "idea_status") {
    ideasPage.ideas = ideasPage.ideas.map((i) => (i.title === args.title ? { ...i, status: String(args.status) } : i));
    return structuredClone(ideasPage);
  }
  // The Record page's checklist (STU-6): the idea "Make it" made, ticked off here.
  if (cmd === "idea_make") {
    const idea = (ideasData as unknown as { ideas: { title: string; format?: string; why: string; record: string[]; length: string; sources: { id: string }[] }[] }).ideas.find((i) => i.title === args.title);
    madeIdea = idea ? { ...idea, profile: "gta6", sources: idea.sources.map((v) => v.id), done: [] } : null;
  }
  if (cmd === "project_idea") return structuredClone(madeIdea);
  if (cmd === "project_idea_tick" && madeIdea) {
    const index = Number(args.index);
    madeIdea.done = [...madeIdea.done.filter((i) => i !== index), ...(args.done ? [index] : [])].sort((a, b) => a - b);
    return structuredClone(madeIdea);
  }
  const name = SAME_AS[cmd] ?? cmd;
  if (name === "open_project" || cmd === "idea_make") return project();
  if (cmd === "project_export_set") {
    formatAsked = false;
    return { ...(project() as object), export: args.export ?? args.exportPreferences, revision: Number(args.expectedRevision) + 1 };
  }
  // The Clips tab (GAM-1): a clip opens as the project with a 9:16 frame; its tools answer the project as it was.
  if (["project_clip_frame", "project_clip_stack", "project_current"].includes(cmd)) return project();
  if (cmd === "project_parts_place")
    return {
      project: { ...(project() as object), revision: Number(args.expectedRevision) + 1 },
      parts: [
        {
          label: "Μύθος #3",
          title: "Υπάρχει τέρας στη λίμνη",
          atUs: 200_000,
          pieces: ["opener", "card", "build-up", "riser", "verdict busted", "chapter"].map((name) => ({ name, atUs: 200_000, kept: false })),
          notes: [],
        },
        {
          label: "Μύθος #4",
          title: "Τα τρένα σταματάνε",
          atUs: 3_800_000,
          pieces: ["opener", "chapter"].map((name) => ({ name, atUs: 3_800_000, kept: false })),
          notes: ["no card: only 0.9 s between its opening and the next part"],
        },
      ],
      notes: [],
    };
  if (cmd === "project_short_view") {
    const project = structuredClone(answers.open_project as { layout: object });
    // Named as the short it is, as the app does: the page asks again for a view that is not.
    return { ...project, shortView: args.shortId, layout: { ...project.layout, aspectRatio: "9:16" }, shorts: structuredClone(CLIPS) };
  }
  if (cmd === "playback_play_range")
    return { ...(answers.playback_status as object), previewAvailable: true, state: "playing", positionUs: Number(args.startUs ?? 0) };
  if (cmd === "playback_focus_short") return { ...(answers.playback_status as object), previewAvailable: true };
  if (cmd === "project_face_tracks") return [];
  // Settings › Accounts: one channel connected, no Treg, Pexels or Pixabay key.
  if (cmd === "publish_accounts")
    return {
      connected: true, channel: "c1", channels: [{ id: "c1", place: "youtube", name: "The Aero", active: true }],
      others: [{ id: "t1", place: "tiktok", name: "@theaero", active: true }, { id: "i1", place: "instagram", name: "@theaero.gr", active: true, trouble: instagramTrouble }],
      picked: { tiktok: "t1", instagram: "i1" }, dashboard: "https://zernio.com/dashboard",
    };
  if (cmd === "publish_checks") return checksOf(String(args.target), args.release as { kind: string });
  if (cmd === "publish_refresh") {
    const u = Object.values(posted).flat().find((x) => (x as { id: string }).id === args.id) as Record<string, unknown> | undefined;
    if (u?.english) u.english = "sent";
    return u;
  }
  if (cmd === "publish_upload") return postTo(String(args.target), String(args.place ?? "youtube"), args.release as { kind: string });
  if (cmd === "publish_set_account") return null;
  if (cmd === "treg_key_source" || cmd === "pexels_key_source" || cmd === "pixabay_key_source") return null;
  if (name === "proposals_list") return proposals();
  if (name in answers) return structuredClone(answers[name]);
  if (QUIET.has(cmd)) return null;
  return undefined;
}

/** Settings › Suggestions (LOOP-1): three found across videos, one decided already. */
const SUGGESTIONS: SuggestionsView = {
  waiting: [
    {
      id: "s-2",
      kind: "preset",
      name: "Tutorial",
      set: { values: { captions: { maxWords: 3 } } },
      lines: ["Captions › max words: 5 → 3"],
      why: "You changed this in 3 videos made with Tutorial.",
      projects: ["Agent booking demo", "Keys and settings", "Deploy in 5 minutes"],
      by: "app",
      state: "waiting",
      createdAt: "2026-12-27T08:10:00Z",
    },
    {
      id: "s-3",
      kind: "preset",
      name: "Tutorial",
      rule: "Keep \"so\" when it starts a sentence",
      lines: ["Add to the rules: Keep \"so\" when it starts a sentence"],
      why: "Filler cuts of \"so\" at a sentence start were rejected 6 times in 3 videos.",
      projects: [],
      by: "claude-code",
      state: "waiting",
      createdAt: "2026-12-27T08:12:00Z",
    },
    {
      id: "s-4",
      kind: "style",
      name: "Gaming neon",
      set: { parts: { motion: "calm" } },
      lines: ["Parts › motion: \"snappy\" → \"calm\""],
      why: "Graphics' entrances were slowed by hand in 2 videos.",
      projects: [],
      by: "claude-code",
      state: "waiting",
      createdAt: "2026-12-27T08:13:00Z",
    },
  ],
  decided: [
    {
      id: "s-1",
      kind: "preset",
      name: "Tutorial",
      lines: ["Layout › padding: 0.05 → 0"],
      why: "You changed this in 2 videos made with Tutorial.",
      projects: ["Agent booking demo", "Keys and settings"],
      by: "app",
      state: "accepted",
      createdAt: "2026-12-20T09:00:00Z",
      decidedAt: "2026-12-20T09:05:00Z",
      savedIn: "My tutorial",
    },
  ],
  projects: 7,
};
let suggestionsNow = structuredClone(SUGGESTIONS);

function suggestionAnswer(cmd: string, args: Record<string, unknown> | undefined) {
  if (cmd === "suggestions") return structuredClone(suggestionsNow);
  const id = String(args?.id ?? "");
  const found = suggestionsNow.waiting.find((s) => s.id === id);
  if (!found) throw new Error(`No suggestion ${id}`);
  suggestionsNow.waiting = suggestionsNow.waiting.filter((s) => s.id !== id);
  const decided: Suggestion = { ...found, state: cmd === "suggestion_accept" ? "accepted" : "skipped", decidedAt: "2026-12-27T08:20:00Z", savedIn: cmd === "suggestion_accept" ? found.name : undefined };
  suggestionsNow.decided = [decided, ...suggestionsNow.decided];
  return { ...structuredClone(suggestionsNow), projects: 0 };
}

import { useSaveStatusStore } from "../stores/saveStatusStore";
import {
  LiveGraphicPage,
  LiveGraphicWaiting,
  BackgroundJob,
  JobAsk,
  CheckFinding,
  CheckReport,
  PresetVersion,
  PresetWorkflow,
  OpenedProject,
  IdeaStatus,
  IdeasPage,
  ProjectIdea,
  FindResults,
  HomeVideo,
  StudioChannel,
  RecorderView,
  TryPlan,
  TryReport,
  RecordingFile,
  StreamPlan,
  ColorSet,
  PublishAccounts,
  PublishCheck,
  PublishPlace,
  PublishPackage,
  PublishPackageView,
  EnglishMade,
  PublishRelease,
  PublishUpload,
  ThumbnailGenerated,
  Channel,
  Photo,
  PhotoKind,
  SheetAsk,
  ThumbnailDrawAsk,
  ImprovedBrief,
  ThumbnailDrew,
  ThumbnailStudio,
  CharacterView,
  VoiceChoice,
  LookPicture,
  FacelessCreated,
  FacelessDiscovered,
  FacelessDossier,
  FacelessScriptView,
  FacelessVoice,
  FacelessVoiceResult,
  FacelessVisuals,
  FacelessVisualsResult,
  FacelessEditorial,
  FacelessCandidate,
  FacelessWatched,
  TregKeyword,
  FacelessFormat,
  FacelessIdeas,
  FacelessMade,
  FacelessProduction,
  WaveformOverview,
  FaceTrackStatus,
  PlaybackStatus,
  JoinMark,
  JoinsView,
  NoteAnchor,
  NoteMark,
  NoteView,
  Licence,
  SearchResults,
  PreviewQuality,
  PreviewStatus,
  SequenceEdit,
  PreviewViewport,
  PreviewHitMode,
  ClipColour,
  ColourFrom,
  MeasuredColour,
  ExportFileKind,
  ExportSettings,
  ExportStatus,
  SilenceConfig,
  SilenceDetectionResult,
  NoiseScan,
  SourceSpan,
  TranscriptGapConfig,
  TranscriptDependency,
  ZoomGeneration,
  ZoomConfig,
  ZoomSettings,
  ProjectZoom,
  ManualZoomInput,
  FavouriteLayout,
  Layout,
  LayoutChange,
  LayoutPick,
  PickSettings,
  EditLayout,
  AudioSettings,
  CaptionSettings,
  TranscriptCutSuggestion,
  AiProvider,
  Chapter,
  PartInput,
  PartsPlaced,
  Marker,
  SpendView,
  Short,
  ScreenFraming,
  StackPart,
  ShortLayout,
  AiSettings,
  FillerEngine,
  AiSettingsView,
  McpApp,
  McpSkillHome,
  McpStatus,
  ProposalOutcome,
  ProposalsView,
  HistoryView,
  CheckpointRestoreOutcome,
  TranscriptRunResult,
  TranscriptSettings,
  TranscriptSettingsView,
  TranscriptView,
  Role,
  CaptionEdit,
  CaptionTrackView,
  SoundEffect,
  GraphicCreated,
  GraphicListed,
  GraphicSlot,
  GraphicsRuntimeStatus,
  PlanSteps,
  GraphicTemplate,
  GraphicUpdated,
  GraphicView,
  CleanupSettings,
  ExportPreferences,
  LookBoard,
  LookStill,
  StyleStills,
  StyleMoving,
  StylePlayPart,
  GraphicCard,
  PresetInput,
  PresetPart,
  PresetsView,
  ToolGroup,
  PresetRunPlan,
  DeliveryView,
  ExportChangesView,
  ViewersView,
  StyleRequest,
  GraphicVersioned,
  PresetView,
  Style,
  StyleInput,
  StyleExported,
  StyleImported,
  StylesView,
  StyleView,
  SuggestionsView,
  InLinePlan,
  GraphicLibraryItem,
  GraphicLibrarySave,
  GraphicLibrarySaved,
  TakeShortMade,
  FootageChange,
  ShortGraphicFrom,
  ImageLibraryView,
  LibraryMeme,
  LibrarySound,
  SoundPlaced,
  LibraryTrack,
  MusicPlaced,
  EffectArea,
  EffectAt,
  EffectKind,
  ScreenEffect,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    __TAURI__?: unknown;
  }
}

export const isTauriEnvironment = (): boolean => {
  return typeof window !== "undefined" && (Boolean(window.__TAURI_INTERNALS__) || Boolean(window.__TAURI__));
};

/** Calls not answered yet, by their number: closing the window waits for the ones it started. */
const unanswered = new Set<number>();
let lastCall = 0;
export const callsStarted = () => lastCall;
/** How many calls started after number `call` are not answered yet. */
export const callsAfter = (call: number) => [...unanswered].filter((n) => n > call).length;

async function invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriEnvironment()) {
    throw new Error(`${cmd} requires the desktop app.`);
  }
  // Edits carry the revision they expect; their answer means the project was written.
  const edit = !!args && "expectedRevision" in args;
  const status = useSaveStatusStore.getState();
  if (edit) status.begin();
  const call = ++lastCall;
  unanswered.add(call);
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const result = await invoke<T>(cmd, args);
    if (edit) useSaveStatusStore.getState().succeed();
    return result;
  } catch (err) {
    console.warn(`[Tauri IPC] Failed invoking ${cmd}:`, err);
    if (edit) useSaveStatusStore.getState().fail(String(err));
    throw err;
  } finally {
    unanswered.delete(call);
  }
}

/** The short whose own timeline is edited (the Shorts workspace), or none: the video. */
let editTarget: string | null = null;
export const setEditTarget = (shortId: string | null) => {
  editTarget = shortId;
};
export const currentEditTarget = () => editTarget;

/** Bytes before the JPEG in a `previewFrame`: its sequence number and playback generation. */
export const PREVIEW_FRAME_HEADER = 16;

// One wrapper per command registered in src-tauri/src/lib.rs.
export const api = {
  openProject: (path: string) => invokeTauri<OpenedProject>("open_project", { path }),
  /** Home's videos, each with its stage; `recent` adds projects kept outside the usual folders. */
  homeVideos: (recent: string[]) => invokeTauri<HomeVideo[]>("home_videos", { recent }),
  /** Every project and recording searched by what was said, the program in front and clicks (FIND-1). */
  findEverywhere: (query: string, recent: string[]) => invokeTauri<FindResults>("find_everywhere", { query, recent }),
  /** The channels; the first read writes The Aero and Aero. */
  channelsList: () => invokeTauri<StudioChannel[]>("channels_list"),
  /** Adds a channel (empty id) or changes one; returns them all. */
  channelSave: (channel: StudioChannel) => invokeTauri<StudioChannel[]>("channel_save", { channel }),
  /** The user's answer to a name waiting on a channel's names list: yes adds it, no is never asked again. */
  channelNameAnswer: (id: string, name: string, yes: boolean) =>
    invokeTauri<StudioChannel[]>("channel_name_answer", { id, name, yes }),
  /** Removes a channel; its videos stay, with no channel. */
  channelRemove: (id: string) => invokeTauri<StudioChannel[]>("channel_remove", { id }),
  /** Puts the video in `path` in a channel, or in none. Its look stays as it is. */
  projectChannelSet: (path: string, channel: string | null) => invokeTauri<void>("project_channel_set", { path, channel }),
  /** A project's or a recording's picture as a data URL, or null. */
  homePicture: (path: string) => invokeTauri<string | null>("home_picture", { path }),
  /** The recordings AeroShoot saved, newest first. */
  recordingsList: () => invokeTauri<RecordingFile[]>("recordings_list"),
  /** Puts a recording at the end of the open video. */
  projectRecordingAdd: (projectHandle: string, path: string) => invokeTauri<OpenedProject>("project_recording_add", { projectHandle, path }),
  /** A new stream's project with its plan; nothing opens (STU-11). */
  livePlanCreate: (title: string, plan: StreamPlan, channel?: string) => invokeTauri<HomeVideo>("live_plan_create", { title, plan, channel }),
  livePlanSave: (path: string, plan: StreamPlan) => invokeTauri<HomeVideo>("live_plan_save", { path, plan }),
  /** Downloads the finished stream at `url` into the open video and puts it on the timeline; progress as `media-link-progress`, stopped by `projectMediaLinkStop`. */
  projectStreamFromLink: (projectHandle: string, url: string) => invokeTauri<OpenedProject>("project_stream_from_link", { projectHandle, url }),
  /** How AeroShoot stands, without starting it. */
  /** Where the 10-second check records, emptied, and how long (TRY-1). */
  recordingTryPlan: () => invokeTauri<TryPlan>("recording_try_plan"),
  /** What is wrong with the check's recording, which is then deleted. */
  recordingTryCheck: (path: string) => invokeTauri<TryReport>("recording_try_check", { path }),
  recorderView: () => invokeTauri<RecorderView>("recorder_view"),
  /** Connects to AeroShoot, starting it without a window if needed. */
  recorderConnect: () => invokeTauri<RecorderView>("recorder_connect"),
  recorderAsk: <T>(request: { cmd: string } & Record<string, unknown>) => invokeTauri<T>("recorder_ask", { request }),
  /** The Record page closed: an idle recorder may quit. */
  recorderLetGo: () => invokeTauri<void>("recorder_let_go"),
  /** Opens AeroShoot's own window. */
  recorderOpen: () => invokeTauri<void>("recorder_open"),
  closeProject: (projectHandle: string) => invokeTauri<void>("close_project", { projectHandle }),
  /** A sound's whole waveform (`<asset>.<stream>`), a bar every 20 ms or so, on its own time;
   *  each clip draws its part. */
  projectWaveformOverview: (projectHandle: string, trackId: string) =>
    invokeTauri<WaveformOverview>("project_waveform_overview", { projectHandle, trackId }),
  /** Each camera's face track for framing shorts; `start` begins finding missing ones. */
  projectFaceTracks: (projectHandle: string, start: boolean) =>
    invokeTauri<FaceTrackStatus[]>("project_face_tracks", { projectHandle, start }),
  projectZoomSuggestions: (projectHandle: string, config?: ZoomConfig) =>
    invokeTauri<ZoomGeneration>(
      "project_zoom_suggestions",
      config ? { projectHandle, config } : { projectHandle },
    ),
  /** `config`: the auto-zoom settings the suggestions were found with. */
  projectZoomAccept: (projectHandle: string, expectedRevision: number, ids: string[], config?: ZoomConfig) =>
    invokeTauri<OpenedProject>("project_zoom_accept", {
      projectHandle,
      expectedRevision,
      ids,
      config: config ?? null,
    }),
  /** Saves the project's auto-zoom settings; automatic zooms take the new amounts. */
  projectZoomSettingsSet: (projectHandle: string, expectedRevision: number, settings: ZoomSettings) =>
    invokeTauri<OpenedProject>("project_zoom_settings_set", { projectHandle, expectedRevision, settings }),
  /** Puts the recording's zooms back with these settings; yours stay, none overlap. */
  projectZoomReload: (projectHandle: string, expectedRevision: number) =>
    invokeTauri<OpenedProject>("project_zoom_reload", { projectHandle, expectedRevision, config: null }),
  projectZoomDismiss: (projectHandle: string, expectedRevision: number, ids: string[]) =>
    invokeTauri<OpenedProject>("project_zoom_dismiss", {
      projectHandle,
      expectedRevision,
      ids,
    }),
  projectZoomUpdate: (projectHandle: string, expectedRevision: number, zoom: ProjectZoom) =>
    invokeTauri<OpenedProject>("project_zoom_update", {
      projectHandle,
      expectedRevision,
      zoom,
    }),
  projectZoomAdd: (projectHandle: string, expectedRevision: number, input: ManualZoomInput) =>
    invokeTauri<OpenedProject>("project_zoom_add", {
      projectHandle,
      expectedRevision,
      input,
    }),
  projectZoomDelete: (projectHandle: string, expectedRevision: number, id: string) =>
    invokeTauri<OpenedProject>("project_zoom_delete", {
      projectHandle,
      expectedRevision,
      id,
    }),
  /** Changes the layouts of the video, or of short `shortId` (its view comes back). */
  projectLayoutsChange: (
    projectHandle: string,
    expectedRevision: number,
    shortId: string | null,
    change: LayoutChange,
    /** Changes of one group in a row are one undo step (layout keys while playing). */
    group: string | null = null,
  ) =>
    invokeTauri<OpenedProject>("project_layouts_change", {
      projectHandle,
      expectedRevision,
      shortId,
      change,
      group,
    }),
  /** Picks layout sections from the recording (no AI); sections made by hand stay. */
  projectLayoutsPick: (
    projectHandle: string,
    expectedRevision: number,
    shortId: string | null,
    settings?: PickSettings,
  ) =>
    invokeTauri<LayoutPick>("project_layouts_pick", {
      projectHandle,
      expectedRevision,
      shortId,
      settings: settings ?? null,
    }),
  jobsList: () => invokeTauri<BackgroundJob[]>("jobs_list"),
  jobsAsk: (id: number, ask: JobAsk) => invokeTauri<BackgroundJob[]>("jobs_ask", { id, ask }),
  layoutFavouritesList: () => invokeTauri<FavouriteLayout[]>("layout_favourites_list"),
  layoutFavouriteSave: (name: string, layout: Layout) =>
    invokeTauri<FavouriteLayout[]>("layout_favourite_save", { name, layout }),
  layoutFavouriteRemove: (id: string) => invokeTauri<FavouriteLayout[]>("layout_favourite_remove", { id }),
  projectLayoutUpdate: (
    projectHandle: string,
    expectedRevision: number,
    layout: EditLayout,
    wallpaperSource?: string,
  ) =>
    invokeTauri<OpenedProject>(
      "project_layout_update",
      wallpaperSource
        ? { projectHandle, expectedRevision, layout, wallpaperSource }
        : { projectHandle, expectedRevision, layout },
    ),
  projectAudioUpdate: (projectHandle: string, expectedRevision: number, audio: AudioSettings) =>
    invokeTauri<OpenedProject>("project_audio_update", {
      projectHandle,
      expectedRevision,
      audio,
    }),
  projectCaptionsUpdate: (projectHandle: string, expectedRevision: number, captions: CaptionSettings) =>
    invokeTauri<OpenedProject>("project_captions_update", {
      projectHandle,
      expectedRevision,
      captions,
    }),
  /** One timeline edit, in this window's timeline (the video's, or a short's own). */
  projectSequenceEdit: (projectHandle: string, expectedRevision: number, edit: SequenceEdit) =>
    invokeTauri<OpenedProject>("project_sequence_edit", { projectHandle, expectedRevision, edit, shortId: editTarget }),
  projectUndo: (projectHandle: string, expectedRevision: number) =>
    invokeTauri<OpenedProject>("project_undo", { projectHandle, expectedRevision, shortId: editTarget }),
  projectRedo: (projectHandle: string, expectedRevision: number) =>
    invokeTauri<OpenedProject>("project_redo", { projectHandle, expectedRevision, shortId: editTarget }),
  projectShortView: (projectHandle: string, shortId: string) =>
    invokeTauri<OpenedProject>("project_short_view", { projectHandle, shortId }),
  projectShortResync: (projectHandle: string, expectedRevision: number, shortId: string) =>
    invokeTauri<OpenedProject>("project_short_resync", { projectHandle, expectedRevision, shortId }),
  /** Plays `shortId` instead of the video from `startUs` (or gives the video back with null). */
  playbackFocusShort: (projectHandle: string, shortId: string | null, startUs = 0, play = false) =>
    invokeTauri<PlaybackStatus>("playback_focus_short", {
      projectHandle,
      shortId,
      startUs: Math.max(0, Math.round(startUs)),
      play,
    }),
  projectRename: (projectHandle: string, newName: string) =>
    invokeTauri<OpenedProject>("project_rename", { projectHandle, newName }),
  playbackStatus: (projectHandle: string) =>
    invokeTauri<PlaybackStatus>("playback_status", { projectHandle }),
  playbackPlay: (projectHandle: string) =>
    invokeTauri<PlaybackStatus>("playback_play", { projectHandle }),
  /** Plays from `startUs` and pauses at `endUs` (a range). */
  playbackPlayRange: (projectHandle: string, startUs: number, endUs: number) =>
    invokeTauri<PlaybackStatus>("playback_play_range", {
      projectHandle,
      startUs: Math.max(0, Math.round(startUs)),
      endUs: Math.max(0, Math.round(endUs)),
    }),
  playbackCompare: (projectHandle: string, asRecorded: boolean, range: [number, number] | null) =>
    invokeTauri<PlaybackStatus>("playback_compare", { projectHandle, asRecorded, range }),
  playbackPause: (projectHandle: string) =>
    invokeTauri<PlaybackStatus>("playback_pause", { projectHandle }),
  /** Plays at `speed` (1, 1.25, 1.5 or 2), carrying on if it is playing. */
  playbackSetSpeed: (projectHandle: string, speed: number) =>
    invokeTauri<PlaybackStatus>("playback_set_speed", { projectHandle, speed }),
  playbackSeek: (projectHandle: string, editedUs: number) =>
    invokeTauri<PlaybackStatus>("playback_seek", { projectHandle, editedUs: Math.max(0, Math.round(editedUs)) }),
  previewAttach: (windowLabel: string, hitMode: PreviewHitMode = "consume") =>
    invokeTauri<PreviewStatus>("preview_attach", { windowLabel, hitMode }),
  previewLayout: (viewport: PreviewViewport) =>
    invokeTauri<PreviewStatus>("preview_layout", { viewport }),
  previewStatus: () => invokeTauri<PreviewStatus>("preview_status"),
  /**
   * Latest webview preview frame after `after`: 8-byte LE sequence number, 8-byte LE playback
   * generation it was drawn for (0 for none), then the JPEG (see `PREVIEW_FRAME_HEADER`). Waits
   * up to `waitMs` for one to arrive; empty when none did.
   */
  previewFrame: (after: number, waitMs = 0) =>
    invokeTauri<ArrayBuffer>("preview_frame", { after, waitMs }),
  previewQuality: () => invokeTauri<PreviewQuality>("preview_quality"),
  previewQualitySet: (quality: PreviewQuality) =>
    invokeTauri<PreviewQuality>("preview_quality_set", { quality }),
  previewDetach: (windowLabel: string, generation?: number) =>
    invokeTauri<PreviewStatus>("preview_detach", { windowLabel, generation }),
  /** Exports the video; with `queue` it waits behind the export running (else a busy export refuses it). */
  exportStart: (projectHandle: string, settings: ExportSettings, queue = false) =>
    invokeTauri<ExportStatus>("export_start", { projectHandle, settings, queue }),
  /** Export `jobId`, or without one the export running (else the last one asked for). */
  exportStatus: (jobId?: string) =>
    invokeTauri<ExportStatus>("export_status", { jobId: jobId ?? null }),
  /** The project's exports: waiting, running, then what went out, newest first (DLV-2). */
  exportDeliveries: (projectHandle: string) => invokeTauri<DeliveryView[]>("export_deliveries", { projectHandle }),
  /** What changed in the edit since the last video export, each at its time in the edit now (DLV-6). */
  exportChanges: (projectHandle: string) => invokeTauri<ExportChangesView>("export_changes", { projectHandle }),
  /** Where real viewers left the posted video and the retention review's guesses, from what is kept (VIEW-1). */
  publishViewers: (projectHandle: string) => invokeTauri<ViewersView>("publish_viewers", { projectHandle }),
  /** Asks YouTube, through Zernio, where viewers left: `link`, else the newest upload of the video. */
  publishViewersFetch: (projectHandle: string, link?: string) => invokeTauri<ViewersView>("publish_viewers_fetch", { projectHandle, link: link || null }),
  /** Makes an export in the list again from the edit as it is now, beside the old file (queued if one runs). */
  exportAgain: (projectHandle: string, jobId: string) => invokeTauri<void>("export_again", { projectHandle, jobId }),
  /** Takes an export out of the list; its file stays. */
  exportForget: (projectHandle: string, jobId: string) => invokeTauri<void>("export_forget", { projectHandle, jobId }),
  exportCancel: (jobId: string) => invokeTauri<ExportStatus>("export_cancel", { jobId }),
  detectSilence: (projectHandle: string, trackId: string, config: SilenceConfig, trackIds?: string[], transcriptAssisted = false) =>
    invokeTauri<SilenceDetectionResult>("detect_silence", { projectHandle, trackId, config, trackIds, transcriptAssisted, shortId: editTarget }),
  /** `shortId`: a short's own timeline instead of the edit target's. */
  detectNonSpeechGaps: (projectHandle: string, trackId: string, config: TranscriptGapConfig, trackIds?: string[], shortId: string | null = editTarget) =>
    invokeTauri<SilenceDetectionResult>("detect_non_speech_gaps", { projectHandle, trackId, config, trackIds, shortId }),
  /**
   * Clicks, smacks, knocks and breaths in sound `key`, found in its audio; `sensitivity` 0 to 1,
   * `paddingMs` the room muted either side of each (never into speech).
   */
  detectMouthNoises: (projectHandle: string, key: string, sensitivity: number, paddingMs: number, shortId: string | null = editTarget) =>
    invokeTauri<NoiseScan>("detect_mouth_noises", { projectHandle, key, config: { sensitivity, paddingMs }, shortId }),
  /** The last scan of sound `key` (kept with the project) and its muted moments, without listening again. */
  noiseReview: (projectHandle: string, key: string, shortId: string | null = editTarget) =>
    invokeTauri<NoiseScan>("noise_review", { projectHandle, key, shortId }),
  /** Mutes (or unmutes) moments of sound `key`'s own time: one undoable edit. In a short (the
   *  edit target, or `shortId`) the mutes are the short's own. */
  projectNoiseMutes: (projectHandle: string, expectedRevision: number, key: string, ranges: SourceSpan[], unmute = false, shortId: string | null = editTarget) =>
    invokeTauri<OpenedProject>("project_noise_mutes", { projectHandle, expectedRevision, key, ranges, unmute, shortId }),
  applyJumpCuts: (projectHandle: string, expectedRevision: number, ranges: {startUs: number; endUs: number}[], transcriptDependencies: TranscriptDependency[], shortId: string | null = editTarget) =>
    invokeTauri<OpenedProject>("apply_jump_cuts", { projectHandle, expectedRevision, ranges, transcriptDependencies, shortId }),
  /** A word or phrase in every transcript, cut or not (Search panel). */
  sourceSearch: (projectHandle: string, query: string) =>
    invokeTauri<SearchResults>("source_search", { projectHandle, query }),
  /** The joins to listen to (Joins panel); none of these change the edit. */
  joinsList: (projectHandle: string) => invokeTauri<JoinsView>("joins_list", { projectHandle }),
  joinsMark: (projectHandle: string, id: string, mark: JoinMark | null, note?: string) =>
    invokeTauri<JoinsView>("joins_mark", { projectHandle, id, mark, note }),
  joinsFind: (projectHandle: string) => invokeTauri<JoinsView>("joins_find", { projectHandle }),
  joinsClear: (projectHandle: string) => invokeTauri<JoinsView>("joins_clear", { projectHandle }),
  /** The script the user records from, "" when there is none (Notes panel). */
  projectScript: (projectHandle: string) => invokeTauri<string>("project_script", { projectHandle }),
  projectScriptSave: (projectHandle: string, text: string) =>
    invokeTauri<void>("project_script_save", { projectHandle, text }),
  /** Timed notes for the agent (Notes panel); none of these change the edit. */
  projectNotes: (projectHandle: string) => invokeTauri<NoteView[]>("project_notes", { projectHandle }),
  projectNoteAnchor: (projectHandle: string, editedUs: number) =>
    invokeTauri<NoteAnchor>("project_note_anchor", { projectHandle, editedUs }),
  projectNoteAdd: (projectHandle: string, at: NoteAnchor, text: string, mark: NoteMark | null) =>
    invokeTauri<NoteView[]>("project_note_add", { projectHandle, at, text, mark }),
  projectNoteEdit: (projectHandle: string, id: string, text: string) =>
    invokeTauri<NoteView[]>("project_note_edit", { projectHandle, id, text }),
  projectNoteClose: (projectHandle: string, id: string, done: boolean) =>
    invokeTauri<NoteView[]>("project_note_close", { projectHandle, id, done }),
  projectNoteDelete: (projectHandle: string, id: string) =>
    invokeTauri<NoteView[]>("project_note_delete", { projectHandle, id }),
  transcriptSettingsGet: () => invokeTauri<TranscriptSettingsView>("transcript_settings_get"),
  transcriptSettingsSet: (settings: TranscriptSettings) =>
    invokeTauri<TranscriptSettingsView>("transcript_settings_set", { settings }),
  transcriptSetApiKey: (key: string) =>
    invokeTauri<TranscriptSettingsView>("transcript_set_api_key", { key }),
  transcriptGet: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptView | null>("transcript_get", { projectHandle, trackId, shortId: editTarget }),
  /** The video's own transcript (edited times on the video), whatever this window shows. */
  transcriptGetVideo: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptView | null>("transcript_get", { projectHandle, trackId, shortId: null }),
  transcriptRun: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptRunResult>("transcript_run", { projectHandle, trackId }),
  /** Asks for a word transcript made elsewhere (JSON, SRT, VTT) and reads it in; null when cancelled. */
  transcriptImport: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptRunResult | null>("transcript_import", { projectHandle, trackId }),
  transcriptCancel: () => invokeTauri<void>("transcript_cancel"),
  transcriptSuggestions: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptCutSuggestion[]>("transcript_suggestions", { projectHandle, trackId, shortId: editTarget }),
  /** Sends the kept words to the chosen AI provider; progress arrives as `transcript-progress`. */
  /** Reviews fillers and retakes with `engine`, or the settings' choice when left out. */
  transcriptAiSuggest: (projectHandle: string, trackId: string, engine?: FillerEngine) =>
    invokeTauri<TranscriptCutSuggestion[]>("transcript_ai_suggest", { projectHandle, trackId, engine }),
  mcpStatus: () => invokeTauri<McpStatus>("mcp_status"),
  /** The agent's tools, in plain-word groups. */
  agentTools: () => invokeTauri<ToolGroup[]>("agent_tools"),
  mcpSetEnabled: (enabled: boolean) => invokeTauri<McpStatus>("mcp_set_enabled", { enabled }),
  /** Adds AeroEdits to (or removes it from) the Claude app's or Codex's MCP settings. */
  mcpAppConnect: (app: McpApp, connected: boolean) =>
    invokeTauri<McpStatus>("mcp_app_connect", { app, connected }),
  /** Installs the `aeroedits` editing skill for Claude Code or Codex, or takes it out. */
  mcpSkillInstall: (home: McpSkillHome, installed: boolean) =>
    invokeTauri<McpStatus>("mcp_skill_install", { home, installed }),
  mcpSetAutopilot: (autopilot: boolean) => invokeTauri<McpStatus>("mcp_set_autopilot", { autopilot }),
  /** The steps of the agent's plan that are a checklist; none without a plan. */
  projectPlanSteps: (projectHandle: string) => invokeTauri<PlanSteps>("project_plan_steps", { projectHandle }),
  /** Stops a running agent call: it answers its agent that it was stopped, at its next step. */
  mcpStopCall: (id: number) => invokeTauri<McpStatus>("mcp_stop_call", { id }),
  /** Agents' proposal batches, newest first, as they would land in the edit now. */
  proposalsList: (projectHandle: string) => invokeTauri<ProposalsView>("proposals_list", { projectHandle }),
  /** Accepts a batch (or only `itemIds` of a cut batch) as one undo step. */
  proposalAccept: (
    projectHandle: string,
    expectedRevision: number,
    batchId: string,
    itemIds: string[] | null,
    rejectRest: boolean,
  ) =>
    invokeTauri<ProposalOutcome>("proposal_accept", {
      projectHandle,
      expectedRevision,
      batchId,
      itemIds,
      rejectRest,
    }),
  /** Rejects a batch (or some of its cuts); `rejected: false` puts rejected cuts back. */
  proposalReject: (projectHandle: string, batchId: string, itemIds: string[] | null, rejected: boolean) =>
    invokeTauri<ProposalsView>("proposal_reject", { projectHandle, batchId, itemIds, rejected }),
  /** Undoes a batch's accept while it is still the latest change. */
  proposalUndo: (projectHandle: string, expectedRevision: number, batchId: string) =>
    invokeTauri<ProposalOutcome>("proposal_undo", { projectHandle, expectedRevision, batchId }),
  proposalUndoRun: (projectHandle: string, expectedRevision: number) =>
    invokeTauri<ProposalOutcome>("proposal_undo_run", { projectHandle, expectedRevision }),
  projectHistory: (projectHandle: string) => invokeTauri<HistoryView>("project_history", { projectHandle }),
  checkpointSave: (projectHandle: string, name: string) =>
    invokeTauri<HistoryView>("checkpoint_save", { projectHandle, name }),
  checkpointRename: (projectHandle: string, id: string, name: string) =>
    invokeTauri<HistoryView>("checkpoint_rename", { projectHandle, id, name }),
  checkpointDelete: (projectHandle: string, id: string) =>
    invokeTauri<HistoryView>("checkpoint_delete", { projectHandle, id }),
  checkpointRestore: (projectHandle: string, expectedRevision: number, id: string) =>
    invokeTauri<CheckpointRestoreOutcome>("checkpoint_restore", { projectHandle, expectedRevision, id }),
  versionRestore: (projectHandle: string, expectedRevision: number, number: number) =>
    invokeTauri<CheckpointRestoreOutcome>("version_restore", { projectHandle, expectedRevision, number }),
  aiSettingsGet: () => invokeTauri<AiSettingsView>("ai_settings_get"),
  aiSettingsSet: (settings: AiSettings) => invokeTauri<AiSettingsView>("ai_settings_set", { settings }),
  aiSetApiKey: (provider: AiProvider, key: string) =>
    invokeTauri<AiSettingsView>("ai_set_api_key", { provider, key }),
  transcriptCutWords: (
    projectHandle: string,
    expectedRevision: number,
    trackId: string,
    wordIds: string[],
    expectedWordStamp?: string,
  ) =>
    invokeTauri<OpenedProject>("transcript_cut_words", {
      projectHandle,
      expectedRevision,
      trackId,
      wordIds,
      expectedWordStamp,
      shortId: editTarget,
    }),
  projectCaptionCues: (projectHandle: string) =>
    invokeTauri<CaptionTrackView>("project_caption_cues", { projectHandle, shortId: editTarget }),
  /** The sound effects lane's clicks and whooshes in edited time. */
  projectSoundEffects: (projectHandle: string) =>
    invokeTauri<SoundEffect[]>("project_sound_effects", { projectHandle, shortId: editTarget }),
  transcriptCaptionEdit: (projectHandle: string, trackId: string, edit: CaptionEdit) =>
    invokeTauri<CaptionTrackView>("transcript_caption_edit", { projectHandle, trackId, edit, shortId: editTarget }),
  transcriptSetWordText: (projectHandle: string, trackId: string, wordId: string, text: string) =>
    invokeTauri<TranscriptView>("transcript_set_word_text", { projectHandle, trackId, wordId, text, shortId: editTarget }),
  /** Takes . , ! ? and the like off every word (apostrophes, hyphens and numbers stay). */
  transcriptStripPunctuation: (projectHandle: string, trackId: string) =>
    invokeTauri<TranscriptView>("transcript_strip_punctuation", { projectHandle, trackId, shortId: editTarget }),
  transcriptDismissSuggestions: (projectHandle: string, trackId: string, ids: string[], dismissed: boolean) =>
    invokeTauri<TranscriptCutSuggestion[]>("transcript_dismiss_suggestions", {
      projectHandle,
      trackId,
      ids,
      dismissed,
      shortId: editTarget,
    }),
  /** Downloads the Parakeet model, or the NVIDIA GPU pack (`gpu`) or the local review model (`llm`). */
  transcriptDownloadModel: (model: "parakeet" | "gpu" | "llm" = "parakeet") =>
    invokeTauri<TranscriptSettingsView>("transcript_download_model", { model }),
  getDefaultProjectsDir: () => invokeTauri<string>("get_default_projects_dir"),
  pickProjectFolder: () => invokeTauri<string | null>("pick_project_folder"),
  pickRecordingFolder: () => invokeTauri<string | null>("pick_recording_folder"),
  pickProjectLocation: () => invokeTauri<string | null>("pick_project_location"),
  /** Makes a project folder in `location` (default: the projects folder) and opens it. */
  /** `channel`: the new video belongs to it and starts with its preset and style. */
  projectCreate: (name: string, location?: string, recording?: string, channel?: string) =>
    invokeTauri<OpenedProject>("project_create", {
      name,
      location: location || null,
      recording: recording || null,
      channel: channel || null,
    }),
  facelessList: () => invokeTauri<FacelessProduction[]>("faceless_list"),
  facelessMade: () => invokeTauri<FacelessMade[]>("faceless_made"),
  /** `preset`: the genre (a preset with a faceless part); default the format's explainer. */
  facelessCreate: (topic: string, format: FacelessFormat, links?: string[], preset?: string) =>
    invokeTauri<FacelessCreated>("faceless_create", { topic, format, links: links ?? null, preset: preset ?? null }),
  /** Searches the web for stories (about half a minute). */
  facelessDiscover: () => invokeTauri<FacelessDiscovered>("faceless_discover"),
  facelessIdeas: (format: FacelessFormat, days?: number, limit?: number) =>
    invokeTauri<FacelessIdeas>("faceless_ideas", { days: days ?? null, limit: limit ?? null, format }),
  facelessSetAside: (ids: number[], aside = true) => invokeTauri<void>("faceless_set_aside", { ids, aside }),
  /** Your read of a story; it counts for 40% of its score. */
  facelessTriage: (read: { id: number; verdict?: "keep" | "reject" } & Omit<FacelessEditorial, "by">) =>
    invokeTauri<number>("faceless_triage", { reads: [read] }),
  facelessPin: (id: number, pinned: boolean) => invokeTauri<void>("faceless_pin", { id, pinned }),
  facelessSeparate: (id: number, separate: boolean) => invokeTauri<void>("faceless_separate", { id, separate }),
  facelessJoin: (ids: number[], to: number) => invokeTauri<void>("faceless_join", { ids, to }),
  /** YouTube, Google searches (and reels and TikTok for shorts) for the top of a ranking; a few cents. */
  facelessDemand: (format: FacelessFormat, top = 10) =>
    invokeTauri<{ checked: number; problems: string[]; costMicro: number }>("faceless_demand", { format, top }),
  keywordSuggestions: (seed: string) => invokeTauri<TregKeyword[]>("keyword_suggestions", { seed }),
  facelessWatchlist: () => invokeTauri<FacelessWatched[]>("faceless_watchlist"),
  facelessWatchAdd: (platform: string, handle: string, group?: string, name?: string, followers?: number) =>
    invokeTauri<void>("faceless_watch_add", { platform, handle, group: group ?? null, name: name ?? null, followers: followers ?? null }),
  facelessWatchRemove: (platform: string, handle: string) => invokeTauri<void>("faceless_watch_remove", { platform, handle }),
  facelessSuggestX: () => invokeTauri<FacelessCandidate[]>("faceless_suggest_x"),
  facelessFindCreators: (platform: "tiktok" | "instagram") =>
    invokeTauri<FacelessCandidate[]>("faceless_find_creators", { platform }),
  publishAccounts: () => invokeTauri<PublishAccounts>("publish_accounts"),
  publishSetKey: (key: string) => invokeTauri<PublishAccounts>("publish_set_key", { key }),
  publishSetChannel: (channel: string) => invokeTauri<void>("publish_set_channel", { channel }),
  /** Picks the TikTok or Instagram account a place goes to (STU-10); "" takes it away. */
  publishSetAccount: (place: PublishPlace, id: string) => invokeTauri<void>("publish_set_account", { place, id }),
  /** Saves the Treg key (research); answers where the key now comes from. */
  tregSetKey: (key: string) => invokeTauri<string | null>("treg_set_key", { key }),
  tregKeySource: () => invokeTauri<string | null>("treg_key_source"),
  pexelsSetKey: (key: string) => invokeTauri<string | null>("pexels_set_key", { key }),
  pexelsKeySource: () => invokeTauri<string | null>("pexels_key_source"),
  pixabaySetKey: (key: string) => invokeTauri<string | null>("pixabay_set_key", { key }),
  pixabayKeySource: () => invokeTauri<string | null>("pixabay_key_source"),
  // Each publish call names the project it is for; the back end refuses it once another
  // project is open (GAP-011).
  publishPackage: (projectHandle: string, target: string) =>
    invokeTauri<PublishPackageView>("publish_package", { projectHandle, target }),
  publishPackageSave: (projectHandle: string, target: string, pkg: PublishPackage) =>
    invokeTauri<PublishPackageView>("publish_package_save", { projectHandle, target, package: pkg }),
  publishThumbnailFile: (projectHandle: string, target: string, path: string) =>
    invokeTauri<PublishPackageView>("publish_thumbnail_file", { projectHandle, target, path }),
  publishThumbnailFrame: (projectHandle: string, target: string, file: string, atUs: number) =>
    invokeTauri<PublishPackageView>("publish_thumbnail_frame", { projectHandle, target, file, atUs }),
  /** The thumbnail from a frame of the edit as it is now (no export needed). */
  publishThumbnailEdit: (projectHandle: string, target: string, atUs: number) =>
    invokeTauri<PublishPackageView>("publish_thumbnail_edit", { projectHandle, target, atUs }),
  /** A thumbnail drawn from `brief` in the project's style by an image model (paid, OpenRouter). */
  /** English subtitles from the captions (only new lines), and the English title when there is none or `retitle`. */
  publishEnglish: (projectHandle: string, target: string, retitle = false) =>
    invokeTauri<EnglishMade>("publish_english", { projectHandle, target, retitle }),
  publishThumbnailGenerate: (projectHandle: string, target: string, brief: string, photos: string[] = [], model?: string) =>
    invokeTauri<ThumbnailGenerated>("publish_thumbnail_generate", { projectHandle, target, brief, photos, model: model ?? null }),
  /** The photo library: the user's own pictures (a face, a product) for drawn thumbnails. */
  photosList: () => invokeTauri<Photo[]>("photos_list"),
  photoAdd: (path: string, label: string, kind: PhotoKind = "thing", topic = "") =>
    invokeTauri<Photo>("photo_add", { path, label, kind, topic }),
  /** A YouTube video's thumbnail, kept as a look to copy. */
  photoAddLink: (url: string, topic: string) => invokeTauri<Photo>("photo_add_link", { url, topic }),
  /** A YouTube channel's latest videos, shorts left out. Free; nothing is kept. */
  photoChannel: (url: string) => invokeTauri<Channel>("photo_channel", { url }),
  photoRemove: (id: string) => invokeTauri<Photo>("photo_remove", { id }),
  /** A small copy of one of them, as a data URL. */
  photoPicture: (id: string, longest?: number) => invokeTauri<string>("photo_picture", { id, longest: longest ?? null }),
  /** A character drawn from several sides, kept in the library (paid, OpenRouter). */
  photoSheet: (projectHandle: string | null, ask: SheetAsk) => invokeTauri<Photo>("photo_sheet", { projectHandle, ask }),
  /** Gives the character of the sheet's name that sheet as a look; a new one joins the cast. */
  characterFromSheet: (id: string) => invokeTauri<CharacterView>("character_from_sheet", { id }),
  /** Copies it to a file the user chooses; false when they chose none. */
  photoSaveAs: (id: string) => invokeTauri<boolean>("photo_save_as", { id }),
  /** One of them changed with words, saved as a new one (paid, OpenRouter). */
  photoChange: (projectHandle: string | null, id: string, words: string) =>
    invokeTauri<Photo>("photo_change", { projectHandle, id, words }),
  /** The Thumbnails page (PUB-3): the video's drawings and which one it uses. */
  thumbnailStudio: (projectHandle: string, target: string) =>
    invokeTauri<ThumbnailStudio>("thumbnail_studio", { projectHandle, target }),
  /** One drawing as a data URL, whole or at most `longest` on its long side. */
  thumbnailPicture: (projectHandle: string, id: string, longest?: number) =>
    invokeTauri<string>("thumbnail_picture", { projectHandle, id, longest: longest ?? null }),
  /** Draws thumbnails, or changes one. The video's own stays as it is (paid, OpenRouter). */
  thumbnailDraw: (projectHandle: string, target: string, ask: ThumbnailDrawAsk) =>
    invokeTauri<ThumbnailDrew>("thumbnail_draw", { projectHandle, target, ask }),
  /** The request in `ask` rewritten by the text model in the AI review settings; draws nothing. */
  thumbnailImprove: (projectHandle: string, ask: ThumbnailDrawAsk) =>
    invokeTauri<ImprovedBrief>("thumbnail_improve", { projectHandle, ask }),
  /** Makes a drawing the video's thumbnail; null takes the thumbnail away. */
  thumbnailUse: (projectHandle: string, target: string, id: string | null) =>
    invokeTauri<ThumbnailStudio>("thumbnail_use", { projectHandle, target, id }),
  thumbnailRemove: (projectHandle: string, id: string) =>
    invokeTauri<ThumbnailStudio>("thumbnail_remove", { projectHandle, id }),
  /** Puts back the drawing removed last. */
  thumbnailRestore: (projectHandle: string, id: string) =>
    invokeTauri<ThumbnailStudio>("thumbnail_restore", { projectHandle, id }),
  /** Keeps an image file beside the drawings; answers its id. */
  thumbnailAddFile: (projectHandle: string, target: string, path: string) =>
    invokeTauri<string>("thumbnail_add_file", { projectHandle, target, path }),
  /** Keeps the edit's frame at `atUs` beside the drawings; answers its id. */
  thumbnailSave: (projectHandle: string, id: string, label: string) =>
    invokeTauri<Photo>("thumbnail_save", { projectHandle, id, label }),
  thumbnailAddFrame: (projectHandle: string, target: string, atUs: number) =>
    invokeTauri<string>("thumbnail_add_frame", { projectHandle, target, atUs }),
  /** The series' cast (GEN-2): the characters the agent casts from. */
  charactersList: () => invokeTauri<CharacterView[]>("characters_list"),
  characterPictures: (id: string) => invokeTauri<LookPicture[]>("character_pictures", { id }),
  /** Makes a character (`id` null) or changes one's name, voice and note. */
  characterSave: (id: string | null, name: string, voice: string, note: string) =>
    invokeTauri<CharacterView>("character_save", { id, name, voice, note }),
  characterLooksAdd: (id: string, paths: string[]) => invokeTauri<CharacterView>("character_looks_add", { id, paths }),
  characterLookRemove: (id: string, look: string) => invokeTauri<CharacterView>("character_look_remove", { id, look }),
  characterRemove: (id: string) => invokeTauri<void>("character_remove", { id }),
  /** The voices a character can pick, listed from the code. */
  characterVoices: () => invokeTauri<VoiceChoice[]>("character_voices"),
  pickLookPictures: () => invokeTauri<string[]>("pick_look_pictures"),
  /** Uploads a finished export to YouTube through Zernio. Never public without the user's click. */
  /** Lets the window play a finished export of this project; answers its address. */
  exportPlayable: async (projectHandle: string, file: string): Promise<string> => {
    await invokeTauri<void>("export_playable", { projectHandle, file });
    const { convertFileSrc } = await import("@tauri-apps/api/core");
    return convertFileSrc(file);
  },
  publishUpload: (projectHandle: string, target: string, file: string, release: PublishRelease, place: PublishPlace = "youtube") =>
    invokeTauri<PublishUpload>("publish_upload", { projectHandle, target, file, release, place }),
  /** What each place would refuse or do differently (STU-10); reads the file, sends nothing. */
  publishChecks: (projectHandle: string, target: string, file: string | undefined, release: PublishRelease) =>
    invokeTauri<PublishCheck[]>("publish_checks", { projectHandle, target, file: file ?? null, release }),
  publishRefresh: (projectHandle: string, id: string) =>
    invokeTauri<PublishUpload>("publish_refresh", { projectHandle, id }),
  /** Opens a Zernio or YouTube page in the browser. */
  openUrl: (url: string) => invokeTauri<void>("open_url", { url }),
  /** The Ideas page of a research profile, or of the first one (TRK-5). */
  ideasPage: (profile?: string) => invokeTauri<IdeasPage>("ideas_page", { profile: profile ?? null }),
  /** Reads the profile's channels again, as a background task with Stop; says what it read. */
  ideasRefresh: (profile: string) => invokeTauri<string>("ideas_refresh", { profile }),
  /** Adds a starter niche (TRK-7); answers with its page. */
  ideasAddNiche: (slug: string) => invokeTauri<IdeasPage>("ideas_add_niche", { slug }),
  ideaStatus: (profile: string, title: string, status: IdeaStatus) => invokeTauri<IdeasPage>("idea_status", { profile, title, status }),
  /** "Make it": the idea's project with its record list, opened. */
  ideaMake: (profile: string, title: string) => invokeTauri<OpenedProject>("idea_make", { profile, title }),
  projectIdea: (path: string) => invokeTauri<ProjectIdea | null>("project_idea", { path }),
  /** Ticks a thing to record off, or back on, in the project's record list (STU-6). */
  projectIdeaTick: (path: string, index: number, done: boolean) => invokeTauri<ProjectIdea>("project_idea_tick", { path, index, done }),
  /** The open production's research, or null before any. */
  facelessDossier: () => invokeTauri<FacelessDossier | null>("faceless_dossier"),
  /** The open production's script with its check, cited facts and review, or null before one. */
  facelessScriptGet: () => invokeTauri<FacelessScriptView | null>("faceless_script_get"),
  /** Voices the reviewed script (OpenRouter), puts it on the timeline and transcribes it. */
  /** `draft`: the free local voice (Kokoro), for timing and visuals before a paid take. */
  facelessVoice: (redo?: number[], draft = false) =>
    invokeTauri<FacelessVoiceResult>("faceless_voice", { redo: redo ?? null, draft }),
  facelessVoiceGet: () => invokeTauri<FacelessVoice | null>("faceless_voice_get"),
  /** Checks the production's graphics; `fill` first stretches each to meet the next. */
  facelessVisuals: (fill = false) => invokeTauri<FacelessVisualsResult>("faceless_visuals", { fill }),
  facelessVisualsGet: () => invokeTauri<FacelessVisuals | null>("faceless_visuals_get"),
  /** The user listened: what the transcription heard differently is right. */
  facelessVoiceAccept: (narration: string) =>
    invokeTauri<FacelessVoiceResult>("faceless_voice_accept", { narration }),
  /** The open project's production, or null for an ordinary project. */
  facelessStatus: () => invokeTauri<FacelessProduction | null>("faceless_status"),
  pickExportDestination: (projectHandle?: string) =>
    invokeTauri<string | null>("pick_export_destination", { projectHandle: projectHandle ?? null }),
  pickWallpaperSource: () => invokeTauri<string | null>("pick_wallpaper_source"),
  pickLutSource: () => invokeTauri<string | null>("pick_lut_source"),
  /** Measures what the camera footage needs; changes nothing. Takes a few seconds. */
  /** A clip's colour as it looks now, as its footage needs it, or matched to the main camera. Changes nothing. */
  clipColour: (projectHandle: string, clipId: string, from: ColourFrom) =>
    invokeTauri<ClipColour>("clip_colour", { projectHandle, clipId, from }),
  cameraColour: (projectHandle: string) => invokeTauri<MeasuredColour>("camera_colour", { projectHandle }),
  /** Copies a .cube LUT into the open project; answers its name there. */
  lutImport: (projectHandle: string, path: string) => invokeTauri<string>("lut_import", { projectHandle, path }),
  pickMediaFiles: () => invokeTauri<string[]>("pick_media_files"),
  pickMediaFolder: () => invokeTauri<string | null>("pick_media_folder"),
  /** Sets (or with null clears) an imported file's licence. */
  projectMediaLicence: (projectHandle: string, expectedRevision: number, assetId: string, licence: Licence | null) =>
    invokeTauri<OpenedProject>("project_media_licence", { projectHandle, expectedRevision, assetId, licence }),
  /** Sets what an asset's streams stand for. */
  projectMediaRoles: (
    projectHandle: string,
    expectedRevision: number,
    assetId: string,
    roles: { stream: string; role: Role }[],
  ) =>
    invokeTauri<OpenedProject>("project_media_roles", {
      projectHandle,
      expectedRevision,
      assetId,
      roles,
    }),
  graphicsRuntimeStatus: () => invokeTauri<GraphicsRuntimeStatus>("graphics_runtime_status"),
  /** Downloads the renderer; progress comes as "graphics-runtime-progress" events. */
  graphicsRuntimeInstall: () => invokeTauri<GraphicsRuntimeStatus>("graphics_runtime_install"),
  graphicsRuntimeCancel: () => invokeTauri<void>("graphics_runtime_cancel"),
  graphicsRuntimeRemove: () => invokeTauri<GraphicsRuntimeStatus>("graphics_runtime_remove"),
  graphicsTemplates: () => invokeTauri<GraphicTemplate[]>("graphics_templates"),
  /** A template's still in the project's style and shape, as a PNG data URL (kept; the first takes seconds). */
  /** Looks at the graphics' files again and retries failed renders. */
  graphicsRenderAgain: () => invokeTauri<void>("graphics_render_again"),
  /** Makes a graphic from a template and places it at `atUs`, one undo step. */
  projectGraphicCreate: (
    projectHandle: string,
    expectedRevision: number,
    template: string,
    atUs: number,
    options: { name?: string; variables?: Record<string, unknown>; lengthUs?: number } = {},
  ) =>
    invokeTauri<GraphicCreated>("project_graphic_create", {
      projectHandle,
      expectedRevision,
      template,
      name: options.name ?? null,
      variables: options.variables ?? {},
      atUs: Math.max(0, Math.round(atUs)),
      lengthUs: options.lengthUs ?? null,
    }),
  /** Graphics whose own page can play over the preview while their video is drawn (GFX-13). */
  graphicLiveWaiting: (projectHandle: string) =>
    invokeTauri<LiveGraphicWaiting[]>("graphic_live_waiting", { projectHandle }),
  graphicLiveOpen: (projectHandle: string, clipId: string) =>
    invokeTauri<LiveGraphicPage>("graphic_live_open", { projectHandle, clipId }),
  /** Which graphic's page is on screen, so the preview draws nothing in its place. */
  graphicLiveShow: (clipId: string | null) => invokeTauri<void>("graphic_live_show", { clipId }),
  graphicLiveClose: () => invokeTauri<void>("graphic_live_close"),
  projectGraphicGet: (projectHandle: string, assetId: string) =>
    invokeTauri<GraphicView>("project_graphic_get", { projectHandle, assetId }),
  projectGraphicsList: (projectHandle: string) =>
    invokeTauri<GraphicListed[]>("project_graphics_list", { projectHandle }),
  /** A version of a graphic beside it (GFX-4); with `useIt` it plays in its place at once. One undo step. */
  projectGraphicVersionNew: (projectHandle: string, expectedRevision: number, assetId: string, useIt: boolean, note?: string) =>
    invokeTauri<GraphicVersioned>("project_graphic_version_new", {
      projectHandle,
      expectedRevision,
      assetId,
      note: note ?? null,
      useIt,
    }),
  /** Version `assetId` plays where its family plays now. One undo step. */
  projectGraphicVersionUse: (projectHandle: string, expectedRevision: number, assetId: string) =>
    invokeTauri<OpenedProject>("project_graphic_version_use", { projectHandle, expectedRevision, assetId }),
  /** The timeline at `atUs` as it plays, as a small PNG data URL (a graphic's thumbnail). */
  projectFrameThumbnail: (projectHandle: string, atUs: number, width: number) =>
    invokeTauri<string>("project_frame_thumbnail", { projectHandle, atUs, width }),
  /** Small JPEG data URLs of a clip's source at `timesUs` (its own clock); null where it has no picture. */
  projectClipThumbnails: (projectHandle: string, assetId: string, stream: string, timesUs: number[], height: number) =>
    invokeTauri<(string | null | { error: string })[]>("project_clip_thumbnails", { projectHandle, assetId, stream, timesUs, height }),
  /**
   * Sets variables (`null` puts one back to its default) and, optionally, the name and the
   * style ("project" follows the project's).
   */
  projectGraphicSet: (
    projectHandle: string,
    expectedRevision: number,
    assetId: string,
    variables: Record<string, unknown>,
    name?: string,
    style?: string,
  ) =>
    invokeTauri<GraphicUpdated>("project_graphic_set", {
      projectHandle,
      expectedRevision,
      assetId,
      variables,
      name: name ?? null,
      style: style ?? null,
    }),
  /** Every preset and, with a project, its preset and what it changed from it. */
  presets: (projectHandle?: string) => invokeTauri<PresetsView>("presets", { projectHandle: projectHandle ?? null }),
  /** The project follows preset `name`, or its new shorts or clips start from it (`target`); one undo step. */
  projectPresetSet: (projectHandle: string, expectedRevision: number, name: string, target: "video" | "shorts" | "clips" = "video") =>
    invokeTauri<OpenedProject>("project_preset_set", { projectHandle, expectedRevision, name, target }),
  /** Takes the project's changes back to its preset's values: all, a part's, or one field; one undo step. */
  projectPresetReset: (projectHandle: string, expectedRevision: number, part?: PresetPart, field?: string) =>
    invokeTauri<OpenedProject>("project_preset_reset", {
      projectHandle,
      expectedRevision,
      part: part ?? null,
      field: field ?? null,
    }),
  /** The project's settings into its preset, or a new one called `name` it then follows. */
  presetSaveFromProject: (projectHandle: string, expectedRevision: number, name?: string, workflow?: PresetWorkflow) =>
    invokeTauri<OpenedProject>("preset_save_from_project", { projectHandle, expectedRevision, name: name ?? null, workflow: workflow ?? null }),
  /** Every save kept of a preset, the current one first. */
  presetVersions: (name: string) => invokeTauri<PresetVersion[]>("preset_versions", { name }),
  /** Makes an earlier version the current one, as a new version. */
  presetRestore: (name: string, version: number) => invokeTauri<PresetView>("preset_restore", { name, version }),
  /** `from`: the preset a new one copies, so it can say later when its built-in is newer. */
  presetSave: (input: PresetInput, from?: string) => invokeTauri<PresetView>("preset_save", { input, from: from ?? null }),
  presetRemove: (name: string) => invokeTauri<void>("preset_remove", { name }),
  /** Takes what the preset's built-in changed since it was copied: `parts`, or every one it didn't change itself. */
  presetTakeBuiltin: (name: string, parts?: string[]) =>
    invokeTauri<{ preset: PresetView; taken: string[] }>("preset_take_builtin", { name, parts: parts ?? null }),
  /** Brings a removed preset back under its name. */
  presetBringBack: (id: string) => invokeTauri<PresetView>("preset_bring_back", { id }),
  /** What running the open project's preset would do: its first steps (online ones only when `online`). */
  presetRunPlan: (online: boolean) => invokeTauri<PresetRunPlan>("preset_run_plan", { online }),
  /** Runs them, each one undo step, up to where the agent takes over; each step comes as `aeroedits-preset-run`. */
  presetRun: (online: boolean) => invokeTauri<void>("preset_run", { online }),
  presetRunStop: () => invokeTauri<void>("preset_run_stop"),
  /** Renames one of the user's presets; projects following it keep following it. */
  presetRename: (name: string, to: string) => invokeTauri<PresetView>("preset_rename", { name, to }),
  /** What the project's cleanup passes start from; one undo step. */
  projectCleanupSet: (projectHandle: string, expectedRevision: number, cleanup: CleanupSettings) =>
    invokeTauri<OpenedProject>("project_cleanup_set", { projectHandle, expectedRevision, cleanup }),
  /** What the project's Export page starts with; one undo step. */
  projectExportSet: (projectHandle: string, expectedRevision: number, exportPreferences: ExportPreferences) =>
    invokeTauri<OpenedProject>("project_export_set", { projectHandle, expectedRevision, export: exportPreferences }),
  /** Every style and, with a project, its style. */
  styles: (projectHandle?: string) => invokeTauri<StylesView>("styles", { projectHandle: projectHandle ?? null }),
  /** Saves a style app-wide (new, changed, renamed, or a copy of a built-in). */
  styleSave: (input: StyleInput) => invokeTauri<StyleView>("style_save", { input }),
  styleRemove: (name: string) => invokeTauri<void>("style_remove", { name }),
  /** Brings a removed style back under its name (ORG-2). */
  styleBringBack: (id: string) => invokeTauri<StyleView>("style_bring_back", { id }),
  /** Changes learned from corrections across the videos (Home's and the `recent` ones). */
  suggestions: (recent: string[]) => invokeTauri<SuggestionsView>("suggestions", { recent }),
  /** Makes a suggestion's change in its preset or style. */
  suggestionAccept: (id: string) => invokeTauri<SuggestionsView>("suggestion_accept", { id }),
  /** Leaves a suggestion out; it is never suggested again. */
  suggestionSkip: (id: string) => invokeTauri<SuggestionsView>("suggestion_skip", { id }),
  /** Asks where, then writes one of the user's styles as a style file; null when cancelled. */
  styleExport: (name: string) => invokeTauri<StyleExported | null>("style_export", { name }),
  /** Asks for a style file, then adds its style and the parts it carries; null when cancelled. */
  styleImport: () => invokeTauri<StyleImported | null>("style_import"),
  /** Saves a user part (KIT-1): colours, type, motion or ground. Answers where it went. */
  stylePartSave: (input: { kind: "colours" | "type" | "motion" | "ground"; name: string; part: unknown; script?: string }) =>
    invokeTauri<string>("style_part_save", { input }),
  /** The project's colour set, light or dark; one undo step. */
  projectColorSet: (projectHandle: string, expectedRevision: number, set: ColorSet) =>
    invokeTauri<OpenedProject>("project_color_set", { projectHandle, expectedRevision, set }),
  /** Picks a logo or font file for a style; null when cancelled. */
  pickBrandFile: (kind: "logo" | "font") => invokeTauri<string | null>("pick_brand_file", { kind }),
  /** Keeps a style asked for from references for the agent (STY-3); answers it as a prompt to paste. */
  styleRequestSet: (references: string[], brief: string, name?: string) =>
    invokeTauri<string>("style_request_set", { references, brief, name: name ?? null }),
  styleRequestGet: () => invokeTauri<StyleRequest | null>("style_request_get"),
  styleRequestClear: () => invokeTauri<void>("style_request_clear"),
  /** Dresses the project in style `name`, one undo step. */
  projectStyleSet: (projectHandle: string, expectedRevision: number, name: string) =>
    invokeTauri<OpenedProject>("project_style_set", { projectHandle, expectedRevision, name }),
  /** A template's (or, with `libraryItem`, a library graphic's) card stills in the project's look (UI-12). */
  graphicCard: (projectHandle: string, id: string, libraryItem: boolean) =>
    invokeTauri<GraphicCard>("graphic_card", { projectHandle, id, libraryItem }),
  /** The cards drawn before, by template name or library id, at once and drawing nothing. */
  graphicCardsDrawn: (projectHandle: string) =>
    invokeTauri<Record<string, GraphicCard>>("graphic_cards_drawn", { projectHandle }),
  /** Style `name`'s look as stills in colour set `colorSet`: a caption, a chapter title and a card (kept; the first takes seconds). */
  styleStills: (name: string, colorSet: ColorSet) => invokeTauri<StyleStills>("style_stills", { name, colorSet }),
  /** Style `name`'s caption said word by word, or its chapter title and card coming in (their first second; needs the renderer). */
  stylePlay: (name: string, colorSet: ColorSet, part: StylePlayPart) =>
    invokeTauri<StyleMoving[]>("style_play", { name, colorSet, part }),
  /** Stills of up to three of the video's graphics in `style`, changing nothing (a few seconds). */
  stylePreview: (projectHandle: string, style: Style) =>
    invokeTauri<LookStill[]>("style_preview", { projectHandle, style }),
  /** The look check: the video in its style and up to two more, a graphic light and dark. */
  styleLookCheck: (projectHandle: string) =>
    invokeTauri<LookBoard>("style_look_check", { projectHandle }),
  /** Look tokens of a graphic's own over its style's (null takes one back). */
  /** Look tokens of a graphic's own; one undo step (the project comes back with it). */
  projectGraphicLookSet: (projectHandle: string, assetId: string, tokens: Record<string, string | null>) =>
    invokeTauri<GraphicUpdated>("project_graphic_look_set", { projectHandle, assetId, tokens }),
  /** What bringing the video's graphics in line with its look would change, changing nothing. */
  graphicsInLinePlan: (projectHandle: string) => invokeTauri<InLinePlan[]>("graphics_in_line_plan", { projectHandle }),
  /** Brings those graphics in line, one undo step. */
  projectGraphicsInLine: (projectHandle: string, expectedRevision: number, plans: InLinePlan[]) =>
    invokeTauri<OpenedProject>("project_graphics_in_line", { projectHandle, expectedRevision, plans }),
  graphicsLibrary: () => invokeTauri<GraphicLibraryItem[]>("graphics_library"),
  /** Replaces the tags a library item is found by. */
  graphicsLibraryTag: (id: string, tags: string[]) =>
    invokeTauri<GraphicLibraryItem>("graphics_library_tag", { id, tags }),
  graphicsLibraryRemove: (id: string) => invokeTauri<void>("graphics_library_remove", { id }),
  /** A library item's contact sheet from the gate, as a data URL. */
  graphicsLibrarySheet: (id: string) => invokeTauri<string | null>("graphics_library_sheet", { id }),
  /** Runs the gate and, if it passes (or `asIs`), saves the graphic to the app's library. */
  projectGraphicLibrarySave: (projectHandle: string, request: GraphicLibrarySave) =>
    invokeTauri<GraphicLibrarySaved>("project_graphic_library_save", { projectHandle, request }),
  /** Copies a library graphic into the project and places it at `atUs`, one undo step. */
  projectGraphicFromLibrary: (projectHandle: string, expectedRevision: number, libraryId: string, atUs: number) =>
    invokeTauri<GraphicCreated>("project_graphic_from_library", {
      projectHandle,
      expectedRevision,
      libraryId,
      atUs: Math.max(0, Math.round(atUs)),
      lengthUs: null,
    }),
  /** A short from a take: `camera` and `voice` are media ids or stream keys. */
  projectShortFromTake: (
    projectHandle: string,
    expectedRevision: number,
    title: string,
    camera: string | null,
    voice: string | null,
  ) =>
    invokeTauri<TakeShortMade>("project_short_from_take", {
      projectHandle,
      expectedRevision,
      title,
      camera,
      voice,
      media: null,
      reason: null,
    }),
  projectShortFootage: (projectHandle: string, expectedRevision: number, shortId: string, change: FootageChange) =>
    invokeTauri<OpenedProject>("project_short_footage", { projectHandle, expectedRevision, shortId, change }),
  /** Makes a graphic and places it on take short `shortId`'s own timeline, one undo step. */
  projectShortGraphicAdd: (
    projectHandle: string,
    expectedRevision: number,
    shortId: string,
    from: ShortGraphicFrom,
    atUs: number,
    lengthUs: number | null,
    mode: GraphicSlot | null = null,
  ) =>
    invokeTauri<GraphicCreated>("project_short_graphic_add", {
      projectHandle,
      expectedRevision,
      shortId,
      from,
      atUs: Math.max(0, Math.round(atUs)),
      lengthUs: lengthUs === null ? null : Math.round(lengthUs),
      mode,
    }),
  projectMediaImport: (projectHandle: string, expectedRevision: number, paths: string[]) =>
    invokeTauri<OpenedProject>("project_media_import", { projectHandle, expectedRevision, paths }),
  /** Downloads a video from a link (yt-dlp) into the project and imports it. */
  projectMediaFromLink: (projectHandle: string, url: string, fromS: number | null = null, toS: number | null = null) =>
    invokeTauri<OpenedProject>("project_media_from_link", { projectHandle, url, fromS, toS }),
  /** What the app has paid for on the project. */
  projectSpend: (projectHandle: string) => invokeTauri<SpendView>("project_spend", { projectHandle }),
  /** Stops the link download that is running; progress comes as "media-link-progress" events. */
  projectMediaLinkStop: () => invokeTauri<void>("project_media_link_stop"),
  projectMediaRemove: (projectHandle: string, expectedRevision: number, assetId: string) =>
    invokeTauri<OpenedProject>("project_media_remove", { projectHandle, expectedRevision, assetId }),
  /** The sound effects library, or the sounds matching `query`. */
  imageLibraryList: () => invokeTauri<ImageLibraryView>("image_library_list"),
  /** The ids of the pictures matching `query`, best first, in `look` and the sourced set. */
  imageLibrarySearch: (query: string, look: string | null) => invokeTauri<string[]>("image_library_search", { query, look }),
  /** Library pictures as data URLs (at most 60 at once). */
  imageLibraryPictures: (ids: string[]) => invokeTauri<{ id: string; src: string }[]>("image_library_pictures", { ids }),
  soundLibraryList: (query?: string) => invokeTauri<LibrarySound[]>("sound_library_list", { query: query || null }),
  /** A library sound as a data URL to play. */
  soundLibraryPreview: (id: string) => invokeTauri<string>("sound_library_preview", { id }),
  soundLibraryAdd: (path: string, name: string | null, tags: string[], licence: Licence) =>
    invokeTauri<LibrarySound>("sound_library_add", { path, name, tags, licence }),
  soundLibraryRemove: (id: string) => invokeTauri<void>("sound_library_remove", { id }),
  /** Places a library sound at `atUs` on an effects track of the timeline shown (a short's own when one is): one undo step. */
  projectSoundPlace: (projectHandle: string, expectedRevision: number, soundId: string, atUs: number) =>
    invokeTauri<SoundPlaced>("project_sound_place", { projectHandle, expectedRevision, soundId, atUs, shortId: editTarget }),
  memeLibraryList: (query?: string) => invokeTauri<LibraryMeme[]>("meme_library_list", { query: query || null }),
  /** A meme clip as a data URL to play. */
  memeLibraryPreview: (id: string) => invokeTauri<string>("meme_library_preview", { id }),
  memeLibraryAdd: (path: string, name: string | null, tags: string[], licence: Licence) =>
    invokeTauri<LibraryMeme>("meme_library_add", { path, name, tags, licence }),
  memeLibraryRemove: (id: string) => invokeTauri<void>("meme_library_remove", { id }),
  /** Lays a meme clip over the whole frame at `atUs` on the timeline shown: one undo step. */
  projectMemePlace: (projectHandle: string, expectedRevision: number, memeId: string, atUs: number, lengthUs?: number) =>
    invokeTauri<SoundPlaced>("project_meme_place", {
      projectHandle,
      expectedRevision,
      memeId,
      atUs,
      lengthUs: lengthUs ?? null,
      shortId: editTarget,
    }),
  /** The screen effects showing at `editedUs`, with where each is on the canvas. */
  projectEffectsAt: (projectHandle: string, editedUs: number) =>
    invokeTauri<EffectAt[]>("project_effects_at", { projectHandle, editedUs }),
  /** Adds an effect over `canvas` (0 to 1 of the canvas) for `durationUs` from `atUs`: one undo step. */
  projectEffectAdd: (
    projectHandle: string,
    expectedRevision: number,
    kind: EffectKind,
    atUs: number,
    durationUs: number,
    canvas: EffectArea,
  ) =>
    invokeTauri<{ project: OpenedProject; effect: ScreenEffect }>("project_effect_add", {
      projectHandle,
      expectedRevision,
      kind,
      atUs,
      durationUs,
      canvas,
      amount: null,
    }),
  /** Ends effect `effectId` at edited time `atUs`: one undo step. */
  projectEffectEnd: (projectHandle: string, expectedRevision: number, effectId: string, atUs: number) =>
    invokeTauri<OpenedProject>("project_effect_end", { projectHandle, expectedRevision, effectId, atUs }),
  /** Moves or resizes effect `effectId` to `canvas` (0 to 1 of the canvas, as drawn at `atUs`): one undo step. */
  projectEffectMove: (projectHandle: string, expectedRevision: number, effectId: string, atUs: number, canvas: EffectArea) =>
    invokeTauri<OpenedProject>("project_effect_move", { projectHandle, expectedRevision, effectId, atUs, canvas }),
  /** Replaces the video's effects: one undo step. */
  projectEffectsSet: (projectHandle: string, expectedRevision: number, effects: ScreenEffect[]) =>
    invokeTauri<OpenedProject>("project_effects_set", { projectHandle, expectedRevision, effects }),
  /** The music library, or the tracks matching `query`. */
  musicLibraryList: (query?: string) => invokeTauri<LibraryTrack[]>("music_library_list", { query: query || null }),
  /** A library track as a data URL to play (downloading a built-in one the first time). */
  musicLibraryPreview: (id: string) => invokeTauri<string>("music_library_preview", { id }),
  /** Refused unless the licence needs no credit and allows monetised use. */
  musicLibraryAdd: (path: string, name: string | null, tags: string[], licence: Licence) =>
    invokeTauri<LibraryTrack>("music_library_add", { path, name, tags, licence }),
  musicLibraryRemove: (id: string) => invokeTauri<void>("music_library_remove", { id }),
  /** Fills `[atUs, untilUs)` (to the end when not given) of the timeline shown with a library track on a music track: one undo step. */
  projectMusicPlace: (projectHandle: string, expectedRevision: number, trackId: string, atUs: number, untilUs?: number) =>
    invokeTauri<MusicPlaced>("project_music_place", {
      projectHandle,
      expectedRevision,
      trackId,
      atUs,
      untilUs: untilUs ?? null,
      shortId: editTarget,
    }),
  /** Replaces the timeline markers (one undo step). */
  projectMarkersSet: (projectHandle: string, expectedRevision: number, markers: Marker[]) =>
    invokeTauri<OpenedProject>("project_markers_set", {
      projectHandle,
      expectedRevision,
      markers: markers.map(({ id, sourceUs, note, media }) => ({ id, sourceUs, note: note ?? "", media })),
    }),
  projectChaptersSet: (projectHandle: string, expectedRevision: number, chapters: Chapter[]) =>
    invokeTauri<OpenedProject>("project_chapters_set", {
      projectHandle,
      expectedRevision,
      chapters: chapters.map(({ id, sourceUs, title, media }) => ({ id, sourceUs, title, media })),
    }),
  /** Places what the preset gives each part of the video, in place of what the last list placed (one undo step). */
  projectPartsPlace: (projectHandle: string, expectedRevision: number, parts: PartInput[]) =>
    invokeTauri<PartsPlaced>("project_parts_place", { projectHandle, expectedRevision, parts }),
  /** Asks the AI provider for chapters from everything said in the edit, in every recording. */
  projectChaptersGenerate: (projectHandle: string) => invokeTauri<OpenedProject>("project_chapters_generate", { projectHandle }),
  /** The check before export, of the edit as it is now (or of a short, as its export plays it). */
  projectCheck: (projectHandle: string, shortId?: string) => invokeTauri<CheckReport>("project_check", { projectHandle, shortId }),
  /** What the graphics' frames show: slower than the check, as it draws them (and waits for their renders). */
  projectCheckFrames: (projectHandle: string, shortId?: string) =>
    invokeTauri<CheckFinding[]>("project_check_frames", { projectHandle, shortId }),
  /** Applies the fixes of these findings (or `["all"]`), each as its own undo step. */
  /** With `shortId`, fixes in that short's own timeline (only its drift fix is offered there). */
  projectCheckFix: (projectHandle: string, expectedRevision: number, ids: string[], shortId?: string) =>
    invokeTauri<OpenedProject>("project_check_fix", { projectHandle, expectedRevision, ids, shortId: shortId ?? null }),
  projectCurrent: () => invokeTauri<OpenedProject | null>("project_current"),
  /** Adds words of a transcript to a clip after what it plays, or makes a new clip of them (`clip` null). */
  projectClipAddWords: (projectHandle: string, expectedRevision: number, clip: string | null, trackId: string, wordIds: string[]) =>
    invokeTauri<OpenedProject>("project_clip_add_words", { projectHandle, expectedRevision, clip, trackId, wordIds }),
  /** Plays a gathered clip's pieces in `order` (indices; one left out is removed). */
  projectClipArrange: (projectHandle: string, expectedRevision: number, clip: string, order: number[]) =>
    invokeTauri<OpenedProject>("project_clip_arrange", { projectHandle, expectedRevision, clip, order }),
  /** Frames a clip's screen (or a piece's, from 1) by hand; `framing` null goes back to the clip's own (GAM-1). */
  projectClipFrame: (projectHandle: string, expectedRevision: number, clip: string, piece: number | null, framing: ScreenFraming | null) =>
    invokeTauri<OpenedProject>("project_clip_frame", { projectHandle, expectedRevision, clip, piece, framing }),
  /** A new clip of two clips or pieces stacked, top and bottom, lined up on a moment in each (GAM-1). */
  projectClipStack: (projectHandle: string, expectedRevision: number, title: string, top: StackPart, bottom: StackPart) =>
    invokeTauri<OpenedProject>("project_clip_stack", { projectHandle, expectedRevision, title, top, bottom }),
  projectShortsSet: (projectHandle: string, expectedRevision: number, shorts: Short[]) =>
    invokeTauri<OpenedProject>("project_shorts_set", {
      projectHandle,
      expectedRevision,
      shorts: shorts.map(({ editedStartUs: _s, editedEndUs: _e, ...short }) => short),
    }),
  /** Asks the AI provider for moments that work as shorts; replaces the shorts list. */
  projectShortsGenerate: (projectHandle: string) => invokeTauri<OpenedProject>("project_shorts_generate", { projectHandle }),
  projectShortExport: (projectHandle: string, shortId: string, settings: ExportSettings, queue = false) =>
    invokeTauri<ExportStatus>("project_short_export", { projectHandle, shortId, settings, queue }),
  /** Exports the whole video as a 9:16 version: stacked as a short, the screen following the work. */
  projectVerticalExport: (projectHandle: string, settings: ExportSettings, queue = false) =>
    invokeTauri<ExportStatus>("project_vertical_export", { projectHandle, settings, queue }),
  /** Saves subtitles, the transcript or the sound of the video (or a short); answers with the
   *  path. Next to the project unless `destination`. */
  exportFile: (projectHandle: string, kind: ExportFileKind, shortId: string | null, destination: string | null) =>
    invokeTauri<string>("export_file", { projectHandle, kind, shortId, destination }),
  /** A JPEG of the short `offsetUs` into it, drawn with `layout`. */
  shortPreviewFrame: (projectHandle: string, shortId: string, layout: ShortLayout, offsetUs: number) =>
    invokeTauri<ArrayBuffer>("short_preview_frame", {
      projectHandle,
      shortId,
      layout,
      offsetUs: Math.max(0, Math.round(offsetUs)),
    }),
  showInFinder: (path: string): Promise<void> =>
    invokeTauri<void>("show_in_finder", { path }),
  /** Closes the window: what was being changed is saved. */
  windowClose: () => invokeTauri<void>("window_close"),
  setWindowTitle: async (title: string): Promise<void> => {
    if (typeof document !== "undefined") {
      document.title = title;
    }
    if (isTauriEnvironment()) {
      try {
        await invokeTauri<void>("set_window_title", { title });
      } catch {
        try {
          const { getCurrentWindow } = await import("@tauri-apps/api/window");
          await getCurrentWindow().setTitle(title);
        } catch (err) {
          console.warn("[Tauri] Failed to set window title:", err);
        }
      }
    }
  },
};

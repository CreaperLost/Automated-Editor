import React, { useEffect, useRef, useState } from "react";
import { Captions, Copy, Eye, FolderOpen, Frame, GalleryHorizontalEnd, ImagePlus, LayoutGrid, Loader2, Palette, Pencil, Play, Shapes, Smartphone, Sparkles, Trash2, Volume2, Wand2 } from "lucide-react";
import { GradeSliders } from "../inspector/ClipColour";
import { InspectorSection, MoreSettings, RangeRow } from "../inspector/InspectorSection";
import { CameraBorder } from "./CameraBorder";
import { MovingPicture } from "./MovingPicture";
import { StyleFromReferences } from "./StyleFromReferences";
import { StyleMotionEditor } from "./StyleMotionEditor";
import { CaptionSample, StyleSample, backgroundCss, type SampleLook } from "./StyleSample";
import { CAPTION_STYLES, CAPTION_WEIGHTS, ColorRow, Toggle } from "../captions/CaptionsSection";
import { Button, Field, IconButton, Notice, Segmented, cn } from "../ui";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { useJobsStore } from "../../stores/jobsStore";
import { api } from "../../lib/ipc";
import { stylesChanged, useStyles } from "../graphics/graphicsEvents";
import { copyStillInFlight, type CopyInFlight } from "../../lib/styleList";
import {
  BACKGROUND_PRESETS,
  LOOK_CONTROLS,
  SHORTS_LOOK_CONTROLS,
  presetBackgroundCss,
  type BackgroundPreset,
  NEUTRAL_GRADE,
  type CameraBackdrop,
  type CaptionStyle,
  type ColorRoles,
  type ColorSet,
  type Grade,
  type InLinePlan,
  type LookBoard,
  type LookStill,
  type Style,
  type StyleMoving,
  type StyleBackground,
} from "../../lib/types";

/** The style's sound hit numbers when it gives none (`style::DEFAULT_PER_MINUTE`, `DEFAULT_GAP_S`). */
const SOUND_PER_MINUTE = 6;
const SOUND_GAP_S = 1.5;

const fieldClass =
  "w-full min-w-0 bg-studio-950 text-studio-100 text-label rounded-sm px-2 py-1 border border-studio-700 focus:outline-hidden focus:border-accent-hover";

const fileName = (path: string | null | undefined) => (path ? (path.split(/[\\/]/).pop() ?? path) : null);

const GRADIENTS = [
  { label: "Indigo Cosmic", start: "#312E81", end: "#0F172A" },
  { label: "Electric Violet", start: "#4C1D95", end: "#1E1B4B" },
  { label: "Deep Obsidian", start: "#27272A", end: "#09090B" },
  { label: "Emerald Matrix", start: "#064E3B", end: "#022C22" },
  { label: "Sunset Velvet", start: "#881337", end: "#1E1B4B" },
  { label: "Cyber Ocean", start: "#0C4A6E", end: "#0F172A" },
];

/** A name for a new style that no style has yet: "My style", "My style 2"... */
function freeName(styles: { name: string }[], base: string): string {
  const taken = new Set(styles.map((s) => s.name.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  for (let n = 2; ; n++) if (!taken.has(`${base} ${n}`.toLowerCase())) return `${base} ${n}`;
}

const Swatch: React.FC<{ label: string; background: string; selected: boolean; onClick: () => void }> = ({
  label,
  background,
  selected,
  onClick,
}) => (
  <button
    type="button"
    onClick={onClick}
    aria-pressed={selected}
    className={cn(
      "h-10 rounded-control border text-left p-1.5 flex flex-col justify-end transition-shadow",
      selected ? "border-accent-fg shadow-[0_0_0_2px_rgb(var(--accent-hover)/0.7)]" : "border-studio-700 hover:border-studio-500",
    )}
    style={{ background }}
  >
    <span className="text-meta font-medium text-white/90 drop-shadow-sm truncate">{label}</span>
  </button>
);

/** A background's controls: built-in, gradient, a solid colour or the blurred screen. */
const BackgroundEditor: React.FC<{ value: StyleBackground; onChange: (next: StyleBackground) => void }> = ({
  value,
  onChange,
}) => (
  <div className="space-y-2">
    <Segmented
      label="Background type"
      size="sm"
      className="w-full"
      value={value.type}
      onChange={(type) => onChange({ ...value, type })}
      options={[
        { value: "preset", label: "Built-in" },
        { value: "gradient", label: "Gradient" },
        { value: "solid", label: "Solid" },
        { value: "blur", label: "Blurred screen" },
      ]}
    />
    {value.type === "blur" && (
      <p className="text-meta text-studio-400">Where the screen leaves room, it fills the rest itself, blurred and darker: no bars around gameplay.</p>
    )}
    {value.type === "preset" && (
      <div className="grid grid-cols-3 gap-1.5">
        {BACKGROUND_PRESETS.map((preset) => (
          <Swatch
            key={preset.key}
            label={preset.label}
            background={presetBackgroundCss(preset.key)}
            selected={value.preset === preset.key}
            onClick={() => onChange({ ...value, preset: preset.key as BackgroundPreset })}
          />
        ))}
      </div>
    )}
    {value.type === "gradient" && (
      <>
        <div className="grid grid-cols-3 gap-1.5">
          {GRADIENTS.map((g) => (
            <Swatch
              key={g.label}
              label={g.label}
              background={`linear-gradient(135deg, ${g.start}, ${g.end})`}
              selected={value.colorStart === g.start && value.colorEnd === g.end}
              onClick={() => onChange({ ...value, colorStart: g.start, colorEnd: g.end })}
            />
          ))}
        </div>
        <ColorRow label="Start" value={value.colorStart} onChange={(colorStart) => onChange({ ...value, colorStart })} />
        <ColorRow label="End" value={value.colorEnd} onChange={(colorEnd) => onChange({ ...value, colorEnd })} />
      </>
    )}
    {value.type === "solid" && (
      <ColorRow label="Colour" value={value.colorStart} onChange={(colorStart) => onChange({ ...value, colorStart })} />
    )}
  </div>
);

/// A caption on the frame's background, as the style draws it (a still of how its words appear).
const CaptionPreview: React.FC<{
  style: Style;
  captionStyle?: CaptionStyle;
  background: StyleBackground;
  portrait?: boolean;
  parts?: SampleLook;
}> = ({ style, captionStyle, background, portrait, parts }) => (
  <div
    className={cn(
      "flex items-end justify-center overflow-hidden rounded-control border border-studio-800 px-2 pb-3",
      portrait ? "mx-auto aspect-[9/16] w-28" : "h-20 w-full",
    )}
    style={{ background: backgroundCss(background) }}
    role="img"
    aria-label="A caption in this style"
  >
    <CaptionSample style={style} captionStyle={captionStyle} scale={portrait ? 0.85 : 1.1} parts={parts} />
  </div>
);

/// Styles: how the video's graphics, captions and frame look. The project wears one (picking
/// another is one undo step); changing a style changes it for every project that wears it, so
/// changes save by themselves a moment after you make them. Built-in styles never change: the
/// first change makes your own copy and dresses the project in it.
export const StylePanel: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const handle = openedProject?.projectHandle;
  const view = useStyles(handle, openedProject?.revision);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [draft, setDraft] = useState<{ name: string; style: Style }>();
  const [renaming, setRenaming] = useState<string>();
  const [asked, setMeasuring] = useState(false);
  // Measuring the camera's colours shows in the background list too, and goes on when this panel closes.
  const colourJob = useJobsStore((s) => s.jobs.find((j) => j.kind === "colour" && (j.state === "running" || j.state === "paused" || j.state === "stopping")));
  const askJob = useJobsStore((s) => s.ask);
  const measuring = asked || !!colourJob;
  const [colourNote, setColourNote] = useState<string>();
  const latest = useRef<{ change: (next: (style: Style) => Style) => void; name: string } | null>(null);
  const [fromReferences, setFromReferences] = useState(false);
  const [stills, setStills] = useState<LookStill[]>();
  const [previewing, setPreviewing] = useState(false);
  const [board, setBoard] = useState<LookBoard>();
  const [checking, setChecking] = useState(false);
  const lookCheck = async () => {
    if (!handle) return;
    setChecking(true);
    try {
      setBoard(await api.styleLookCheck(handle));
    } catch (err) {
      setError(String(err));
    } finally {
      setChecking(false);
    }
  };
  // The style's graphics coming in (KIT-9): null while they are drawn.
  const [moving, setMoving] = useState<StyleMoving[] | null>();
  const playGraphics = async (name: string, colorSet: ColorSet) => {
    if (moving !== undefined) {
      setMoving(undefined);
      return;
    }
    setMoving(null);
    try {
      setMoving(await api.stylePlay(name, colorSet, "graphics"));
    } catch (err) {
      setMoving(undefined);
      setError(String(err));
    }
  };
  const [plans, setPlans] = useState<InLinePlan[]>([]);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // What is being saved, so a save in flight is not overtaken by an older one.
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  // The copy the first change to a built-in made, while the project still wears the built-in:
  // later changes go into it, not into another numbered copy (ORG-2: "My gta 6 3").
  const copied = useRef<CopyInFlight | undefined>(undefined);

  const current = view?.styles.find((s) => s.name === view.projectStyle) ?? view?.styles[0];
  // The draft follows the project's style, unless it is the one being edited.
  useEffect(() => {
    if (current) copied.current = copyStillInFlight(copied.current, handle, current.name);
    // Still wearing the built-in while its copy is made: the draft stays on the copy.
    if (copied.current) return;
    if (current && current.name !== draft?.name) setDraft({ name: current.name, style: current.style });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.name, current, handle]);
  useEffect(() => {
    if (!handle) return;
    void api
      .graphicsInLinePlan(handle)
      .then(setPlans)
      .catch(() => setPlans([]));
  }, [handle, openedProject?.revision, view]);

  if (!openedProject || !view || !current || !draft) {
    return <p className="p-3 text-meta text-studio-500">Open a project to choose its style.</p>;
  }

  const useStyle = async (name: string) => {
    const project = useProjectStore.getState().openedProject;
    if (!project) return;
    try {
      applyOpenedProject(await api.projectStyleSet(project.projectHandle, project.revision, name));
      setStills(undefined);
    } catch (err) {
      setError(String(err));
    }
  };

  /** Saves `style` as the style being edited: a copy first when it is built in. */
  const save = (style: Style) => {
    const editing = view.styles.find((s) => s.name === draft.name);
    if (editing?.builtin && copied.current?.from === editing.name) {
      // A copy is made already: this change goes into it.
      const name = copied.current.name;
      setDraft({ name, style });
      saving.current = saving.current
        .then(() => api.styleSave({ name, previous: name, style }))
        .then(() => stylesChanged())
        .catch((err) => setError(String(err)));
      return;
    }
    if (editing?.builtin) {
      const name = freeName(view.styles, `My ${editing.name.toLowerCase()}`);
      copied.current = handle ? { project: handle, from: editing.name, name } : undefined;
      setDraft({ name, style });
      saving.current = saving.current
        .then(() => api.styleSave({ name, previous: editing.name, style }))
        .then(async () => {
          setNotice(`${editing.name} is built in, so your change went into a copy, "${name}", which this project now uses.`);
          await useStyle(name);
          stylesChanged();
        })
        .catch((err) => setError(String(err)));
      return;
    }
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      const name = draft.name;
      saving.current = saving.current
        .then(() => api.styleSave({ name, previous: name, style }))
        .then(() => stylesChanged())
        .catch((err) => setError(String(err)));
    }, 350);
  };
  const change = (next: (style: Style) => Style) => {
    const style = next(draft.style);
    setDraft({ ...draft, style });
    setStills(undefined);
    save(style);
  };

  const copy = async () => {
    const name = freeName(view.styles, `${draft.name} copy`);
    try {
      const style = structuredClone(draft.style);
      const own = view.styles.find((s) => s.name === draft.name);
      // Its files go with it, from the style's folder.
      if (own?.folder) {
        const at = (file?: string | null) => (file ? `${own.folder}/${file}` : file);
        style.logo = at(style.logo);
        style.references = style.references?.map((r) => ({ ...r, file: at(r.file) ?? r.file }));
      }
      await api.styleSave({ name, style });
      await useStyle(name);
      stylesChanged();
    } catch (err) {
      setError(String(err));
    }
  };
  const rename = async () => {
    const name = renaming?.trim();
    setRenaming(undefined);
    if (!name || name === draft.name) return;
    try {
      await saving.current;
      await api.styleSave({ name, previous: draft.name, style: draft.style });
      setDraft({ ...draft, name });
      // The project follows a renamed style by its old name; store the new one.
      await useStyle(name);
      stylesChanged();
    } catch (err) {
      setError(String(err));
    }
  };
  const remove = async () => {
    if (!window.confirm(`Remove the style "${draft.name}" for every project? Projects that wear it take App.`)) return;
    try {
      await api.styleRemove(draft.name);
      await useStyle("App");
      stylesChanged();
    } catch (err) {
      setError(String(err));
    }
  };
  const pickLogo = async () => {
    const path = await api.pickBrandFile("logo").catch(() => null);
    if (path) change((s) => ({ ...s, logo: path }));
  };
  const useColorSet = async (set: ColorSet) => {
    const project = useProjectStore.getState().openedProject;
    if (!project) return;
    try {
      applyOpenedProject(await api.projectColorSet(project.projectHandle, project.revision, set));
      setStills(undefined);
    } catch (err) {
      setError(String(err));
    }
  };
  const preview = async () => {
    setPreviewing(true);
    try {
      setStills(await api.stylePreview(openedProject.projectHandle, draft.style));
    } catch (err) {
      setError(String(err));
    } finally {
      setPreviewing(false);
    }
  };
  const bringInLine = async () => {
    const project = useProjectStore.getState().openedProject;
    if (!project) return;
    try {
      applyOpenedProject(await api.projectGraphicsInLine(project.projectHandle, project.revision, plans));
    } catch (err) {
      setError(String(err));
    }
  };

  const s = draft.style;
  const editing = view.styles.find((v) => v.name === draft.name);
  const set = <K extends "parts" | "graphics" | "captions" | "frame" | "portrait">(
    key: K,
    value: Partial<Style[K]>,
  ) =>
    change((was) => ({ ...was, [key]: { ...was[key], ...value } }));
  /** The screen's or the camera's colour. */
  const gradeOf = (of: "screen" | "camera"): Grade => ({ ...NEUTRAL_GRADE, ...s.frame[of].grade });
  const putGrade = (of: "screen" | "camera", value: Partial<Grade>) =>
    set("frame", { [of]: { ...s.frame[of], grade: { ...gradeOf(of), ...value } } });
  const luts = view.luts ?? [];
  const importLut = async (of: "screen" | "camera") => {
    if (!handle) return;
    try {
      const path = await api.pickLutSource();
      if (!path) return;
      const lut = await api.lutImport(handle, path);
      stylesChanged();
      putGrade(of, { lut, lutAmount: gradeOf(of).lut ? gradeOf(of).lutAmount : 1 });
    } catch (err) {
      setError(String(err));
    }
  };
  // Auto (GRD-1): the camera's sliders set from its own frames. Whatever else was changed while
  // it measured stays, so it is written through the panel's latest state.
  latest.current = { change, name: draft.name };
  const autoColour = async () => {
    if (!handle) return;
    const name = draft.name;
    setMeasuring(true);
    setColourNote(undefined);
    try {
      const { balanced, ...found } = await api.cameraColour(handle);
      if (latest.current?.name !== name) return;
      latest.current.change((was) => ({
        ...was,
        frame: { ...was.frame, camera: { ...was.frame.camera, grade: { ...NEUTRAL_GRADE, ...was.frame.camera.grade, ...found } } },
      }));
      setColourNote(
        !balanced
          ? "Nothing in the picture is clearly grey, so warmth and tint are left alone."
          : Object.values(found).some(Boolean)
            ? "Set from your footage. Move any slider to taste."
            : "Your camera needs no correction.",
      );
    } catch (err) {
      if (String(err).includes("Measuring was stopped")) setColourNote("Stopped. Nothing was changed.");
      else setError(String(err));
    } finally {
      setMeasuring(false);
    }
  };
  // The screen's or camera's colour (FX-5): the controls, then a .cube LUT on top.
  const gradeRows = (of: "screen" | "camera") => {
    const grade = gradeOf(of);
    const setGrade = (value: Partial<Grade>) => putGrade(of, value);
    const name = of === "screen" ? "Screen" : "Camera";
    return (
    <>
      <div className="flex items-center justify-between gap-2 pt-1">
        <p className="text-label text-studio-300">{name} colour</p>
        {of === "camera" && (
          <div className="flex items-center gap-1">
            {colourJob && (
              <>
                <Button size="sm" variant="ghost" onClick={() => void askJob(colourJob.id, colourJob.state === "paused" ? "resume" : "pause")} disabled={colourJob.state === "stopping"}>
                  {colourJob.state === "paused" ? "Resume" : "Pause"}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void askJob(colourJob.id, "cancel")} disabled={colourJob.state === "stopping"}>
                  Stop
                </Button>
              </>
            )}
            <Button size="sm" variant="secondary" onClick={() => void autoColour()} disabled={!handle || measuring} title="Fix brightness and white balance from your camera footage">
              {!measuring ? "Auto" : colourJob?.state === "paused" ? "Paused" : colourJob?.state === "stopping" ? "Stopping…" : `Measuring${colourJob?.fraction !== undefined ? ` ${Math.round(colourJob.fraction * 100)}%` : "…"}`}
            </Button>
          </div>
        )}
      </div>
      {of === "camera" && colourNote && <p role="status" className="text-meta text-studio-400">{colourNote}</p>}
      <GradeSliders grade={grade} onChange={setGrade} />
      <label className="flex items-center justify-between gap-2 text-label text-studio-400">
        <span>LUT</span>
        <select
          aria-label={`${name} LUT`}
          value={grade.lut}
          onChange={(e) => setGrade({ lut: e.target.value })}
          className="min-w-0 flex-1 bg-studio-800 text-studio-100 text-label rounded-sm px-1.5 py-0.5 border border-studio-700"
        >
          <option value="">None</option>
          {grade.lut && !luts.includes(grade.lut) && <option value={grade.lut}>{grade.lut} (not in this project)</option>}
          {luts.map((file) => (
            <option key={file} value={file}>
              {file}
            </option>
          ))}
        </select>
        <Button size="sm" variant="secondary" onClick={() => void importLut(of)} disabled={!handle} title="Import a 3D .cube LUT into this project">
          Import…
        </Button>
      </label>
      {grade.lut && (
        <RangeRow label="LUT amount" value={Math.round(grade.lutAmount * 100)} min={0} max={100} unit="%" onChange={(v) => setGrade({ lutAmount: v / 100 })} />
      )}
      {(grade.exposure || grade.contrast || grade.saturation || grade.warmth || grade.tint || grade.lut) ? (
        <Button size="sm" variant="ghost" onClick={() => setGrade(NEUTRAL_GRADE)}>
          As filmed
        </Button>
      ) : null}
    </>
    );
  };
  // The parts it joins (KIT-1): a palette, a type and surface, a motion pack.
  const colorSet: ColorSet = s.colorSet ?? view.colorSet ?? "light";
  const palette = view.parts.colours.find((p) => p.name === s.parts.colours);
  const roles = palette?.part[colorSet];
  const typePart = view.parts.type.find((p) => p.name === s.parts.type);
  const motionPack = view.parts.motion.find((p) => p.name === s.parts.motion);
  /** A change to one role goes into a palette of the user's own, made from this one when it is built in. */
  const setRole = async (role: keyof ColorRoles, value: string) => {
    if (!palette) return;
    const name = palette.builtin ? freeName(view.parts.colours, `${palette.name} own`) : palette.name;
    const part = { ...palette.part, [colorSet]: { ...palette.part[colorSet], [role]: value } };
    try {
      await api.stylePartSave({ kind: "colours", name, part });
      if (name !== s.parts.colours) set("parts", { colours: name });
      stylesChanged();
    } catch (err) {
      setError(String(err));
    }
  };
  const partRow = (kind: "colours" | "type" | "motion", label: string) => (
    <label className="flex items-center justify-between gap-2 text-label text-studio-400">
      <span className="w-16 shrink-0">{label}</span>
      <select
        aria-label={`${label} part`}
        value={s.parts[kind]}
        onChange={(e) => set("parts", { [kind]: e.target.value })}
        className={fieldClass}
      >
        {view.parts[kind].map((p) => (
          <option key={p.name} value={p.name} title={p.part.description}>
            {p.part.label || p.name}
            {p.builtin ? "" : " (yours)"}
          </option>
        ))}
      </select>
    </label>
  );

  return (
    <div className="pb-6">
      {error && (
        <Notice tone="danger" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}
      {notice && <Notice onDismiss={() => setNotice(undefined)}>{notice}</Notice>}
      <div className="p-2 space-y-1.5 border-b border-studio-800">
        <div className="flex flex-wrap items-center gap-1">
          {renaming === undefined ? (
            <select
              aria-label="The project's style"
              value={view.projectStyle ?? ""}
              onChange={(e) => void useStyle(e.target.value)}
              className={cn(fieldClass, "flex-[1_1_7rem]")}
              title="The style this project wears (one undo step to change)"
            >
              {view.styles.map((v) => (
                <option key={v.name} value={v.name}>
                  {v.name}
                  {v.builtin ? " (built in)" : ""}
                </option>
              ))}
            </select>
          ) : (
            <input
              aria-label="The style's new name"
              value={renaming}
              autoFocus
              maxLength={40}
              onChange={(e) => setRenaming(e.target.value)}
              onBlur={() => void rename()}
              onKeyDown={(e) => {
                if (e.key === "Enter") void rename();
                if (e.key === "Escape") setRenaming(undefined);
              }}
              className={fieldClass}
            />
          )}
          <IconButton icon={Copy} size="sm" label="Make a copy of this style" onClick={() => void copy()} />
          {!editing?.builtin && (
            <>
              <IconButton icon={Pencil} size="sm" label="Rename this style" onClick={() => setRenaming(draft.name)} />
              <IconButton icon={Trash2} size="sm" label="Remove this style" onClick={() => void remove()} />
            </>
          )}
          <IconButton
            icon={ImagePlus}
            size="sm"
            label="New style from references: pictures or clips whose look you want, made by your agent"
            onClick={() => setFromReferences(true)}
          />
          <IconButton
            icon={GalleryHorizontalEnd}
            size="sm"
            label="All styles: each as a card, with its parts"
            onClick={() => useSettingsWindow.getState().openStyle(null)}
          />
          <IconButton icon={FolderOpen} size="sm" label="Open the styles folder" onClick={() => void api.showInFinder(view.folder)} />
          <IconButton
            icon={checking ? Loader2 : LayoutGrid}
            size="sm"
            label="Look check: this video in its style and two more, with a graphic light and dark"
            disabled={checking || !handle}
            onClick={() => void lookCheck()}
          />
          <IconButton
            icon={moving === null ? Loader2 : Play}
            size="sm"
            label="Play this style's graphics: its chapter title and a card coming in"
            disabled={moving === null}
            onClick={() => void playGraphics(current.name, colorSet)}
          />
        </div>
        {fromReferences && <StyleFromReferences onClose={() => setFromReferences(false)} />}
        {board && (
          <button
            type="button"
            title={`${board.text}\n\nClick to close.`}
            onClick={() => setBoard(undefined)}
            className="block w-full"
          >
            <img src={board.image} alt="The look check: this video in each style" className="w-full rounded-sm border border-studio-800" />
          </button>
        )}
        {moving && moving.length > 0 && (
          <ul aria-label={`${current.name}'s graphics playing`} className="grid grid-cols-2 gap-1.5">
            {moving.map((m, i) => (
              <li key={m.label}>
                <figure className="space-y-0.5">
                  {/* The first sample ends the play: they all run as long. */}
                  <MovingPicture moving={m} alt={`${m.label}, playing`} onDone={i === 0 ? () => setMoving(undefined) : () => {}} />
                  <figcaption className="text-meta text-studio-500">{m.label}</figcaption>
                </figure>
              </li>
            ))}
          </ul>
        )}
        <p className="text-meta text-studio-500 leading-relaxed">
          {editing?.builtin
            ? "Built in: a change makes your own copy."
            : "Changes save as you make them, for every project that wears this style."}
        </p>
        <StyleSample style={s} parts={{ roles, fonts: typePart?.part.fonts }} />
      </div>

      <InspectorSection id="style-parts" title="Parts" icon={Palette}>
        {partRow("colours", "Colours")}
        {s.colorSet ? (
          <p className="text-meta text-studio-500 leading-relaxed">This style is always {s.colorSet}.</p>
        ) : (
          <Segmented
            label="Colour set"
            size="sm"
            className="w-full"
            value={colorSet}
            onChange={(v) => void useColorSet(v as ColorSet)}
            options={[
              { value: "light", label: "Light", title: "This project, its shorts and clips wear the palette's light set" },
              { value: "dark", label: "Dark", title: "This project, its shorts and clips wear the palette's dark set" },
            ]}
          />
        )}
        {roles && (
          <MoreSettings>
            <div className="grid grid-cols-2 gap-x-3 gap-y-1.5">
              {view.parts.roles.map((role) => (
                <ColorRow key={role} label={role} value={roles[role]} onChange={(v) => void setRole(role, v)} />
              ))}
            </div>
          </MoreSettings>
        )}
        {partRow("type", "Type")}
        {typePart && <p className="text-meta text-studio-500 leading-relaxed">{typePart.part.description}</p>}
        {partRow("motion", "Motion")}
        {motionPack && <p className="text-meta text-studio-500 leading-relaxed">{motionPack.part.description}</p>}
        <div className="flex items-center gap-2">
          <span className="flex-1 text-label text-studio-400 truncate">
            Logo{s.logo ? `: ${fileName(s.logo)}` : ""}
          </span>
          <Button size="sm" variant="ghost" onClick={() => void pickLogo()}>
            {s.logo ? "Change" : "Choose…"}
          </Button>
          {s.logo && <IconButton icon={Trash2} size="sm" label="Forget the logo" onClick={() => change((was) => ({ ...was, logo: null }))} />}
        </div>
      </InspectorSection>

      <InspectorSection id="style-graphics" title="Graphics" icon={Sparkles}>
        <MoreSettings>
          {LOOK_CONTROLS.map((control) => (
            <RangeRow
              key={control.id}
              label={control.label}
              value={s.graphics[control.id]}
              min={control.min}
              max={control.max}
              step={0.05}
              unit="×"
              onChange={(value) => set("graphics", { [control.id]: value })}
            />
          ))}
        </MoreSettings>
        {stills && stills.length > 0 && (
          <div className="grid grid-cols-3 gap-1">
            {stills.map((still) => (
              <img key={still.assetId} src={still.image} alt={still.name} title={still.name} className="w-full rounded-sm border border-studio-800" />
            ))}
          </div>
        )}
        <div className="flex items-center gap-1.5">
          <span className="flex-1 text-meta text-studio-500">
            {view.own.length > 0
              ? `Their own: ${view.own.map(([name, style, tokens]) => `${name} (${[style, ...tokens].filter(Boolean).join(", ")})`).join("; ")}`
              : "Every graphic follows the style"}
          </span>
          <Button size="sm" variant="ghost" icon={previewing ? Loader2 : Eye} disabled={previewing} onClick={() => void preview()}>
            Preview
          </Button>
        </div>
        {plans.length > 0 && (
          <div className="flex items-center gap-1.5 rounded-control border border-studio-800 bg-studio-850 px-2 py-1.5">
            <span className="flex-1 text-meta text-studio-400" title={plans.map((p) => `${p.name}: ${p.changes.join("; ")}`).join("\n")}>
              {plans.length === 1 ? "1 graphic doesn't" : `${plans.length} graphics don't`} follow the style
            </span>
            <Button size="sm" variant="ghost" icon={Wand2} onClick={() => void bringInLine()}>
              Bring in line
            </Button>
          </div>
        )}
      </InspectorSection>

      <InspectorSection
        id="style-sound-hits"
        title="Sound hits"
        icon={Volume2}
        help="How dense the sounds on graphic moments and the hype pass's hits can get: at most this many in any minute, and at least this far apart."
      >
        <RangeRow
          label="Hits a minute, at most"
          value={s.sound?.perMinute ?? SOUND_PER_MINUTE}
          min={1}
          max={30}
          unit=""
          onChange={(perMinute) => change((style) => ({ ...style, sound: { ...style.sound, perMinute } }))}
        />
        <RangeRow
          label="Seconds apart, at least"
          value={s.sound?.gapS ?? SOUND_GAP_S}
          min={0.5}
          max={10}
          step={0.1}
          unit="s"
          onChange={(gapS) => change((style) => ({ ...style, sound: { ...style.sound, gapS } }))}
        />
      </InspectorSection>

      <InspectorSection
        id="style-kinds"
        title="Motion and its own graphics"
        icon={Shapes}
        help="Motion is how its graphics move, in words. Which graphics a video uses, and when, is its preset's; here a style can bring up to 4 of its own, each used in place of the preset's for one kind (its name in the preset, like verdict)."
      >
        <StyleMotionEditor style={s} onChange={change} />
      </InspectorSection>

      <InspectorSection id="style-captions" title="Captions" icon={Captions}>
        <CaptionPreview style={s} background={s.frame.background} parts={{ roles, fonts: typePart?.part.fonts }} />
        <Field label="Words appear">
          <Segmented<CaptionStyle>
            label="Words appear"
            size="sm"
            className="w-full"
            value={s.captions.style}
            onChange={(style) => set("captions", { style })}
            options={CAPTION_STYLES.map(([value, label, title]) => ({ value, label, title }))}
          />
        </Field>
        <MoreSettings>
          <label className="flex items-center justify-between text-label text-studio-400">
            <span>Weight</span>
            <select
              value={s.captions.weight}
              onChange={(e) => set("captions", { weight: Number(e.target.value) })}
              className="bg-studio-800 text-studio-100 text-label rounded-sm px-1.5 py-0.5 border border-studio-700"
            >
              {CAPTION_WEIGHTS.map(([weight, label]) => (
                <option key={weight} value={weight}>
                  {weight === 0 ? "The graphics' titles" : label}
                </option>
              ))}
            </select>
          </label>
        </MoreSettings>
        <ColorRow label="Text colour" value={s.captions.textColor} onChange={(textColor) => set("captions", { textColor })} />
        <Toggle
          label="Emphasis word in colour"
          hint="Each caption's emphasis word, drawn in the emphasis colour (the brand's accent unless set)"
          checked={s.captions.emphasis}
          onChange={(emphasis) => set("captions", { emphasis })}
        />
        <MoreSettings>
          {s.captions.emphasis && (
            <label className="flex items-center justify-between text-label text-studio-400">
              <span>Emphasis colour</span>
              <span className="flex items-center gap-2">
                <button
                  type="button"
                  className="text-meta text-studio-400 hover:text-white hover:underline"
                  onClick={() => set("captions", { emphasisColor: s.captions.emphasisColor ? "" : "#FACC15" })}
                >
                  {s.captions.emphasisColor ? "Use the accent" : "The accent"}
                </button>
                {s.captions.emphasisColor && (
                  <input
                    type="color"
                    value={s.captions.emphasisColor.toLowerCase()}
                    onChange={(e) => set("captions", { emphasisColor: e.target.value.toUpperCase() })}
                    className="w-12 h-6 bg-studio-850 border border-studio-800 rounded-sm cursor-pointer"
                  />
                )}
              </span>
            </label>
          )}
          {s.captions.emphasis && (
            <>
              <RangeRow
                label="Emphasis word size"
                value={Math.round((s.captions.emphasisSize ?? 1) * 100)}
                min={100}
                max={160}
                unit="%"
                onChange={(pct) => set("captions", { emphasisSize: pct / 100 })}
              />
              <Toggle
                label="Pill behind it"
                hint="A pill in the emphasis colour behind the emphasis word"
                checked={s.captions.emphasisPill ?? false}
                onChange={(emphasisPill) => set("captions", { emphasisPill })}
              />
              <RangeRow
                label="Own line, bigger (100% off)"
                value={Math.round((s.captions.stackSize ?? 1) * 100)}
                min={100}
                max={220}
                unit="%"
                onChange={(pct) => set("captions", { stackSize: pct / 100 })}
              />
            </>
          )}
          <Toggle
            label="Soft dark blur behind the words"
            hint="So light words read on a white page. Where the camera fills the picture, the words also stay off the face"
            checked={s.captions.softShade ?? false}
            onChange={(softShade) => set("captions", { softShade })}
          />
        </MoreSettings>
        <MoreSettings>
          <Toggle label="Outline" checked={s.captions.outline} onChange={(outline) => set("captions", { outline })} />
          {s.captions.outline && (
            <RangeRow
              label="Outline width"
              value={Math.round((s.captions.outlineWidth ?? 1) * 100)}
              min={50}
              max={300}
              unit="%"
              onChange={(pct) => set("captions", { outlineWidth: pct / 100 })}
            />
          )}
          {s.captions.style === "highlight" && (
            <ColorRow
              label="Word being said"
              value={s.captions.activeColor ?? "#FACC15"}
              onChange={(activeColor) => set("captions", { activeColor })}
            />
          )}
          <Toggle
            label="Box behind the text"
            checked={s.captions.box.on}
            onChange={(on) => set("captions", { box: { ...s.captions.box, on } })}
          />
          {s.captions.box.on && (
            <>
              <ColorRow label="Box colour" value={s.captions.box.color} onChange={(color) => set("captions", { box: { ...s.captions.box, color } })} />
              <RangeRow
                label="Box opacity"
                value={Math.round(s.captions.box.opacity * 100)}
                min={0}
                max={100}
                unit="%"
                onChange={(pct) => set("captions", { box: { ...s.captions.box, opacity: pct / 100 } })}
              />
            </>
          )}
        </MoreSettings>
      </InspectorSection>

      <InspectorSection id="style-frame" title="Frame" icon={Frame}>
        <BackgroundEditor value={s.frame.background} onChange={(background) => set("frame", { background })} />
        {openedProject.layout?.wallpaperAsset && (
          <p className="text-meta text-studio-500">This project shows its own image instead (Video page).</p>
        )}
        <MoreSettings>
          <RangeRow
            label="Screen corners"
            value={s.frame.screen.cornerRadiusPx}
            min={0}
            max={32}
            unit="px"
            onChange={(cornerRadiusPx) => set("frame", { screen: { ...s.frame.screen, cornerRadiusPx } })}
          />
          <RangeRow
            label="Screen shadow"
            value={s.frame.screen.shadowBlurPx}
            min={0}
            max={40}
            unit="px"
            onChange={(shadowBlurPx) => set("frame", { screen: { ...s.frame.screen, shadowBlurPx } })}
          />
          <RangeRow
            label="Screen 3D turn"
            value={s.frame.screen.turnDeg}
            min={-25}
            max={25}
            unit="°"
            onChange={(turnDeg) => set("frame", { screen: { ...s.frame.screen, turnDeg } })}
          />
          <RangeRow
            label="Screen 3D lean"
            value={s.frame.screen.leanDeg}
            min={-25}
            max={25}
            unit="°"
            onChange={(leanDeg) => set("frame", { screen: { ...s.frame.screen, leanDeg } })}
          />
          <Toggle
            label="Camera shadow"
            checked={s.frame.camera.shadow}
            onChange={(shadow) => set("frame", { camera: { ...s.frame.camera, shadow } })}
          />
        </MoreSettings>
        <CameraBorder camera={s.frame.camera} onChange={(camera) => set("frame", { camera })} />
        <Field label="Behind the person">
          <Segmented<CameraBackdrop>
            label="Behind the person in the camera"
            size="sm"
            className="w-full"
            value={s.frame.camera.background ?? "none"}
            onChange={(background) => set("frame", { camera: { ...s.frame.camera, background } })}
            options={[
              { value: "none", label: "As filmed", title: "The camera as it was recorded" },
              { value: "blur", label: "Blur", title: "The room behind you blurred" },
              { value: "remove", label: "Remove", title: "Only you: what is behind the camera shows through" },
              { value: "color", label: "Colour", title: "One colour behind you" },
            ]}
          />
        </Field>
        {s.frame.camera.background === "color" && (
          <ColorRow
            label="Background colour"
            value={s.frame.camera.backgroundColor ?? "#1F2937"}
            onChange={(backgroundColor) => set("frame", { camera: { ...s.frame.camera, backgroundColor } })}
          />
        )}
        {s.frame.camera.background && s.frame.camera.background !== "none" && (
          <p className="text-meta text-studio-500">
            The app finds you in the camera once, in the background; until then the camera shows as filmed.
          </p>
        )}
        {gradeRows("screen")}
        {gradeRows("camera")}
      </InspectorSection>

      <InspectorSection id="style-portrait" title="At 9:16 (shorts)" icon={Smartphone}>
        <MoreSettings>
          <p className="text-meta text-studio-500">Graphics in a short, times the style&apos;s:</p>
          {SHORTS_LOOK_CONTROLS.map((control) => (
            <RangeRow
              key={control.id}
              label={control.label}
              value={s.portrait.graphics[control.id]}
              min={0.5}
              max={2}
              step={0.05}
              unit="×"
              onChange={(value) => set("portrait", { graphics: { ...s.portrait.graphics, [control.id]: value } })}
            />
          ))}
        </MoreSettings>
        <CaptionPreview
          style={s}
          captionStyle={s.portrait.captionStyle ?? undefined}
          background={s.portrait.background ?? s.frame.background}
          portrait
          parts={{ roles, fonts: typePart?.part.fonts }}
        />
        <Field label="Words appear">
          <Segmented<"same" | CaptionStyle>
            label="Caption words at 9:16"
            size="sm"
            className="w-full"
            value={s.portrait.captionStyle ?? "same"}
            onChange={(v) => set("portrait", { captionStyle: v === "same" ? null : v })}
            options={[
              { value: "same", label: "Same", title: "As the captions above" },
              ...CAPTION_STYLES.map(([value, label, title]) => ({ value, label, title })),
            ]}
          />
        </Field>
        <Toggle
          label="A background of its own"
          checked={!!s.portrait.background}
          onChange={(own) => set("portrait", { background: own ? { ...s.frame.background } : null })}
        />
        {s.portrait.background && (
          <BackgroundEditor value={s.portrait.background} onChange={(background) => set("portrait", { background })} />
        )}
      </InspectorSection>
    </div>
  );
};

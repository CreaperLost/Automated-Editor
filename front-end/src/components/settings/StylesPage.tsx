import React, { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Check, Copy, Download, FolderOpen, ImagePlus, Loader2, Play, Search, Square, Trash2, Upload } from "lucide-react";
import { api, isTauriEnvironment } from "../../lib/ipc";
import type { ColorSet, StyleMoving, StylePlayPart, StylesView, StyleStills, StyleView } from "../../lib/types";
import { exportedNotice, freeStyleName, importedNotice, styleCounts, styleDescription, styleGroups } from "../../lib/styleList";
import { useProjectStore } from "../../stores/projectStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { stylesChanged, useStyles } from "../graphics/graphicsEvents";
import { StyleFromReferences } from "../style/StyleFromReferences";
import { StyleSample, type SampleLook } from "../style/StyleSample";
import { Badge, Button, IconButton } from "../ui";

/** The colours (in the project's colour set) and fonts a style's parts give its sketch. */
function sampleLook(view: StylesView, style: StyleView): SampleLook {
  const palette = view.parts.colours.find((p) => p.name === style.style.parts.colours);
  const type = view.parts.type.find((p) => p.name === style.style.parts.type);
  return { roles: palette?.part[view.colorSet ?? "light"], fonts: type?.part.fonts };
}

/** Stills already drawn, by style, its contents and colour set. */
const drawnStills = new Map<string, StyleStills | null>();
/** One style is drawn at a time: each may start the renderer for a few seconds. */
let stillsQueue: Promise<unknown> = Promise.resolve();

/** Style `style`'s look as stills, drawn in turn; a changed style draws again (UI-17). */
function useStyleStills(style: StyleView, colorSet: ColorSet) {
  const key = `${colorSet}:${JSON.stringify(style.style)}:${style.design}`;
  const [stills, setStills] = useState<StyleStills | null | undefined>(() => drawnStills.get(key));
  useEffect(() => {
    if (!isTauriEnvironment()) return;
    if (drawnStills.has(key)) {
      setStills(drawnStills.get(key));
      return;
    }
    setStills(undefined);
    let stale = false;
    stillsQueue = stillsQueue.then(async () => {
      if (stale) return;
      let drawn: StyleStills | null = null;
      try {
        drawn = await api.styleStills(style.name, colorSet);
      } catch {
        // The sketch stays.
      }
      drawnStills.set(key, drawn);
      if (!stale) setStills(drawn);
    });
    return () => {
      stale = true;
    };
  }, [key, style.name, colorSet]);
  return stills;
}

/** A card's picture: the style's chapter title as rendered, else the sketch of its look. */
const StylePicture: React.FC<{ view: StylesView; style: StyleView }> = ({ view, style }) => {
  const stills = useStyleStills(style, view.colorSet ?? "light");
  const title = stills?.graphics[0];
  return title ? (
    <img src={title.image} alt={`${style.name}: ${title.label.toLowerCase()}`} className="w-full aspect-video rounded-sm object-cover" />
  ) : (
    <StyleSample style={style.style} parts={sampleLook(view, style)} />
  );
};

/** A sample playing: its frames in turn, 0.1 s apart, then `onDone`. */
const MovingPicture: React.FC<{ moving: StyleMoving; alt: string; onDone: () => void }> = ({ moving, alt, onDone }) => {
  const [at, setAt] = useState(0);
  const done = useRef(onDone);
  done.current = onDone;
  useEffect(() => {
    setAt(0);
    let n = 0;
    // A one-frame sample still shows for a moment.
    const last = Math.max(moving.frames.length - 1, 10);
    const timer = window.setInterval(() => {
      n += 1;
      if (n > last) {
        window.clearInterval(timer);
        done.current();
        return;
      }
      setAt(Math.min(n, moving.frames.length - 1));
    }, 100);
    return () => window.clearInterval(timer);
  }, [moving]);
  return <img src={moving.frames[at]} alt={alt} className="w-full aspect-video rounded-sm object-cover" />;
};

/** A style's page picture: its caption, chapter title and card as drawn (the sketch until they
 * are), or the part playing. */
const StyleStillsView: React.FC<{
  view: StylesView;
  style: StyleView;
  stills: StyleStills | null | undefined;
  playing: StyleMoving[] | null;
  onPlayed: () => void;
}> = ({ view, style, stills, playing, onPlayed }) => {
  if (playing) {
    return (
      <ul aria-label={`${style.name} playing`} className="grid grid-cols-1 min-[420px]:grid-cols-2 gap-2">
        {playing.map((moving, i) => (
          <li key={moving.label} className={i === 0 ? "min-[420px]:col-span-2" : undefined}>
            <figure className="space-y-0.5">
              {/* The first sample ends the play: they all run as long. */}
              <MovingPicture moving={moving} alt={`${style.name}: ${moving.label.toLowerCase()} playing`} onDone={i === 0 ? onPlayed : () => {}} />
              <figcaption className="text-meta text-studio-500">{moving.label}, playing</figcaption>
            </figure>
          </li>
        ))}
      </ul>
    );
  }
  if (!stills) return <StyleSample style={style.style} parts={sampleLook(view, style)} />;
  const shown = [...stills.graphics, { label: "Caption", image: stills.caption }];
  return (
    <div className="space-y-1">
      <ul aria-label={`${style.name} as drawn`} className="grid grid-cols-1 min-[420px]:grid-cols-2 gap-2">
        {shown.map((still, i) => (
          <li key={still.label} className={i === 0 ? "min-[420px]:col-span-2" : undefined}>
            <figure className="space-y-0.5">
              <img src={still.image} alt={`${style.name}: ${still.label.toLowerCase()}`} className="w-full aspect-video rounded-sm object-cover" />
              <figcaption className="text-meta text-studio-500">{still.label}</figcaption>
            </figure>
          </li>
        ))}
      </ul>
      {stills.note && <p className="text-meta text-studio-500">{stills.note}.</p>}
    </div>
  );
};

/** A line saying what the last import or export did. */
const Notice: React.FC<{ text: string | null; onClose: () => void }> = ({ text, onClose }) =>
  text ? (
    <p role="status" className="flex items-start gap-2 rounded-control border border-studio-800 px-3 py-2 text-meta text-studio-300">
      <span className="flex-1">{text}</span>
      <button type="button" className="text-studio-500 hover:text-studio-200" onClick={onClose}>
        OK
      </button>
    </p>
  ) : null;

/// Styles, a page of Settings (UI-17): every style as a card with its chapter title as drawn
/// (a sketch of its look until then, or without the renderer), its line of description and
/// what it holds; the user's own first, the built-ins below to start from. A card opens the
/// style's page: its chapter title, card and caption as drawn, and its parts (captions,
/// graphics, motion, sounds), with Use for this video, Make a copy and Remove. "Copy from a video" starts the
/// style-copying flow (a request the user's agent picks up).
export const StylesPage: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const project = useProjectStore((s) => s.openedProject);
  const view = useStyles(project?.projectHandle, project?.revision);
  const open = useSettingsWindow((s) => s.style);
  const openStyle = useSettingsWindow((s) => s.openStyle);
  const [query, setQuery] = useState("");
  const [copying, setCopying] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const groups = useMemo(() => (view ? styleGroups(view.styles, query, view.parts) : undefined), [view, query]);

  if (open) {
    const style = view?.styles.find((s) => s.name.toLowerCase() === open.toLowerCase());
    if (!view || !style) {
      return (
        <div className="space-y-3 text-label text-studio-400">
          <p>{view ? `There is no style “${open}”.` : `Opening ${open}…`}</p>
          <Button size="sm" variant="ghost" icon={ArrowLeft} onClick={() => openStyle(null)}>
            All styles
          </Button>
        </div>
      );
    }
    return (
      <div className="space-y-3">
        <Notice text={notice} onClose={() => setNotice(null)} />
        <StyleDetail key={style.name} view={view} style={style} onError={onError} onNotice={setNotice} />
      </div>
    );
  }

  const importStyle = async () => {
    try {
      const imported = await api.styleImport();
      if (!imported) return;
      stylesChanged();
      setNotice(importedNotice(imported));
      openStyle(imported.name);
    } catch (err) {
      onError(String(err));
    }
  };

  const grid = (label: string, styles: StyleView[]) => (
    <ul aria-label={label} className="grid grid-cols-1 min-[560px]:grid-cols-2 gap-3">
      {styles.map((s) => (
        <li key={s.name}>
          <button
            type="button"
            onClick={() => openStyle(s.name)}
            aria-label={s.name}
            className="w-full text-left rounded-control border border-studio-800 p-2 space-y-1.5 hover:border-studio-600 hover:bg-studio-850 focus-visible:border-accent-500 outline-hidden"
          >
            {view && <StylePicture view={view} style={s} />}
            <span className="flex items-center gap-2">
              <span className="font-medium text-studio-100 truncate">{s.name}</span>
              {s.name === view?.projectStyle && <Badge tone="accent">This video</Badge>}
            </span>
            <span className="block text-meta text-studio-400 line-clamp-2 min-h-[2lh]">
              {view ? styleDescription(s, view.parts) : ""}
            </span>
            <span className="block text-meta text-studio-500 truncate">{styleCounts(s)}</span>
          </button>
        </li>
      ))}
    </ul>
  );

  return (
    <div className="space-y-5 text-label">
      <p className="text-studio-400">
        A style is how a video looks: its colours and fonts, captions, graphics, motion and sounds. Click one to see its
        parts. Change the open video&apos;s style in the Style panel.
      </p>

      <div className="flex flex-wrap items-center gap-2">
        <label className="relative flex-1 min-w-[12rem]">
          <Search className="absolute left-2 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-studio-500" aria-hidden />
          <input
            type="search"
            aria-label="Search styles"
            placeholder="Search by name or description"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="ui-field w-full pl-7"
          />
        </label>
        <Button size="sm" variant="primary" icon={ImagePlus} onClick={() => setCopying(true)}>
          Copy from a video
        </Button>
        <Button size="sm" variant="secondary" icon={Upload} onClick={() => void importStyle()}>
          Import…
        </Button>
        {view && (
          <IconButton icon={FolderOpen} size="sm" label="Open the styles folder" onClick={() => void api.showInFinder(view.folder)} />
        )}
      </div>

      <Notice text={notice} onClose={() => setNotice(null)} />

      {groups && (
        <section className="space-y-2">
          <h3 className="text-label font-semibold text-studio-300">Your styles</h3>
          {groups.own.length > 0 ? (
            grid("Your styles", groups.own)
          ) : (
            <p className="text-meta text-studio-500">
              {query.trim()
                ? `None of yours matches “${query.trim()}”.`
                : "None yet. Copy one from a video, import a style file, or open a built-in below and make a copy."}
            </p>
          )}
        </section>
      )}
      {groups && groups.builtin.length > 0 && (
        <section className="space-y-2">
          <h3 className="text-label font-semibold text-studio-300">Built in, to start from</h3>
          {grid("Built-in styles", groups.builtin)}
        </section>
      )}

      {copying && <StyleFromReferences onClose={() => setCopying(false)} />}
    </div>
  );
};

/** A part of the style, as a heading and its lines. */
const Part: React.FC<{ title: string; lines: string[]; empty: string; play?: PlayButton }> = ({ title, lines, empty, play }) => (
  <section className="space-y-1" aria-label={title}>
    <h4 className="flex items-center gap-1 text-label font-semibold text-studio-300">
      <span className="flex-1">{title}</span>
      {play && (
        <IconButton
          icon={play.state === "loading" ? Loader2 : play.state === "playing" ? Square : Play}
          size="sm"
          label={`${play.state === "idle" ? "Play" : "Stop"} the ${play.what}`}
          onClick={play.onClick}
        />
      )}
    </h4>
    {lines.length ? (
      <ul className="space-y-0.5 text-meta text-studio-400">
        {lines.map((line, i) => (
          <li key={i}>{line}</li>
        ))}
      </ul>
    ) : (
      <p className="text-meta text-studio-500">{empty}</p>
    )}
  </section>
);

/** A part's play button: what it plays, and whether it is playing. */
interface PlayButton {
  /** What it plays, as in "Play the captions". */
  what: string;
  state: "idle" | "loading" | "playing";
  onClick: () => void;
}

/** What plays on a style's page: a part as it moves, or its sounds. */
type Playing = { part: StylePlayPart | "motion" | "sounds"; moving: StyleMoving[] | null };

/** One style's page: a big sketch, its description, and its parts on the right. */
const StyleDetail: React.FC<{
  view: StylesView;
  style: StyleView;
  onError: (message: string) => void;
  onNotice: (text: string) => void;
}> = ({ view, style, onError, onNotice }) => {
  const project = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const openStyle = useSettingsWindow((s) => s.openStyle);
  const [removing, setRemoving] = useState(false);
  const s = style.style;
  const motion = view.parts.motion.find((p) => p.name === s.parts.motion);
  const palette = view.parts.colours.find((p) => p.name === s.parts.colours);
  const type = view.parts.type.find((p) => p.name === s.parts.type);
  const caption = s.captions;
  const isProjects = style.name === view.projectStyle;
  const colorSet = view.colorSet ?? "light";
  const stills = useStyleStills(style, colorSet);
  const [playing, setPlaying] = useState<Playing | null>(null);
  const audio = useRef<HTMLAudioElement | null>(null);
  const playId = useRef(0);
  const cues = (s.sound?.cues ?? []).filter((c) => c.sound);
  useEffect(() => () => audio.current?.pause(), []);

  const stop = () => {
    playId.current += 1;
    audio.current?.pause();
    audio.current = null;
    setPlaying(null);
  };
  /** Plays `part` (motion shows in the graphics coming in), or stops it when it is playing. */
  const play = async (part: Playing["part"]) => {
    const was = playing?.part;
    stop();
    if (was === part) return;
    const id = playId.current;
    setPlaying({ part, moving: null });
    try {
      if (part === "sounds") {
        // Each cue's sound in turn.
        for (const cue of cues) {
          const player = new Audio(await api.soundLibraryPreview(cue.sound));
          if (playId.current !== id) return;
          audio.current = player;
          setPlaying({ part, moving: [] });
          await new Promise<void>((done, fail) => {
            player.onended = () => done();
            player.onpause = () => done();
            player.onerror = () => fail(new Error(`${cue.role}: the sound did not play`));
            player.play().catch(fail);
          });
          if (playId.current !== id) return;
        }
        stop();
        return;
      }
      const moving = await api.stylePlay(style.name, colorSet, part === "motion" ? "graphics" : part);
      if (playId.current === id) setPlaying({ part, moving });
    } catch (err) {
      if (playId.current === id) stop();
      onError(String(err));
    }
  };
  const playButton = (part: Playing["part"], what: string): PlayButton => ({
    what,
    state: playing?.part !== part ? "idle" : playing.moving ? "playing" : "loading",
    onClick: () => void play(part),
  });
  // The graphics play with the renderer only: the stills say when it is missing.
  const graphicsPlay = stills?.note ? undefined : true;

  const use = async () => {
    const opened = useProjectStore.getState().openedProject;
    if (!opened) return;
    try {
      applyOpenedProject(await api.projectStyleSet(opened.projectHandle, opened.revision, style.name));
    } catch (err) {
      onError(String(err));
    }
  };
  const copy = async () => {
    const name = freeStyleName(view.styles, style.builtin ? `My ${style.name.toLowerCase()}` : `${style.name} copy`);
    // A new style, never `previous` (that would rename this one); its files go with it.
    const copied = structuredClone(s);
    if (style.folder) {
      const at = (file?: string | null) => (file ? `${style.folder}/${file}` : file);
      copied.logo = at(copied.logo);
      copied.references = copied.references?.map((r) => ({ ...r, file: at(r.file) ?? r.file }));
    }
    try {
      await api.styleSave({ name, style: copied, design: style.design || null });
      stylesChanged();
      openStyle(name);
    } catch (err) {
      onError(String(err));
    }
  };
  const exportStyle = async () => {
    try {
      const exported = await api.styleExport(style.name);
      if (exported) onNotice(exportedNotice(exported));
    } catch (err) {
      onError(String(err));
    }
  };
  const remove = async () => {
    try {
      await api.styleRemove(style.name);
      stylesChanged();
      openStyle(null);
    } catch (err) {
      onError(String(err));
    }
  };

  const captionLine = [
    `${caption.style[0].toUpperCase()}${caption.style.slice(1)} captions`,
    caption.weight ? `weight ${caption.weight}` : "",
    caption.emphasis ? "one word in colour" : "",
    caption.outline ? "outlined" : "",
    caption.box?.on ? "on a box" : "",
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <div className="space-y-4 text-label" role="region" aria-label={`${style.name} style`}>
      <div className="flex flex-wrap items-center gap-2">
        <IconButton icon={ArrowLeft} size="sm" label="All styles" onClick={() => openStyle(null)} />
        <h3 className="text-body font-semibold text-studio-100 truncate">{style.name}</h3>
        {style.builtin && <Badge>Built in</Badge>}
        {isProjects && <Badge tone="accent">This video</Badge>}
        <span className="flex-1" />
        {project && !isProjects && (
          <Button size="sm" variant="primary" icon={Check} onClick={() => void use()}>
            Use for this video
          </Button>
        )}
        <Button size="sm" variant="secondary" icon={Copy} onClick={() => void copy()}>
          Make a copy
        </Button>
        {!style.builtin && (
          <Button size="sm" variant="secondary" icon={Download} onClick={() => void exportStyle()}>
            Export…
          </Button>
        )}
        {!style.builtin &&
          (removing ? (
            <Button size="sm" variant="danger" icon={Trash2} onClick={() => void remove()} onBlur={() => setRemoving(false)} autoFocus>
              Remove it
            </Button>
          ) : (
            <IconButton icon={Trash2} size="sm" label="Remove this style" onClick={() => setRemoving(true)} />
          ))}
      </div>

      <div className="grid gap-4 md:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <div className="space-y-2 min-w-0">
          <StyleStillsView
            view={view}
            style={style}
            stills={stills}
            playing={playing && playing.part !== "sounds" ? playing.moving : null}
            onPlayed={() => setPlaying(null)}
          />
          <p className="text-studio-300">{styleDescription(style, view.parts)}</p>
          {style.design && (
            <details className="rounded-control border border-studio-800">
              <summary className="px-3 py-1.5 cursor-pointer select-none text-studio-200">Its design in words</summary>
              <pre className="px-3 pb-2 whitespace-pre-wrap font-sans text-meta text-studio-400">{style.design}</pre>
            </details>
          )}
          {style.builtin && (
            <p className="text-meta text-studio-500">Built in: make a copy to change it in the Style panel.</p>
          )}
        </div>
        <div className="space-y-3 min-w-0">
          <Part
            title="Colours and type"
            lines={[
              palette ? `${palette.part.label}: ${palette.part.description}` : s.parts.colours,
              `Type and surface: ${type?.part.label ?? s.parts.type}${type?.part.fonts?.title?.family ? `, ${type.part.fonts.title.family}` : ""}`,
            ]}
            empty=""
          />
          <Part title="Captions" lines={[captionLine]} empty="" play={playButton("caption", "captions")} />
          <Part
            title="Graphics"
            lines={(s.kinds ?? []).map((k) => (k.job ? `${k.name}: ${k.job}` : k.name))}
            empty="No kinds of its own: the agent picks from every template."
            play={graphicsPlay && playButton("graphics", "graphics")}
          />
          <Part
            title="Motion and transitions"
            lines={[...(motion ? [`${motion.part.label}: ${motion.part.description}`] : []), ...(s.motion ?? [])]}
            empty="The app's motion."
            play={graphicsPlay && playButton("motion", "motion")}
          />
          <Part
            title="Sounds"
            lines={[
              ...(s.sound?.policy ? [s.sound.policy] : []),
              ...(s.sound?.cues ?? []).map((c) => `${c.role}: ${c.sound}`),
              // The hit numbers, once it has sounds or numbers of its own.
              ...(cues.length || s.sound?.perMinute != null || s.sound?.gapS != null
                ? [`Hits: at most ${s.sound?.perMinute ?? 6} a minute, ${s.sound?.gapS ?? 1.5} s apart`]
                : []),
            ]}
            empty="None: graphics come in silently."
            play={cues.length ? playButton("sounds", "sounds") : undefined}
          />
        </div>
      </div>
    </div>
  );
};

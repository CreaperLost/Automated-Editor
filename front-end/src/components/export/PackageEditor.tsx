import React, { useEffect, useRef, useState } from "react";
import { Film, ImagePlus, Images, Languages, Loader2, Search, Sparkles, X } from "lucide-react";
import { api } from "../../lib/ipc";
import { packageSaver } from "../../lib/packageSaver";
import type { Photo, PublishPackage, PublishPackageView, PublishPlace, TregKeyword } from "../../lib/types";
import { MAX_CAPTION, madeCaption, placeName } from "../../lib/places";
import { useProjectStore } from "../../stores/projectStore";
import { useSection } from "../../stores/sectionStore";
import { Button, Switch, cn } from "../ui";
import { AgentMark } from "./AsOnYouTube";

/** Pictures to put in a drawing; styles to copy are picked on the Thumbnails page. */
const things = (all: Photo[] | null) => (all ?? []).filter((p) => p.kind !== "look");

/** What a package still lacks for YouTube, in a few words; empty when it has it all. */
export function packageGaps(view: PublishPackageView | null): string[] {
  if (!view) return [];
  const p = view.package;
  const gaps: string[] = [];
  if (!p.title.trim()) gaps.push("a title");
  if (!p.description.trim()) gaps.push("a description");
  if (p.tags.length === 0) gaps.push("tags");
  if (!view.thumbnailData) gaps.push("a thumbnail");
  return gaps;
}

/**
 * A video's YouTube package (PUB-1), the same for every kind of video: title, description,
 * tags, the AI label and the thumbnail, saved in the project as you type. Your agent writes the
 * same fields with `publish`. `file`: a finished export to take a thumbnail frame from; without
 * it the frame comes from the edit at the playhead. Saves belong to `projectHandle` and
 * `target`, not to the editor: closing it sends the last change (see `packageSaver`). Key the
 * editor by `projectHandle` so another project starts a fresh one.
 */
export const PackageEditor: React.FC<{
  projectHandle: string;
  target: string;
  file?: string;
  durationUs?: number;
  onChange?: (view: PublishPackageView) => void;
  /** Read again when this changes (an agent may have written the package). */
  refreshKey?: unknown;
  /** Fields can't change: an upload is using the package as saved. */
  locked?: boolean;
  /** TikTok and Instagram, when ticked: each gets a caption of its own (STU-10). */
  captionPlaces?: PublishPlace[];
}> = ({ projectHandle, target, file, durationUs, onChange, refreshKey, locked = false, captionPlaces = [] }) => {
  const [view, setView] = useState<PublishPackageView | null>(null);
  const [draft, setDraft] = useState<PublishPackage | null>(null);
  const [tags, setTags] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string>();
  const [seed, setSeed] = useState("");
  const [keywords, setKeywords] = useState<TregKeyword[] | null>(null);
  const [frameAt, setFrameAt] = useState(1);
  const [brief, setBrief] = useState("");
  const [drawn, setDrawn] = useState<string[] | null>(null);
  const [photos, setPhotos] = useState<Photo[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [photoLabel, setPhotoLabel] = useState("");
  const [translated, setTranslated] = useState<string>();
  useEffect(() => {
    void api.photosList().then((all) => setPhotos(things(all))).catch(() => setPhotos([]));
  }, []);
  const editing = useRef(false);

  const show = (v: PublishPackageView, fields = true) => {
    setView(v);
    if (fields) {
      setDraft(v.package);
      setTags(v.package.tags.join(", "));
    }
    onChange?.(v);
  };

  useEffect(() => {
    // An agent's change shows, unless the user is typing.
    if (editing.current || packageSaver.pending(projectHandle, target)) return;
    void api
      .publishPackage(projectHandle, target)
      .then((v) => {
        // A draft whose save failed comes back rather than being replaced by the old package.
        const unsaved = packageSaver.unsaved(projectHandle, target);
        show(v, !unsaved);
        if (unsaved) {
          editing.current = true;
          setDraft(unsaved.draft);
          setTags(unsaved.draft.tags.join(", "));
          setError(unsaved.error);
        }
      })
      .catch((err) => setError(String(err)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectHandle, target, refreshKey]);

  useEffect(() => {
    const off = packageSaver.onSaved(projectHandle, target, (result) => {
      if ("error" in result) {
        setError(result.error);
        return;
      }
      if (!packageSaver.pending(projectHandle, target)) editing.current = false;
      setError(undefined);
      show(result.view, false);
    });
    // Closing sends what is still waiting, to the project it was typed in.
    return () => {
      off();
      packageSaver.sendNow(projectHandle, target);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectHandle, target]);

  const tagList = (text: string) =>
    text
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);

  /** Keeps `next` a moment after the last keystroke. */
  const change = (next: PublishPackage, nextTags = tags) => {
    if (locked) return;
    setDraft(next);
    setTags(nextTags);
    editing.current = true;
    packageSaver.schedule(projectHandle, target, { ...next, tags: tagList(nextTags) });
  };

  const run = async (what: string, work: () => Promise<void>) => {
    setBusy(what);
    setError(undefined);
    try {
      await work();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  };

  if (!draft || !view) {
    return <div className="p-3 text-meta text-studio-500">{error ?? <Loader2 className="w-4 h-4 animate-spin" />}</div>;
  }

  const field =
    "w-full rounded-control border border-studio-700 bg-studio-950 px-2 text-label text-studio-100 placeholder:text-studio-600 focus:outline-hidden focus:border-accent";
  const titleLength = draft.title.length;

  return (
    <div className="grid gap-5 md:grid-cols-[minmax(0,1fr)_240px]">
      <div className="space-y-3 min-w-0">
        <label className="block">
          <span className="flex justify-between text-meta text-studio-400">
            <span className="flex items-center gap-2">Title <AgentMark view={view} field="title" /></span> <span className={cn(titleLength > 100 && "text-danger-fg")}>{titleLength}/100</span>
          </span>
          <input
            className={cn(field, "h-8 mt-1")}
            value={draft.title}
            disabled={locked}
            onChange={(e) => change({ ...draft, title: e.target.value })}
            placeholder="Name the subject early, with one concrete stake"
          />
        </label>
        <label className="block">
          <span className="flex justify-between text-meta text-studio-400">
            <span className="flex items-center gap-2">Description <AgentMark view={view} field="description" /></span> <span>{draft.description.length}/5000</span>
          </span>
          <textarea
            className={cn(field, "mt-1 h-36 py-1.5 resize-y")}
            value={draft.description}
            disabled={locked}
            onChange={(e) => change({ ...draft, description: e.target.value })}
            placeholder="What it covers, chapters, sources"
          />
        </label>
        {view.chapters && !draft.description.includes(view.chapters.split("\n")[0]) && (
          <Button
            size="sm"
            variant="ghost"
            onClick={() =>
              change({
                ...draft,
                description: `${draft.description.trimEnd()}${draft.description.trim() ? "\n\n" : ""}${view.chapters}`,
              })
            }
          >
            Add the chapters
          </Button>
        )}
        <label className="block">
          <span className="flex items-center gap-2 text-meta text-studio-400">Tags, separated by commas <AgentMark view={view} field="tags" /></span>
          <input className={cn(field, "h-8 mt-1")} value={tags} disabled={locked} onChange={(e) => change(draft, e.target.value)} />
        </label>
        <div className="space-y-1">
          <div className="flex items-center gap-2">
            <input
              className={cn(field, "h-7 w-56")}
              value={seed}
              onChange={(e) => setSeed(e.target.value)}
              placeholder="Subject, e.g. claude code"
              aria-label="Keyword to start from"
            />
            <Button
              size="sm"
              variant="ghost"
              icon={busy === "keywords" ? Loader2 : Search}
              disabled={!!busy || !seed.trim()}
              onClick={() => void run("keywords", async () => setKeywords(await api.keywordSuggestions(seed.trim())))}
              title="What people search around it, with monthly Google searches and trend (Treg, about 2 cents)"
            >
              Suggest keywords
            </Button>
          </div>
          {keywords && (
            <div className="flex flex-wrap gap-1">
              {keywords.length === 0 && <span className="text-meta text-studio-500">No search data for that.</span>}
              {keywords.map((k) => (
                <button
                  key={k.keyword}
                  type="button"
                  className="rounded-sm border border-studio-700 px-1.5 py-0.5 text-meta text-studio-300 hover:border-accent hover:text-studio-100"
                  title={`${Math.round(k.volume)} searches a month${k.trend ? `, ${k.trend >= 1 ? "+" : ""}${Math.round((k.trend - 1) * 100)}% over 3 months` : ""}${k.difficulty !== undefined ? `, difficulty ${Math.round(k.difficulty)}` : ""}. Click to add as a tag.`}
                  onClick={() =>
                    tagList(tags)
                      .map((x) => x.toLowerCase())
                      .includes(k.keyword)
                      ? undefined
                      : change(draft, `${tags.trim()}${tags.trim() ? ", " : ""}${k.keyword}`)
                  }
                >
                  {k.keyword}{" "}
                  <span className="text-studio-500">{k.volume >= 1000 ? `${Math.round(k.volume / 1000)}k` : Math.round(k.volume)}</span>
                  {k.trend !== undefined && k.trend >= 1.2 && <span className="text-success-fg"> ↑</span>}
                </button>
              ))}
            </div>
          )}
        </div>
        {captionPlaces.map((place) => {
          const own = draft.captions?.[place] ?? "";
          const made = madeCaption({ title: draft.title, tags: tagList(tags) });
          const length = (own.trim() ? own : made).length;
          return (
            <label key={place} className="block">
              <span className="flex justify-between text-meta text-studio-400">
                <span className="flex items-center gap-2">
                  {placeName(place)} caption <AgentMark view={view} field="captions" />
                  {!own.trim() && <span className="text-studio-500">made from the title and tags</span>}
                </span>
                <span className={cn(length > MAX_CAPTION && "text-danger-fg")}>
                  {length}/{MAX_CAPTION}
                </span>
              </span>
              <textarea
                className={cn(field, "mt-1 h-20 py-1.5 resize-y")}
                value={own}
                disabled={locked}
                aria-label={`${placeName(place)} caption`}
                onChange={(e) => change({ ...draft, captions: { ...draft.captions, [place]: e.target.value } })}
                placeholder={made || "What it is, and a few hashtags"}
              />
            </label>
          );
        })}
        {view.english && (
          <EnglishPart
            view={view}
            draft={draft}
            field={field}
            busy={busy}
            locked={locked}
            done={translated}
            onChange={(english) => change({ ...draft, english })}
            onTranslate={(retitle) =>
              void run("english", async () => {
                const made = await api.publishEnglish(projectHandle, target, retitle);
                show(made.view);
                const cost = made.costUsd != null ? `$${made.costUsd.toFixed(3)}` : "cost not reported";
                setTranslated(
                  `${made.translated} line${made.translated === 1 ? "" : "s"} translated, ${made.kept} kept${made.titled ? ", title and description translated" : ""} (${made.model}, ${cost}).`,
                );
              })
            }
          />
        )}
        <div className="flex items-center gap-3">
          <Switch
            checked={draft.aiDisclosure}
            disabled={locked}
            onChange={(on) => change({ ...draft, aiDisclosure: on })}
            label="Altered or synthetic content"
          />
          <span className="text-meta text-studio-400">YouTube's AI label: needed for realistic AI voice or images.</span>
        </div>
        {error && <p className="text-meta text-danger-fg">{error}</p>}
      </div>

      <div className="space-y-2">
        <p className="flex items-center gap-2 text-meta text-studio-400">Thumbnail <AgentMark view={view} field="thumbnail" /></p>
        <div className="aspect-video w-full overflow-hidden rounded-control border border-studio-700 bg-studio-950 flex items-center justify-center">
          {view.thumbnailData ? (
            <img src={view.thumbnailData} alt="Thumbnail" className="w-full h-full object-cover" />
          ) : (
            <span className="text-meta text-studio-600">None: YouTube picks a frame</span>
          )}
        </div>
        {view.thumbnailData && (
          <div className="flex items-end gap-2">
            <img src={view.thumbnailData} alt="" className="w-[160px] rounded-sm border border-studio-800" />
            <span className="text-meta text-studio-500">at 160 px, as in a feed</span>
          </div>
        )}
        <Button size="sm" variant="ghost" icon={Images} title="Draw several side by side, change one, copy a style" onClick={() => useSection.getState().go("thumbnails")}>
          Compare and change on Thumbnails
        </Button>
        <Button
          size="sm"
          variant="secondary"
          icon={ImagePlus}
          disabled={!!busy || locked}
          onClick={() =>
            void run("image", async () => {
              const path = await api.pickWallpaperSource();
              if (path) show(await api.publishThumbnailFile(projectHandle, target, path), false);
            })
          }
        >
          Choose an image…
        </Button>
        <div className="space-y-1.5">
          <textarea
            value={brief}
            onChange={(e) => setBrief(e.target.value)}
            rows={2}
            disabled={locked}
            placeholder="Or describe one to draw: the subject and its few words, e.g. a small robot mid-stride, the words WALKS FROM VIDEO"
            className={cn(field, "w-full py-1.5 resize-y")}
            aria-label="Thumbnail to draw"
          />
          <Button
            size="sm"
            variant="secondary"
            icon={busy === "draw" ? Loader2 : Sparkles}
            disabled={!!busy || locked || brief.trim().length < 10}
            title="Drawn in the project's style by an image model on your OpenRouter key"
            onClick={() =>
              void run("draw", async () => {
                const made = await api.publishThumbnailGenerate(projectHandle, target, brief.trim(), chosen);
                show(made.view, false);
                const cost = made.costUsd != null ? `$${made.costUsd.toFixed(2)}` : "cost not reported";
                setDrawn([`Drawn by ${made.model} (${cost}).`, ...made.notes]);
              })
            }
          >
            Draw it (about 4 cents)
          </Button>
          <div className="space-y-1" aria-label="Photos to put in it">
            <p className="text-meta text-studio-500">Photos to put in it (yours: a face, a product, a screen):</p>
            <div className="flex flex-wrap gap-1">
              {photos.map((photo) => {
                const on = chosen.includes(photo.id);
                return (
                  <span
                    key={photo.id}
                    className={cn(
                      "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-meta",
                      on ? "border-accent-500 text-studio-100" : "border-studio-700 text-studio-400",
                    )}
                  >
                    <button
                      type="button"
                      disabled={locked || (!on && chosen.length >= 4)}
                      aria-pressed={on}
                      title={on ? "Leave it out" : "Put it in the thumbnail"}
                      onClick={() => setChosen(on ? chosen.filter((id) => id !== photo.id) : [...chosen, photo.id])}
                    >
                      {photo.label}
                    </button>
                    <button
                      type="button"
                      aria-label={`Remove ${photo.label} from the photo library`}
                      disabled={!!busy || locked}
                      onClick={() =>
                        void run("photo", async () => {
                          await api.photoRemove(photo.id);
                          setChosen(chosen.filter((id) => id !== photo.id));
                          setPhotos(things(await api.photosList()));
                        })
                      }
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </span>
                );
              })}
            </div>
            <div className="flex items-center gap-1.5">
              <input
                value={photoLabel}
                onChange={(e) => setPhotoLabel(e.target.value)}
                disabled={locked}
                placeholder="What it is, e.g. my face, smiling"
                className={cn(field, "h-7 flex-1")}
                aria-label="What the photo is"
              />
              <Button
                size="sm"
                variant="secondary"
                icon={busy === "photo" ? Loader2 : ImagePlus}
                disabled={!!busy || locked || photoLabel.trim().length < 3}
                onClick={() =>
                  void run("photo", async () => {
                    const path = await api.pickWallpaperSource();
                    if (!path) return;
                    const added = await api.photoAdd(path, photoLabel.trim());
                    setPhotoLabel("");
                    setPhotos(things(await api.photosList()));
                    if (chosen.length < 4) setChosen([...chosen, added.id]);
                  })
                }
              >
                Add photo…
              </Button>
            </div>
          </div>
          {drawn?.map((line) => (
            <p key={line} className="text-meta text-studio-500">
              {line}
            </p>
          ))}
        </div>
        {file ? (
          <div className="flex items-center gap-2">
            <input
              type="number"
              min={0}
              step={0.5}
              max={durationUs ? durationUs / 1e6 : undefined}
              value={frameAt}
              onChange={(e) => setFrameAt(Number(e.target.value))}
              className={cn(field, "h-7 w-20")}
              aria-label="Frame time in seconds"
            />
            <Button
              size="sm"
              variant="ghost"
              icon={busy === "frame" ? Loader2 : Film}
              disabled={!!busy || locked}
              onClick={() =>
                void run("frame", async () =>
                  show(await api.publishThumbnailFrame(projectHandle, target, file, Math.round(frameAt * 1e6)), false),
                )
              }
            >
              Use this second's frame
            </Button>
          </div>
        ) : (
          target === "video" && (
            <Button
              size="sm"
              variant="ghost"
              icon={busy === "frame" ? Loader2 : Film}
              disabled={!!busy || locked}
              title="The edit's frame where the playhead is, graphics drawn"
              onClick={() =>
                void run("frame", async () =>
                  show(await api.publishThumbnailEdit(projectHandle, target, Math.round(useProjectStore.getState().currentTimeUs)), false),
                )
              }
            >
              Use the frame at the playhead
            </Button>
          )
        )}
        {view.thumbnailSize && (
          <p className="text-meta text-studio-500">
            {view.thumbnailSize[0]}×{view.thumbnailSize[1]}
          </p>
        )}
      </div>
    </div>
  );
};

/**
 * English for a video spoken in another language (SUB-1): subtitles translated from the
 * captions, and an English title and description. They upload beside the spoken ones.
 */
const EnglishPart: React.FC<{
  view: PublishPackageView;
  draft: PublishPackage;
  field: string;
  busy: string | null;
  locked: boolean;
  done?: string;
  onChange: (english: { title: string; description: string }) => void;
  onTranslate: (retitle: boolean) => void;
}> = ({ view, draft, field, busy, locked, done, onChange, onTranslate }) => {
  const e = view.english;
  if (!e) return null;
  const english = draft.english;
  const behind = e.made && e.missing > 0;
  const status = !e.made
    ? `Spoken in ${e.spoken}. Translate the captions into English subtitles: they upload as a second subtitle track beside the ${e.spoken} one, with an English title and description. Not dubbing.`
    : behind
      ? `${e.missing} of ${e.lines} caption lines changed since the English was made. Translate them before uploading.`
      : `English subtitles for all ${e.lines} caption lines. They upload with the video, beside the ${e.spoken} ones.`;
  let label = "Up to date";
  if (!e.made) label = "Make English subtitles";
  else if (behind) label = `Translate the ${e.missing} new line${e.missing === 1 ? "" : "s"}`;
  else if (english === undefined) label = "Translate the title and description";
  const nothingToDo = e.made && !behind && english !== undefined;
  return (
    <div className="space-y-2 rounded-control border border-studio-800 p-2.5" aria-label="English version">
      <p className="flex items-center gap-2 text-label text-studio-200">
        English version <AgentMark view={view} field="english" />
      </p>
      <p className={cn("text-meta", behind ? "text-suggest-fg" : "text-studio-400")}>{status}</p>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          size="sm"
          variant="secondary"
          icon={busy === "english" ? Loader2 : Languages}
          disabled={busy !== null || locked || nothingToDo}
          title="Your AI key translates each caption line, keeping its timing. A few seconds; about a cent for a 20-minute video."
          onClick={() => onTranslate(false)}
        >
          {label}
        </Button>
        {english && (
          <Button
            size="sm"
            variant="ghost"
            disabled={busy !== null || locked}
            onClick={() => onTranslate(true)}
            title="Translate the title and description again from the ones above"
          >
            Translate the title again
          </Button>
        )}
      </div>
      {done && <p className="text-meta text-studio-500">{done}</p>}
      {english && (
        <>
          <label className="block">
            <span className="flex justify-between text-meta text-studio-400">
              <span>English title</span>
              <span className={cn(english.title.length > 100 && "text-danger-fg")}>{english.title.length}/100</span>
            </span>
            <input
              className={cn(field, "h-8 mt-1")}
              value={english.title}
              disabled={locked}
              onChange={(ev) => onChange({ ...english, title: ev.target.value })}
            />
          </label>
          <label className="block">
            <span className="flex justify-between text-meta text-studio-400">
              <span>English description</span>
              <span>{english.description.length}/5000</span>
            </span>
            <textarea
              className={cn(field, "mt-1 h-24 py-1.5 resize-y")}
              value={english.description}
              disabled={locked}
              onChange={(ev) => onChange({ ...english, description: ev.target.value })}
            />
          </label>
          <p className="text-meta text-studio-500">
            Viewers whose YouTube is in English see this title and description; everyone else sees the {e.spoken} ones.
          </p>
        </>
      )}
    </div>
  );
};

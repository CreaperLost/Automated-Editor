import React, { useEffect, useRef, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Badge, IconButton, Notice } from "../ui";
import { useBusyRun } from "../../hooks/useBusyRun";
import { AddOwnFile, LibrarySearch, pickOwnFile, splitTags, useLibrarySearch, type OwnFile } from "./libraryParts";
import { useProjectStore } from "../../stores/projectStore";
import { api } from "../../lib/ipc";
import type { LibraryMeme } from "../../lib/types";

/** The moods offered as quick filters, in this order. */
const QUICK_TAGS = ["laugh", "shock", "facepalm", "confused", "explosion", "win", "b-roll"];

/** A clip's picture: fetched once it is on screen, played while the pointer is over it. */
const MemePicture: React.FC<{ meme: LibraryMeme }> = ({ meme }) => {
  const box = useRef<HTMLDivElement>(null);
  const video = useRef<HTMLVideoElement>(null);
  const [src, setSrc] = useState<string>();

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    let active = true;
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      api
        .memeLibraryPreview(meme.id)
        .then((url) => active && setSrc(url))
        .catch(() => undefined);
    });
    seen.observe(element);
    return () => {
      active = false;
      seen.disconnect();
    };
  }, [meme.id]);

  return (
    <div
      ref={box}
      className="aspect-video w-full bg-studio-850"
      onPointerEnter={() => void video.current?.play().catch(() => undefined)}
      onPointerLeave={() => video.current?.pause()}
    >
      {src && <video ref={video} src={src} muted loop playsInline preload="metadata" className="h-full w-full object-cover" />}
    </div>
  );
};

/// Memes and B-roll (MEM-1), the user's own first: short silent reaction clips from public domain films and the user's
/// own, by mood. Point at one to see it move; + lays it over the whole picture at the playhead,
/// on a track of its own (one undo step).
export const MemesPage: React.FC = () => {
  const openedProject = useProjectStore((s) => s.openedProject);
  const applyOpenedProject = useProjectStore((s) => s.applyOpenedProject);
  const [memes, setMemes] = useState<LibraryMeme[]>([]);
  const [search, setSearch] = useState("");
  const { busy, error, setError, run } = useBusyRun();
  const [adding, setAdding] = useState<OwnFile | null>(null);

  const load = () =>
    api
      .memeLibraryList()
      .then(setMemes)
      .catch((err) => setError(String(err)));
  useEffect(() => {
    void load();
  }, []);

  const place = (meme: LibraryMeme) =>
    run("Adding…", async () => {
      const project = useProjectStore.getState().openedProject;
      if (!project) return;
      const atUs = Math.round(useProjectStore.getState().currentTimeUs);
      const placed = await api.projectMemePlace(project.projectHandle, project.revision, meme.id, atUs);
      applyOpenedProject(placed.project);
    });

  const pickOwn = () =>
    run("Choosing…", async () => {
      const file = await pickOwnFile();
      if (file) setAdding(file);
    });

  const saveOwn = () =>
    run("Adding…", async () => {
      if (!adding) return;
      await api.memeLibraryAdd(adding.path, adding.name || null, splitTags(adding.tags), { kind: adding.licence, source: "My own file" });
      setAdding(null);
      await load();
    });

  const removeOwn = (meme: LibraryMeme) =>
    run("Removing…", async () => {
      await api.memeLibraryRemove(meme.id);
      await load();
    });

  const shown = useLibrarySearch(memes, search);

  return (
    <div className="flex-1 flex flex-col min-h-0">
      <LibrarySearch
        noun="meme clips"
        addLabel="Add a short video of your own to the meme clips"
        tags={QUICK_TAGS}
        search={search}
        setSearch={setSearch}
        disabled={busy !== null}
        onAdd={() => void pickOwn()}
      />
      {adding && (
        <AddOwnFile
          noun="meme clips"
          tagsHint="Tags, comma separated (laugh, shock…)"
          licences={[
            { value: "noCredit", label: "Mine / no credit" },
            { value: "cc0", label: "CC0" },
            { value: "creditRequired", label: "Needs credit" },
            { value: "unknown", label: "Unknown" },
          ]}
          adding={adding}
          setAdding={setAdding}
          warning={
            ["creditRequired", "unknown"].includes(adding.licence) && (
              <p className="text-meta text-suggest-fg">Check flags it before export wherever it shows.</p>
            )
          }
          disabled={busy !== null}
          onSave={() => void saveOwn()}
        />
      )}
      {error && (
        <Notice tone="danger" className="mx-3 mt-3 rounded-control border" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}
      <div className="flex-1 min-h-0 overflow-y-auto p-2">
        {shown.length === 0 && <p className="px-2 py-3 text-label text-studio-500">Nothing matches.</p>}
        <div className="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-2">
          {shown.map((meme) => (
            <div
              key={meme.id}
              className="overflow-hidden rounded-control border border-studio-700 hover:border-studio-500"
              title={[meme.shows, meme.whenToUse, meme.licence.source].filter(Boolean).join("\n")}
            >
              <MemePicture meme={meme} />
              <div className="flex items-center gap-1 px-2 py-1">
                <div className="min-w-0 flex-1">
                  <div className="truncate text-label font-medium text-studio-100">{meme.name}</div>
                  <div className="truncate text-meta text-studio-500">
                    {(meme.durationUs / 1e6).toFixed(1)}s · {meme.tags.join(", ")}
                  </div>
                </div>
                {!meme.builtIn && <Badge tone="audio">Mine</Badge>}
                {!meme.builtIn && (
                  <IconButton
                    icon={Trash2}
                    size="sm"
                    label={`Remove ${meme.name} from your meme clips`}
                    disabled={busy !== null}
                    onClick={() => void removeOwn(meme)}
                    className="hover:text-danger-fg! hover:bg-danger/15!"
                  />
                )}
                <IconButton
                  icon={Plus}
                  size="sm"
                  label={`Add ${meme.name} at the playhead`}
                  disabled={!openedProject || busy !== null}
                  onClick={() => void place(meme)}
                />
              </div>
            </div>
          ))}
        </div>
        <p className="px-2 pt-2 text-meta text-studio-600 leading-relaxed">
          The built-in clips come from public domain films: no credit needed.
        </p>
      </div>
    </div>
  );
};

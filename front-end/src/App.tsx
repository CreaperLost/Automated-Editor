import { useShallow } from "zustand/react/shallow";
import React, { Suspense, useEffect, useState } from "react";
import { listenForProjects, listenForCaptionChanges } from "./lib/windowSync";
import { startMacMenu } from "./lib/macMenu";
import { startAgentSync } from "./stores/agentStore";
import { startNotesSync } from "./stores/notesStore";
import { startViewersSync } from "./stores/viewersStore";
import { EditorTopBar } from "./components/navigation/EditorTopBar";
import { StatusBar } from "./components/navigation/StatusBar";
import { SideBar } from "./components/navigation/SideBar";
import { OverEditor, Page } from "./components/navigation/Page";
import { HomePage, NewVideoMenu, type NewVideoActions } from "./components/home/HomePage";
import type { LiveGoes } from "./components/live/LivePage";
import { RecordingPill } from "./components/record/RecordingPill";
import { followRecorder } from "./stores/recorderStore";
import { Button, Notice, cn } from "./components/ui";
import { followJobs } from "./stores/jobsStore";
import { finishBeforeClosing, watchChanges } from "./lib/closing";
import { FormatNotice } from "./components/project/FormatNotice";
import { useExportPage } from "./stores/exportPageStore";
import { useShortsStore } from "./stores/shortsStore";
import { exportTargets } from "./lib/exportTargets";
import { ofKind, pickShort } from "./stores/shortsStore";
import type { PublishPlace, PublishRelease } from "./lib/types";
import { useProjectStore } from "./stores/projectStore";
import { useSettingsStore } from "./stores/settingsStore";
import { useWindowTitle } from "./hooks/useWindowTitle";
import { api } from "./lib/ipc";
import { pickedChannelId } from "./stores/channelStore";
import { ExportSettings, ExportStatus, FacelessCreated, FindHit, HomeVideo, OpenedProject } from "./lib/types";
import { seekPlayback } from "./lib/playbackControl";
import { listenTo } from "./lib/windowSync";
import { useFacelessStore } from "./stores/facelessStore";
import { useWorkspaceStore } from "./stores/workspaceStore";
import { useSection } from "./stores/sectionStore";
import { useSettingsWindow } from "./stores/settingsWindowStore";
import { samePath, type NextGoes } from "./lib/home";

// Home needs none of the editor: the dialogs load when first needed, and the editor in the
// background once Home is up, so opening a project does not wait.
const FacelessHome = React.lazy(() =>
  import("./components/faceless/FacelessHome").then((m) => ({ default: m.FacelessHome })),
);
const loadWorkspace = () => import("./components/layout/DockWorkspace");
const DockWorkspace = React.lazy(() => loadWorkspace().then((m) => ({ default: m.DockWorkspace })));
/** An agent's upload, waiting for the user (`aeroedits-upload-ask`). */
type UploadAsk = { projectHandle: string; target: string; file: string; release: PublishRelease; places?: PublishPlace[] };

const ExportPage = React.lazy(() => import("./components/export/ExportPage").then((m) => ({ default: m.ExportPage })));
const SettingsWindow = React.lazy(() => import("./components/settings/SettingsWindow").then((m) => ({ default: m.SettingsWindow })));
const RecordPage = React.lazy(() => import("./components/record/RecordPage").then((m) => ({ default: m.RecordPage })));
const PublishPage = React.lazy(() => import("./components/publish/PublishPage").then((m) => ({ default: m.PublishPage })));
const ThumbnailsPage = React.lazy(() => import("./components/thumbnails/ThumbnailsPage").then((m) => ({ default: m.ThumbnailsPage })));
const LivePage = React.lazy(() => import("./components/live/LivePage").then((m) => ({ default: m.LivePage })));
const IdeasPage = React.lazy(() => import("./components/ideas/IdeasPage").then((m) => ({ default: m.IdeasPage })));
const NewProjectDialog = React.lazy(() =>
  import("./components/project/NewProjectDialog").then((m) => ({ default: m.NewProjectDialog })),
);

function getDefaultExportPath(bundlePath?: string | null, projectName?: string): string | undefined {
  if (!bundlePath) return undefined;
  const normalized = bundlePath.replace(/[/\\]+$/, "");
  const lastSlash = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  const parent = lastSlash >= 0 ? normalized.slice(0, lastSlash) : normalized;
  const name = (projectName || "Untitled").trim() || "Untitled";
  const safeName = name.replace(/[/\\:*?"<>|]/g, "").trim().replace(/^\.+/, "");
  const base = safeName.length > 0 ? safeName : "Untitled";
  const filename = base.toLowerCase().endsWith(".mp4") ? base : `${base}.mp4`;
  return `${parent}/${filename}`;
}

export const App: React.FC = () => {
  useWindowTitle();
  const {
    openedProject: project,
    projectPath: path,
    loadOpenedProject,
    clearProject,
  } = useProjectStore(
    useShallow((s) => ({
      openedProject: s.openedProject,
      projectPath: s.projectPath,
      loadOpenedProject: s.loadOpenedProject,
      clearProject: s.clearProject,
    })),
  );
  const { canvas } = useSettingsStore();

  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  // The new-project dialog, opened on "edit a recording" or "start empty" (null: closed).
  const [newProject, setNewProject] = useState<null | { withRecording?: boolean }>(null);
  const [exportDestination, setExportDestination] = useState("");
  const [exportJob, setExportJob] = useState<ExportStatus>();
  useEffect(followJobs, []);
  useEffect(followRecorder, []);
  // Closing the window saves what is still being changed first.
  useEffect(() => {
    const stops = [watchChanges(), listenTo("aeroedits-closing", () => void finishBeforeClosing().finally(() => api.windowClose()))];
    return () => stops.forEach((stop) => stop());
  }, []);
  // The Export page, in place of the editor (UI-32); it belongs to the project it was opened for.
  const exportPage = useExportPage((s) => (s.open && s.open.projectHandle === project?.projectHandle ? s.open : null));
  const openExport = () => {
    if (!project) return;
    go("edit");
    const { checked, selectedId, kind } = useShortsStore.getState();
    const shown = (project.shorts ?? []).filter((s) => ofKind(s, kind)).map((s) => s.id);
    useExportPage.getState().show(project.projectHandle, exportTargets(useWorkspaceStore.getState().workspace, shown, checked, pickShort(project.shorts, selectedId, kind)?.id));
  };
  const section = useSection((s) => s.section);
  const go = useSection((s) => s.go);
  // A project that opens, from here or by an agent, shows in Edit; closing it goes back to Home.
  useEffect(
    () =>
      useProjectStore.subscribe((now, before) => {
        const handle = now.openedProject?.projectHandle;
        if (handle !== before.openedProject?.projectHandle) useSection.getState().go(handle ? "edit" : "home");
      }),
    [],
  );
  const settingsOpen = useSettingsWindow((s) => s.page !== null);
  // Home shows the Faceless page instead of the videos.
  const [facelessHome, setFacelessHome] = useState(false);
  const [notice, setNotice] = useState<string>();

  // Edits made by connected agents (in Shorts, the store turns them into the short's view).
  useEffect(
    () => listenForProjects((next) => void useProjectStore.getState().applyOpenedProject(next, { remote: true })),
    [],
  );
  useEffect(() => listenForCaptionChanges(() => useProjectStore.getState().bumpCaptions()), []);
  useEffect(() => startMacMenu(), []);
  // What connected agents propose, for the Agent panel and the transcript's review list.
  useEffect(() => startAgentSync(), []);
  useEffect(() => startNotesSync(), []);
  useEffect(() => startViewersSync(), []);
  // An agent opened or created a project: show it as if opened from the menu.
  useEffect(() => {
    return listenTo<{ path: string; project: OpenedProject }>("aeroedits-agent-opened", (payload) => {
      useProjectStore.getState().loadOpenedProject(payload.project, payload.path);
      setExportDestination("");
    });
  }, []);

  // Once Home is up, fetch the editor so opening a project does not wait for it.
  useEffect(() => {
    const preload = () => void loadWorkspace().catch(() => undefined);
    if ("requestIdleCallback" in window) {
      const id = window.requestIdleCallback(preload, { timeout: 2000 });
      return () => window.cancelIdleCallback(id);
    }
    const id = setTimeout(preload, 500);
    return () => clearTimeout(id);
  }, []);

  // An agent wrote a title or thumbnail, or wants to upload: the pages show it (PUB-4).
  useEffect(() => {
    const off = [
      listenTo("aeroedits-package", () => useExportPage.setState((s) => ({ changes: s.changes + 1 }))),
      listenTo<UploadAsk>("aeroedits-upload-ask", ({ projectHandle, ...asked }) => {
        if (useProjectStore.getState().openedProject?.projectHandle !== projectHandle) return;
        useExportPage.getState().ask(projectHandle, asked);
        // It waits for the user's answer: it must be on screen, whatever section is.
        useSection.getState().go("edit");
      }),
    ];
    return () => off.forEach((fn) => fn());
  }, []);

  // An agent started an export: follow it here, and show the Export page for the video.
  useEffect(() => {
    return listenTo<{ status: ExportStatus; short: boolean }>("aeroedits-agent-export", (payload) => {
      setExportJob(payload.status);
      const open = useProjectStore.getState().openedProject;
      const page = useExportPage.getState();
      if (!payload.short && open && page.open?.projectHandle !== open.projectHandle) {
        page.show(open.projectHandle, ["video"]);
        useSection.getState().go("edit");
      }
    });
  }, []);

  useEffect(() => {
    if (!exportJob || (exportJob.state !== "queued" && exportJob.state !== "running")) {
      return;
    }
    let active = true;
    const timer = window.setInterval(() => {
      void api
        .exportStatus(exportJob.jobId)
        .then(async (next) => {
          // When it ends and a queued export starts, follow that one.
          if (next.state !== "queued" && next.state !== "running") {
            const running = await api.exportStatus().catch(() => undefined);
            if (running && running.jobId !== next.jobId && running.state === "running") next = running;
          }
          if (active) setExportJob(next);
        })
        .catch((err) => {
          if (active) setError(String(err));
        });
    }, 250);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [exportJob?.jobId, exportJob?.state]);

  /** Opens the project in `targetPath`; whether it did. */
  const openPath = async (targetPath: string): Promise<boolean> => {
    setBusy(true);
    setError(undefined);
    try {
      const opened = await api.openProject(targetPath);
      loadOpenedProject(opened, targetPath);
      setExportDestination("");
      setFacelessHome(false);
      return true;
    } catch (err) {
      setError(String(err));
      return false;
    } finally {
      setBusy(false);
    }
  };

  /** Home's buttons: opens the video, unless it is the one open, and shows its next step. */
  const goTo = async (video: HomeVideo, goes: NextGoes) => {
    const open = useProjectStore.getState();
    if (!(open.openedProject && open.projectPath && samePath(open.projectPath, video.path)) && !(await openPath(video.path))) return;
    const handle = useProjectStore.getState().openedProject?.projectHandle;
    if (goes === "upload" && handle) useExportPage.getState().show(handle, ["video"], 2);
    go(goes === "record" ? "record" : "edit");
  };

  /** What Home's search found (FIND-1): its video (or recording) opened in the edit at that moment. */
  const openFound = async (hit: FindHit) => {
    const open = useProjectStore.getState();
    if (!(open.openedProject && open.projectPath && samePath(open.projectPath, hit.path)) && !(await openPath(hit.path))) return;
    go("edit");
    if (hit.atUs !== undefined) seekPlayback(hit.atUs);
  };

  /** The Live page's stream, open, with Live still showing; null when it could not open. */
  const openStream = async (video: HomeVideo) => {
    const open = useProjectStore.getState();
    if (!(open.openedProject && open.projectPath && samePath(open.projectPath, video.path))) {
      if (!(await openPath(video.path))) return null;
      go("live");
    }
    return useProjectStore.getState().openedProject;
  };
  const goToStream = async (video: HomeVideo, goes: LiveGoes) => {
    if (!(await openStream(video))) return;
    if (goes === "clips") useWorkspaceStore.getState().setWorkspace("clips");
    go(goes === "thumbnails" ? "thumbnails" : "edit");
  };

  const handleOpenFolder = async () => {
    setBusy(true);
    setError(undefined);
    try {
      const nextPath = await api.pickProjectFolder();
      if (!nextPath) return;
      await openPath(nextPath);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCloseProject = async () => {
    if (!project) return;
    setBusy(true);
    setError(undefined);
    try {
      await api.closeProject(project.projectHandle);
      clearProject();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const showInFileManager = async (target: string | null | undefined) => {
    if (!target) return;
    try {
      await api.showInFinder(target);
    } catch (err) {
      setError(String(err));
    }
  };

  const chooseExportDestination = async () => {
    if (!project) return;
    setError(undefined);
    try {
      const picked = await api.pickExportDestination(project.projectHandle);
      if (!picked) return;
      setExportDestination(picked);
    } catch (err) {
      setError(String(err));
    }
  };

  const startExport = async (settings: ExportSettings, queue = false) => {
    if (!project) return;
    setError(undefined);
    try {
      const next = await api.exportStart(
        project.projectHandle,
        { ...settings, destination: exportDestination.trim() || undefined },
        queue,
      );
      // A queued export shows in the list; the progress here stays on the one running.
      if (!queue || next.state === "failed") setExportJob(next);
    } catch (err) {
      setError(String(err));
    }
  };

  const cancelExport = async () => {
    if (!exportJob?.jobId) return;
    try {
      setExportJob(await api.exportCancel(exportJob.jobId));
    } catch (err) {
      setError(String(err));
    }
  };

  const defaultExportPath = getDefaultExportPath(path, project?.name);

  // A faceless production opens on its Faceless tab; any other project never shows one.
  const refreshFaceless = useFacelessStore((s) => s.refresh);
  useEffect(() => {
    let active = true;
    void refreshFaceless(path ?? null).then(() => {
      if (!active) return;
      const { production } = useFacelessStore.getState();
      const { workspace, setWorkspace } = useWorkspaceStore.getState();
      if (production) setWorkspace("faceless");
      else if (workspace === "faceless") setWorkspace("edit");
    });
    return () => {
      active = false;
    };
  }, [path, refreshFaceless]);

  const onFacelessCreated = (created: FacelessCreated) => {
    loadOpenedProject(created.opened, created.production.path);
    // It belongs to the channel picked; a faceless genre keeps its own look.
    const channel = pickedChannelId();
    if (channel) void api.projectChannelSet(created.production.path, channel).catch((err) => setError(String(err)));
    setExportDestination("");
    setFacelessHome(false);
    if (created.alreadyMade) {
      setNotice(
        `A ${created.alreadyMade.format} video on "${created.alreadyMade.topic}" was already made (${created.alreadyMade.kind}). Make sure this one is a new story.`,
      );
    }
  };

  const newVideo: NewVideoActions = {
    onEditRecording: () => setNewProject({ withRecording: true }),
    onStartEmpty: () => setNewProject({ withRecording: false }),
    onFaceless: () => {
      setFacelessHome(true);
      go("home");
    },
    onOpenFolder: () => void handleOpenFolder(),
  };
  // Narrow in Edit, where the room goes to the video. The wide one lies over the page's edge.
  const narrow = section === "edit" && !!project;
  const besideBar = narrow ? undefined : "sm:pl-42";

  return (
    <div className="relative flex h-screen w-screen flex-col-reverse overflow-hidden bg-studio-950 text-studio-100 select-none sm:flex-row sm:pl-14">
      <SideBar narrow={narrow}>
        <RecordingPill narrow={narrow} />
      </SideBar>
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        {error && (
          <Notice tone="danger" onDismiss={() => setError(undefined)} className={besideBar && "sm:pl-46"}>
            {error}
          </Notice>
        )}
        {notice && (
          <Notice tone="accent" onDismiss={() => setNotice(undefined)} className={besideBar && "sm:pl-46"}>
            {notice}
          </Notice>
        )}
        {section === "edit" && !exportPage && project && <FormatNotice project={project} className={besideBar && "sm:pl-46"} />}

        <div className="relative flex min-h-0 flex-1 flex-col">
          {/* The open video stays as it was under the other sections, out of reach. */}
          {project && (
            <div className="flex min-h-0 flex-1 flex-col" inert={section !== "edit"}>
              <EditorTopBar
                onOpenExport={openExport}
                exportJob={exportJob}
                busy={busy}
                onOpenFolder={handleOpenFolder}
                onNewProject={() => setNewProject({})}
                onOpenRecent={(recent) => void openPath(recent)}
                onCloseProject={handleCloseProject}
                onShowInFinder={() => void showInFileManager(path)}
                onError={setError}
              />
              <main className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
                {/* The editor stays as it was under the Export page too. */}
                <div className="flex-1 min-h-0 overflow-hidden p-1.5" inert={!!exportPage}>
                  <Suspense fallback={null}>
                    <DockWorkspace />
                  </Suspense>
                </div>
                {exportPage && (
                  <Suspense fallback={null}>
                    <ExportPage
                      page={exportPage}
                      aspectRatio={canvas.aspectRatio}
                      destination={exportDestination || defaultExportPath || ""}
                      exportJob={exportJob}
                      onChooseDestination={() => void chooseExportDestination()}
                      onStart={(settings, queue) => void startExport(settings, queue)}
                      onCancel={() => void cancelExport()}
                    />
                  </Suspense>
                )}
              </main>
            </div>
          )}
          {section === "home" && (
            <OverEditor key={facelessHome ? "faceless" : "home"} videoOpen={!!project} className={besideBar}>
              {facelessHome ? (
                <Suspense fallback={null}>
                  <FacelessHome
                    busy={busy}
                    onBack={() => setFacelessHome(false)}
                    onOpen={(target) => void openPath(target)}
                    onCreated={onFacelessCreated}
                    onError={setError}
                  />
                </Suspense>
              ) : (
                <HomePage busy={busy} onGo={(video, goes) => void goTo(video, goes)} onShowFolder={(target) => void showInFileManager(target)} onFound={(hit) => void openFound(hit)} {...newVideo} />
              )}
            </OverEditor>
          )}
          {section === "record" && (
            <OverEditor key="record" videoOpen={!!project} className={besideBar}>
              <Suspense fallback={null}>
                <RecordPage
                  onChangeVideo={() => go("home")}
                  onOpenEdit={() => go("edit")}
                  onOpened={(opened) => {
                    loadOpenedProject(opened, opened.projectPath ?? "");
                    setExportDestination("");
                  }}
                  onShowFolder={(target) => void showInFileManager(target)}
                />
              </Suspense>
            </OverEditor>
          )}
          {section === "ideas" && (
            <OverEditor key="ideas" videoOpen={!!project} className={besideBar}>
              <Suspense fallback={null}>
                <IdeasPage
                  onOpened={(opened) => {
                    loadOpenedProject(opened, opened.projectPath ?? "");
                    setExportDestination("");
                    // A faceless niche's idea is a faceless video: it opens on its Faceless tab.
                    void api
                      .facelessStatus()
                      .catch(() => null)
                      .then((production) => go(production ? "edit" : "record"));
                  }}
                />
              </Suspense>
            </OverEditor>
          )}
          {section === "live" && (
            <OverEditor key="live" videoOpen={!!project} className={besideBar}>
              <Suspense fallback={null}>
                <LivePage onOpen={openStream} onGo={(video, goes) => void goToStream(video, goes)} />
              </Suspense>
            </OverEditor>
          )}
          {section === "thumbnails" && (
            <OverEditor key="thumbnails" videoOpen={!!project} className={besideBar}>
              <Suspense fallback={null}>
                <ThumbnailsPage onChangeVideo={() => go("home")} />
              </Suspense>
            </OverEditor>
          )}
          {section === "publish" && (
            <OverEditor key="publish" videoOpen={!!project} className={besideBar}>
              <Suspense fallback={null}>
                <PublishPage />
              </Suspense>
            </OverEditor>
          )}
          {section === "edit" && !project && (
            <OverEditor videoOpen={false}>
              <Page
                title="Edit"
                detail="No video is open. Pick one on Home, or start a new one."
                actions={
                  <>
                    <Button onClick={() => go("home")}>Go to Home</Button>
                    <NewVideoMenu busy={busy} {...newVideo} />
                  </>
                }
              />
            </OverEditor>
          )}
        </div>

        <div className={cn("shrink-0", besideBar)}>
          <StatusBar
            exportJob={exportJob}
            onOpenExport={openExport}
            onShowExport={(output) => void showInFileManager(output)}
          />
        </div>
      </div>

      {newProject && (
        <Suspense fallback={null}>
          <NewProjectDialog
            startWithRecording={newProject.withRecording}
            onClose={() => setNewProject(null)}
            onCreated={(opened) => {
              setNewProject(null);
              loadOpenedProject(opened, opened.projectPath ?? "");
              setExportDestination("");
            }}
          />
        </Suspense>
      )}
      <Suspense fallback={null}>{settingsOpen && <SettingsWindow onError={setError} />}</Suspense>
    </div>
  );
};

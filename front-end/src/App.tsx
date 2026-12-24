import { useShallow } from "zustand/react/shallow";
import React, { Suspense, useEffect, useState } from "react";
import { listenForProjects, listenForCaptionChanges } from "./lib/windowSync";
import { startMacMenu } from "./lib/macMenu";
import { startAgentSync } from "./stores/agentStore";
import { startNotesSync } from "./stores/notesStore";
import { ChevronRight, Clapperboard, Clock, FilePlus2, Film, Folder, FolderOpen, X } from "lucide-react";
import { EditorTopBar } from "./components/navigation/EditorTopBar";
import { StatusBar } from "./components/navigation/StatusBar";
import { Button, Notice } from "./components/ui";
import { followJobs } from "./stores/jobsStore";
import { finishBeforeClosing, watchChanges } from "./lib/closing";
import { useExportPage } from "./stores/exportPageStore";
import { useShortsStore } from "./stores/shortsStore";
import { exportTargets } from "./lib/exportTargets";
import { ofKind, pickShort } from "./stores/shortsStore";
import type { PublishRelease } from "./lib/types";
import { useProjectStore } from "./stores/projectStore";
import { useSettingsStore } from "./stores/settingsStore";
import { useWindowTitle } from "./hooks/useWindowTitle";
import { api } from "./lib/ipc";
import { ExportSettings, ExportStatus, FacelessCreated, OpenedProject } from "./lib/types";
import { listenTo } from "./lib/windowSync";
import { useFacelessStore } from "./stores/facelessStore";
import { useWorkspaceStore } from "./stores/workspaceStore";

// The start screen needs none of the editor: it and the dialogs load when first needed (the
// editor in the background once the start screen is up, so opening a project does not wait).
const FacelessHome = React.lazy(() =>
  import("./components/faceless/FacelessHome").then((m) => ({ default: m.FacelessHome })),
);
const loadWorkspace = () => import("./components/layout/DockWorkspace");
const DockWorkspace = React.lazy(() => loadWorkspace().then((m) => ({ default: m.DockWorkspace })));
/** An agent's upload, waiting for the user (`aeroedits-upload-ask`). */
type UploadAsk = { projectHandle: string; target: string; file: string; release: PublishRelease };

const ExportPage = React.lazy(() => import("./components/export/ExportPage").then((m) => ({ default: m.ExportPage })));
const NewProjectDialog = React.lazy(() =>
  import("./components/project/NewProjectDialog").then((m) => ({ default: m.NewProjectDialog })),
);

function getProjectFolderName(fullPath: string): string {
  const parts = fullPath.split(/[/\\]/).filter(Boolean);
  return parts.length > 0 ? parts[parts.length - 1] : fullPath;
}

function shortenPath(fullPath: string): string {
  const parts = fullPath.split(/[/\\]/).filter(Boolean);
  if (parts.length <= 2) return fullPath;
  return `…/${parts.slice(-2).join("/")}`;
}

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
    recentProjects,
    loadOpenedProject,
    clearProject,
    removeRecentProject,
    clearRecentProjects,
  } = useProjectStore(
    useShallow((s) => ({
      openedProject: s.openedProject,
      projectPath: s.projectPath,
      recentProjects: s.recentProjects,
      loadOpenedProject: s.loadOpenedProject,
      clearProject: s.clearProject,
      removeRecentProject: s.removeRecentProject,
      clearRecentProjects: s.clearRecentProjects,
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
  // Closing the window saves what is still being changed first.
  useEffect(() => {
    const stops = [watchChanges(), listenTo("aeroedits-closing", () => void finishBeforeClosing().finally(() => api.windowClose()))];
    return () => stops.forEach((stop) => stop());
  }, []);
  // The Export page, in place of the editor (UI-32); it belongs to the project it was opened for.
  const exportPage = useExportPage((s) => (s.open && s.open.projectHandle === project?.projectHandle ? s.open : null));
  const openExport = () => {
    if (!project) return;
    const { checked, selectedId, kind } = useShortsStore.getState();
    const shown = (project.shorts ?? []).filter((s) => ofKind(s, kind)).map((s) => s.id);
    useExportPage.getState().show(project.projectHandle, exportTargets(useWorkspaceStore.getState().workspace, shown, checked, pickShort(project.shorts, selectedId, kind)?.id));
  };
  // The start screen shows the Faceless page instead of the welcome.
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
  // An agent opened or created a project: show it as if opened from the menu.
  useEffect(() => {
    return listenTo<{ path: string; project: OpenedProject }>("aeroedits-agent-opened", (payload) => {
      useProjectStore.getState().loadOpenedProject(payload.project, payload.path);
      setExportDestination("");
    });
  }, []);

  // Once the start screen is up, fetch the editor so opening a project does not wait for it.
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
        if (useProjectStore.getState().openedProject?.projectHandle === projectHandle) useExportPage.getState().ask(projectHandle, asked);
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
      if (!payload.short && open && page.open?.projectHandle !== open.projectHandle) page.show(open.projectHandle, ["video"]);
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

  const openPath = async (targetPath: string) => {
    setBusy(true);
    setError(undefined);
    try {
      const opened = await api.openProject(targetPath);
      loadOpenedProject(opened, targetPath);
      setExportDestination("");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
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
    setExportDestination("");
    setFacelessHome(false);
    if (created.alreadyMade) {
      setNotice(
        `A ${created.alreadyMade.format} video on "${created.alreadyMade.topic}" was already made (${created.alreadyMade.kind}). Make sure this one is a new story.`,
      );
    }
  };

  return (
    <div className="flex flex-col h-screen w-screen overflow-hidden bg-studio-950 text-studio-100 select-none">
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

      {error && (
        <Notice tone="danger" onDismiss={() => setError(undefined)}>
          {error}
        </Notice>
      )}
      {notice && (
        <Notice tone="accent" onDismiss={() => setNotice(undefined)}>
          {notice}
        </Notice>
      )}

      <main className="flex-1 flex flex-col min-h-0 overflow-hidden relative">
        {project ? (
          <>
            {/* The editor stays as it was under the Export page, out of reach. */}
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
          </>
        ) : facelessHome ? (
          <Suspense fallback={null}>
            <FacelessHome
              busy={busy}
              onBack={() => setFacelessHome(false)}
              onOpen={(target) => void openPath(target).then(() => setFacelessHome(false))}
              onCreated={onFacelessCreated}
              onError={setError}
            />
          </Suspense>
        ) : (
          <Welcome
            busy={busy}
            onFaceless={() => setFacelessHome(true)}
            recentProjects={recentProjects}
            onEditRecording={() => setNewProject({ withRecording: true })}
            onStartEmpty={() => setNewProject({ withRecording: false })}
            onOpenFolder={handleOpenFolder}
            onOpenRecent={(recent) => void openPath(recent)}
            onRemoveRecent={removeRecentProject}
            onClearRecent={clearRecentProjects}
          />
        )}
      </main>

      <StatusBar
        exportJob={exportJob}
        onOpenExport={openExport}
        onShowExport={(output) => void showInFileManager(output)}
      />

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

    </div>
  );
};

/// The start screen: edit a recording, start empty, or pick up a recent project.
const Welcome: React.FC<{
  busy: boolean;
  recentProjects: string[];
  onEditRecording: () => void;
  onStartEmpty: () => void;
  onFaceless: () => void;
  onOpenFolder: () => void;
  onOpenRecent: (path: string) => void;
  onRemoveRecent: (path: string) => void;
  onClearRecent: () => void;
}> = ({ busy, recentProjects, onEditRecording, onStartEmpty, onFaceless, onOpenFolder, onOpenRecent, onRemoveRecent, onClearRecent }) => (
  <div className="flex-1 overflow-y-auto bg-studio-950">
    <div className="mx-auto w-full max-w-3xl px-6 py-14">
      <div className="flex items-center gap-3">
        <img src="/aeroedits-icon.svg" alt="" className="w-11 h-11" draggable={false} />
        <div>
          <h1 className="font-display text-display text-studio-100">AeroEdits</h1>
          <p className="text-body text-studio-400">Turn screen recordings into polished videos.</p>
        </div>
      </div>

      <div className="mt-10 grid gap-3 sm:grid-cols-2">
        <StartCard
          icon={Film}
          title="Edit a recording"
          detail="Start from a .aero recording: zooms from your clicks, the camera and every sound track."
          onClick={onEditRecording}
          disabled={busy}
          primary
        />
        <StartCard
          icon={FilePlus2}
          title="Start an empty project"
          detail="Build a video from imported clips, images and audio."
          onClick={onStartEmpty}
          disabled={busy}
        />
        <StartCard
          icon={Clapperboard}
          title="Faceless video"
          detail="Long or short, made from a topic: research, script, narration and graphics, no camera."
          onClick={onFaceless}
          disabled={busy}
        />
      </div>
      <div className="mt-3">
        <Button variant="ghost" icon={FolderOpen} onClick={onOpenFolder} disabled={busy}>
          Open a project or recording folder…
        </Button>
      </div>

      <section className="mt-10">
        <div className="flex items-center justify-between border-b border-studio-800 pb-2">
          <h2 className="flex items-center gap-2 text-label font-semibold text-studio-300">
            <Clock className="w-4 h-4 text-studio-500" /> Recent projects
          </h2>
          {recentProjects.length > 0 && (
            <Button variant="ghost" size="sm" onClick={onClearRecent} disabled={busy}>
              Clear list
            </Button>
          )}
        </div>
        {recentProjects.length === 0 ? (
          <p className="py-6 text-label text-studio-500">Projects you open show up here.</p>
        ) : (
          <ul className="mt-2 divide-y divide-studio-800/70">
            {recentProjects.map((recentPath) => (
              <li key={recentPath} className="group flex items-center gap-3">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => onOpenRecent(recentPath)}
                  className="flex flex-1 min-w-0 items-center gap-3 rounded-control px-2 py-2.5 text-left hover:bg-studio-900"
                >
                  <Folder className="w-5 h-5 text-accent-fg shrink-0" />
                  <span className="min-w-0 flex-1">
                    <span className="block text-body font-medium text-studio-100 truncate">
                      {getProjectFolderName(recentPath)}
                    </span>
                    <span className="block text-meta text-studio-500 truncate">{shortenPath(recentPath)}</span>
                  </span>
                  <ChevronRight className="w-4 h-4 text-studio-600 group-hover:text-studio-300" />
                </button>
                <button
                  type="button"
                  aria-label={`Remove ${getProjectFolderName(recentPath)} from recent projects`}
                  title="Remove from the list (the project stays on disk)"
                  onClick={() => onRemoveRecent(recentPath)}
                  className="h-8 w-8 inline-flex items-center justify-center rounded-control text-studio-500 opacity-0 group-hover:opacity-100 focus:opacity-100 hover:text-studio-200 hover:bg-studio-800"
                >
                  <X className="w-4 h-4" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  </div>
);

const StartCard: React.FC<{
  icon: typeof Film;
  title: string;
  detail: string;
  onClick: () => void;
  disabled?: boolean;
  primary?: boolean;
}> = ({ icon: Icon, title, detail, onClick, disabled, primary }) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    className={
      "group flex items-start gap-3 rounded-panel border p-4 text-left transition-colors disabled:opacity-50 " +
      (primary
        ? "sm:col-span-2 sm:items-center sm:p-5 border-accent/50 bg-accent/10 hover:bg-accent/15 hover:border-accent-hover"
        : "border-studio-700 bg-studio-900 hover:bg-studio-850 hover:border-studio-600")
    }
  >
    <span
      className={
        "h-10 w-10 shrink-0 inline-flex items-center justify-center rounded-control " +
        (primary ? "bg-accent text-white" : "bg-studio-800 text-studio-200")
      }
    >
      <Icon className="w-5 h-5" />
    </span>
    <span className="min-w-0">
      <span className="block text-body font-semibold text-studio-100">{title}</span>
      <span className="mt-0.5 block text-label text-studio-400">{detail}</span>
    </span>
  </button>
);

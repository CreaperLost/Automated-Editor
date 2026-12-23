import { closePage, dom } from "./dom";
import test, { after, beforeEach } from "node:test";
import assert from "node:assert/strict";
import React, { StrictMode, act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { UploadStep } from "../src/components/export/UploadStep";
import { ExportPage } from "../src/components/export/ExportPage";
import { exportTargets, targetState } from "../src/lib/exportTargets";
import { useExportPage } from "../src/stores/exportPageStore";
import { useProjectStore } from "../src/stores/projectStore";
import { packageSaver } from "../src/lib/packageSaver";
import type { DeliveryView, OpenedProject, PublishPackage, PublishPackageView } from "../src/lib/types";

const h = React.createElement;
after(() => {
  clearMocks();
  closePage();
});

/** What `export_deliveries` answers. */
let rows: DeliveryView[] = [];

/** The fake back end: each project's saved packages, every call in order, and how saves go. */
type Backend = {
  saved: Record<string, PublishPackage>;
  calls: string[];
  failSave?: string;
  /** Holds each save until released, to see what waits on it. */
  holdSaves?: boolean;
  release: () => void;
};

function backend(): Backend {
  let waiting: (() => void)[] = [];
  const b: Backend = {
    saved: {
      A: { title: "Saved A", description: "About A", tags: ["a"], aiDisclosure: false },
      B: { title: "Saved B", description: "About B", tags: ["b"], aiDisclosure: false },
    },
    calls: [],
    release: () => {
      const all = waiting;
      waiting = [];
      all.forEach((go) => go());
    },
  };
  const view = (handle: string): PublishPackageView =>
    ({
      target: "video",
      package: b.saved[handle],
      thumbnailData: "data:image/png;base64,AAAA",
      thumbnailSize: [1280, 720],
      uploads: [],
    }) as unknown as PublishPackageView;
  mockIPC(async (cmd, raw) => {
    const args = (raw ?? {}) as Record<string, unknown>;
    const handle = String(args.projectHandle ?? "");
    switch (cmd) {
      case "publish_accounts":
        return { connected: true, source: "environment", channels: [{ id: "ch", name: "Aero" }], channel: "ch" };
      case "publish_package":
        b.calls.push(`read ${handle}`);
        return view(handle);
      case "publish_package_save": {
        const pkg = args.package as PublishPackage;
        b.calls.push(`save ${handle} "${pkg.title}"`);
        if (b.holdSaves) await new Promise<void>((go) => waiting.push(go));
        if (b.failSave) throw b.failSave;
        b.saved[handle] = pkg;
        return view(handle);
      }
      case "publish_upload":
        b.calls.push(`upload ${handle} "${b.saved[handle].title}"`);
        return { id: "u1", status: "submitted", release: { kind: "private" }, attemptedAt: new Date().toISOString() };
      case "export_deliveries":
        return rows;
      case "chapters_list":
      case "project_chapters":
        return { chapters: [] };
      default:
        return null;
    }
  });
  return b;
}

/** Types `text` into the input or textarea `field` as a browser does. */
async function type(field: HTMLInputElement | HTMLTextAreaElement, text: string) {
  const proto = field instanceof dom.HTMLTextAreaElement ? dom.HTMLTextAreaElement.prototype : dom.HTMLInputElement.prototype;
  await act(async () => {
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(field, text);
    field.dispatchEvent(new dom.Event("input", { bubbles: true }));
  });
}

const settle = () => act(async () => new Promise((done) => setTimeout(done, 20)));
const title = () => dom.document.querySelector<HTMLInputElement>("input[placeholder^='Name the subject']")!;
const button = (name: RegExp) =>
  [...dom.document.querySelectorAll<HTMLButtonElement>("button")].find((b) => name.test(b.getAttribute("aria-label") ?? b.textContent ?? ""))!;

function mount() {
  dom.document.body.innerHTML = '<div id="app"></div>';
  const root = createRoot(dom.document.getElementById("app")!);
  const show = (handle: string | null) =>
    act(async () =>
      root.render(
        h(
          StrictMode,
          null,
          handle
            ? h(UploadStep, {
                key: handle,
                projectHandle: handle,
                target: "video",
                label: "Video",
                file: "/tmp/a.mp4",
                onOpenAccounts: () => undefined,
                onExport: () => undefined,
              })
            : null,
        ),
      ),
    );
  return { root, show };
}

beforeEach(() => packageSaver.reset());

// GAP-015, GAP-024: the change typed just before Close is not lost.
test("closing the page right after typing saves the last change to its project", async () => {
  const b = backend();
  const { root, show } = mount();
  await show("A");
  await settle();
  assert.equal(title().value, "Saved A");
  await type(title(), "Typed in A");
  assert.ok(packageSaver.pending("A", "video"), "the save waits for its timer");
  await show(null);
  await settle();
  assert.deepEqual(b.calls.filter((c) => c.startsWith("save")), ['save A "Typed in A"']);
  assert.equal(b.saved.A.title, "Typed in A");
  await act(async () => root.unmount());
});

// GAP-016: Upload sends what was typed and waits for it; a failed save sends nothing.
test("Upload waits for the last change to be saved, and a failed save stops it", async () => {
  const b = backend();
  const { root, show } = mount();
  await show("A");
  await settle();
  b.holdSaves = true;
  await type(title(), "Final title");
  await act(async () => button(/^Upload to Aero, private$/).click());
  await settle();
  assert.ok(!b.calls.some((c) => c.startsWith("upload")), "nothing goes up while the save is out");
  assert.equal(title().disabled, true, "the fields lock during the upload");
  b.release();
  await settle();
  const order = b.calls.filter((c) => !c.startsWith("read"));
  assert.deepEqual(order, ['save A "Final title"', 'upload A "Final title"']);

  b.holdSaves = false;
  b.failSave = "disk full";
  await type(title(), "Never uploaded");
  await act(async () => button(/^Upload to Aero, private$/).click());
  await settle();
  assert.equal(b.calls.filter((c) => c.startsWith("upload")).length, 1, "no second upload");
  assert.match(dom.document.body.textContent ?? "", /disk full/);
  await act(async () => root.unmount());
});

// GAP-011, GAP-024: switching projects keeps each package with its own project.
test("opening another project's page saves A's draft to A and shows B's package", async () => {
  const b = backend();
  const { root, show } = mount();
  await show("A");
  await settle();
  await type(title(), "Draft for A");
  await show("B");
  await settle();
  assert.equal(title().value, "Saved B", "B's own package, not A's draft");
  assert.equal(b.saved.A.title, "Draft for A");
  assert.equal(b.saved.B.title, "Saved B");
  assert.ok(!b.calls.some((c) => c.startsWith("save B")), "nothing written to B");
  await act(async () => root.unmount());
});

const row = (over: Partial<DeliveryView>): DeliveryView =>
  ({ jobId: "j1", label: "Video", request: { settings: {} }, state: "completed", progress: 1, outputPath: "/tmp/a.mp4", older: false, missing: false, ...over }) as DeliveryView;
const clip = (id: string, title: string) => ({ id, title, sourceStartUs: 0, sourceEndUs: 9_000_000, layout: {} });

/** The Export page as App shows it, from the store. */
function Page() {
  const page = useExportPage((s) => s.open);
  return page
    ? h(ExportPage, { page, aspectRatio: "16:9", destination: "/tmp/a.mp4", onChooseDestination: () => undefined, onStart: () => undefined, onCancel: () => undefined })
    : null;
}
async function openPage(go: () => void) {
  dom.document.body.innerHTML = '<div id="app"></div>';
  useProjectStore.setState({
    openedProject: { projectHandle: "A", revision: 1, durationUs: 6_000_000, shorts: [clip("s1", "First"), clip("s2", "Second")] } as unknown as OpenedProject,
  });
  const root = createRoot(dom.document.getElementById("app")!);
  await act(async () => {
    go();
    root.render(h(StrictMode, null, h(Page)));
  });
  await settle();
  return root;
}
const list = () => dom.document.querySelector("nav[aria-label='Selected for export']");
const text = () => dom.document.body.textContent ?? "";

test("Export is about the open video; only ticked shorts make it about several", () => {
  assert.deepEqual(exportTargets("edit", ["s1", "s2"], new Set(["s1", "s2"]), "s1"), ["video"]);
  assert.deepEqual(exportTargets("faceless", [], new Set(), undefined), ["video"]);
  assert.deepEqual(exportTargets("shorts", ["s1", "s2"], new Set(), "s2"), ["s2"]);
  assert.deepEqual(exportTargets("clips", ["s1", "s2"], new Set(["s2", "s1", "gone"]), "s2"), ["s1", "s2"]);
});

test("each video's state comes from its own exports and uploads", () => {
  assert.equal(targetState([], [], "video").text, "Not exported yet");
  assert.equal(targetState([row({ state: "running", progress: 0.62 })], [], "video").text, "Exporting 62%");
  assert.equal(targetState([row({ older: true })], [], "video").kind, "changed");
  assert.equal(targetState([row({})], [], "video").kind, "ready");
  assert.equal(targetState([row({})], [], "s1").kind, "none", "the full video's file is not the short's");
  assert.equal(targetState([row({})], [{ status: "scheduled" }] as never, "video").kind, "uploaded");
});

test("one video shows no list, and nothing uploads without the button", async () => {
  const b = backend();
  rows = [row({})];
  const root = await openPage(() => useExportPage.getState().show("A", ["video"]));
  assert.equal(list(), null);
  assert.match(text(), /Full video/);
  assert.ok(button(/^Export video$/), "step 1 has the export button");
  await act(async () => button(/Upload to YouTube$/).click());
  await settle();
  assert.equal(title().value, "Saved A");
  // An agent's upload opens step 2 on its video and waits there.
  await act(async () => useExportPage.getState().ask("A", { target: "video", file: "/tmp/a.mp4", release: { kind: "private" } }));
  await settle();
  assert.match(text(), /Your agent wants to upload this/);
  assert.ok(!b.calls.some((c) => c.startsWith("upload")), "nothing went up by itself");
  await act(async () => button(/^Upload to Aero, private$/).click());
  await settle();
  assert.equal(b.calls.filter((c) => c.startsWith("upload")).length, 1);
  await act(async () => root.unmount());
});

test("several selected stand in a list with their states; without a file only the upload button waits", async () => {
  const b = backend();
  rows = [row({ request: { shortId: "s1" } as DeliveryView["request"] })];
  const root = await openPage(() => useExportPage.getState().show("A", ["s1", "s2"], 2));
  assert.equal(list()!.querySelectorAll("li").length, 2);
  assert.match(list()!.textContent!, /First.*Ready to upload.*Second.*Not exported yet/);
  assert.equal(button(/^Upload to Aero, private$/).disabled, false);
  await act(async () => [...list()!.querySelectorAll("button")][1].click());
  await settle();
  assert.equal(title().disabled, false, "its text can be written before the export");
  assert.equal(button(/^Upload to Aero, private$/).disabled, true);
  assert.match(text(), /waits for the finished file/);
  await act(async () => button(/Export the file$/).click());
  await settle();
  assert.ok(button(/^Export 2 videos$/));
  assert.ok(!b.calls.some((c) => c.startsWith("upload")));
  rows = [];
  await act(async () => root.unmount());
});

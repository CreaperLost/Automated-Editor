// Preview builds only (`npm run build:preview`): stands in for the desktop app's backend, so
// the UI runs in a plain browser with a canned project. Not part of the app's build.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { accountTrouble, answer, askFormat, PROJECT_PATH, setAgentScene, setPlayhead, setRecorderScene, type AgentScene } from "./backend";
import clipUrl from "../../../test/fixtures/clip.mp4";
import { useProjectStore } from "../stores/projectStore";

mockWindows("main");
mockIPC(
  (cmd, args) => {
    const reply = answer(cmd, (args ?? {}) as Record<string, unknown>);
    if (reply === undefined) {
      console.warn(`[mock] no answer for ${cmd}`, args);
      return null;
    }
    return reply;
  },
  { shouldMockEvents: true },
);

// Finished exports play the 6 s test clip.
Object.assign((window as unknown as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, { convertFileSrc: () => clipUrl });

// For the screenshots: what the agent does, an event from the app, and where the playhead is.
Object.assign(window, {
  __mock: {
    accountTrouble,
    askFormat,
    agent: (scene: AgentScene) => {
      setAgentScene(scene);
      return emit("aeroedits-agent-activity");
    },
    emit,
    recorder: setRecorderScene,
    playhead: (currentTimeUs: number) => {
      setPlayhead(currentTimeUs);
      useProjectStore.setState({ currentTimeUs });
    },
  },
});

// File › Open recent lists the canned project as a recent one.
useProjectStore.setState({ recentProjects: [PROJECT_PATH] });

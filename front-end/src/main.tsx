import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import "./index.css";
import { isMac } from "./stores/hotkeyStore";
import { useProjectStore } from "./stores/projectStore";

// Development only: lets the browser preview load a stand-in project without the desktop app.
if (import.meta.env.DEV) {
  (window as unknown as { __aeroProjectStore?: typeof useProjectStore }).__aeroProjectStore = useProjectStore;
}

// Preview builds (`npm run build:preview`): a canned backend stands in for the desktop app.
if (import.meta.env.MODE === "mock") {
  await import("./mock/install");
}

// The Mac draws the page with WebKit, not Chromium: `mac:` in class names and `.mac` in index.css.
if (isMac) document.documentElement.classList.add("mac");

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}

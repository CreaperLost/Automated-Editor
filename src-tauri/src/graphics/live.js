// A graphic's page playing over the preview while its video is drawn (GFX-13). It stands in
// for what the renderer's runtime gives the page: its values, its size, its fonts, and the time.
(() => {
  // The renderer reads the clock as the video's; a page that starts its own stays still too.
  window.__hyperframes = {
    getVariables: () => {
      const holder = document.querySelector("[data-composition-variables]");
      const values = {};
      try {
        for (const v of JSON.parse(holder?.getAttribute("data-composition-variables") || "[]")) values[v.id] = v.default;
      } catch {
        // No declarations it can read: the page's own fallbacks stand.
      }
      return values;
    },
  };
  let asked = 0;
  let failed = null;
  const seek = (seconds) => {
    for (const timeline of Object.values(window.__timelines || {})) timeline.time(seconds, false);
    window.dispatchEvent(new CustomEvent("hf-seek", { detail: { time: seconds } }));
  };
  window.addEventListener("error", (event) => {
    failed ??= String(event.message || "an error in the page");
  });
  window.addEventListener("message", (event) => {
    if (event.source !== parent || typeof event.data?.seek !== "number") return;
    asked = event.data.seek;
    seek(asked);
  });
  document.addEventListener("DOMContentLoaded", () => {
    const root = document.querySelector("[data-composition-id]");
    document.body.style.margin = "0";
    if (root) {
      Object.assign(root.style, {
        position: "relative",
        overflow: "hidden",
        width: `${root.dataset.width}px`,
        height: `${root.dataset.height}px`,
      });
    }
  });
  window.addEventListener("load", async () => {
    await document.fonts.ready;
    // Text is measured by some pages when their timeline is built: only one that is there plays.
    if (!Object.keys(window.__timelines || {}).length) failed ??= "no timeline";
    if (!failed) seek(asked);
    // Not on a screen refresh: a frame that is not shown yet may get none.
    setTimeout(() => parent.postMessage(failed ? { liveFailed: failed } : { liveReady: true }, "*"), 0);
  });
})();

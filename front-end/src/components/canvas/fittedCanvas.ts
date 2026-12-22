import { useEffect, useState } from "react";

/** The canvas inside the preview's box, fitted like the preview: `aspect` is its shape. */
export function useFittedCanvas(ref: React.RefObject<HTMLElement | null>, aspect: number) {
  const [size, setSize] = useState({ w: 0, h: 0 });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref]);
  if (!size.w || !size.h) return { x: 0, y: 0, w: 0, h: 0 };
  const w = Math.min(size.w, size.h * aspect);
  const h = w / aspect;
  return { x: (size.w - w) / 2, y: (size.h - h) / 2, w, h };
}

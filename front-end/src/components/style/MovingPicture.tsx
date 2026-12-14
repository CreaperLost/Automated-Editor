import { useEffect, useRef, useState } from "react";
import type { StyleMoving } from "../../lib/types";

/** A sample playing: its frames in turn, 0.1 s apart, then `onDone`. */
export const MovingPicture: React.FC<{ moving: StyleMoving; alt: string; onDone: () => void }> = ({ moving, alt, onDone }) => {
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

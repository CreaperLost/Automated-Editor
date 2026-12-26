import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Eraser, Move, Pencil, Plus, Square, Trash2, Type, Undo2, X } from "lucide-react";
import { COLOURS, blockAt, erased, newBlock, placed, resized, shownItems, type Block, type SketchItem } from "../../lib/sketch";
import { numbered } from "../../lib/thumbnails";
import { useThumbnails } from "../../stores/thumbnailStore";
import { Button, DialogBackdrop, IconButton, Segmented, cn } from "../ui";
import { SketchView } from "./SketchView";

type Tool = "move" | "draw" | "erase";
type Point = { x: number; y: number };
/** What the pointer is doing until it is let go. */
type Gesture = { kind: "draw"; id: string } | { kind: "erase" } | { kind: "move"; block: Block; from: Point } | { kind: "size"; id: string; dx: number; dy: number };

/** How near its corner a box is taken by it, on screen. */
const CORNER_PX = 24;
const HISTORY = 100;
const newId = () => crypto.randomUUID();

/** Where things go on the thumbnail: boxes for the pictures and words, and a pen (PUB-3). Kept as it is drawn. */
export const SketchPad: React.FC<{ onClose: () => void }> = ({ onClose }) => {
  const { photos, draft, edit } = useThumbnails();
  const order = numbered(photos, draft.pictures);
  const things = order.flatMap((id) => photos.find((p) => p.id === id && p.kind !== "look") ?? []);
  const [tool, setTool] = useState<Tool>(things.length > 0 ? "move" : "draw");
  const [colour, setColour] = useState<string>(COLOURS[0].value);
  const [selected, setSelected] = useState<string>();
  /** The sketch while the pointer is down; let go, it is kept. */
  const [live, setLive] = useState<SketchItem[] | null>(null);
  const [past, setPast] = useState<SketchItem[][]>([]);
  const gesture = useRef<Gesture | null>(null);
  const paper = useRef<HTMLDivElement>(null);
  const items = live ?? draft.sketch;
  const shown = shownItems(items, order);
  const chosen = shown.find((i): i is Block => i.kind === "block" && i.id === selected);

  const keep = (next: SketchItem[]) => {
    if (next === draft.sketch) return;
    setPast((p) => [...p, draft.sketch].slice(-HISTORY));
    edit({ sketch: next });
  };
  const undo = () => {
    const last = past[past.length - 1];
    if (!last || live) return;
    setPast(past.slice(0, -1));
    edit({ sketch: last });
  };
  const change = (block: Block) => draft.sketch.map((i) => (i.id === block.id ? block : i));
  const removeChosen = () => {
    if (chosen) keep(draft.sketch.filter((i) => i.id !== chosen.id));
    setSelected(undefined);
  };
  /** Puts a box on the paper, or takes the one that is there. */
  const place = (of: Block["of"]) => {
    const there = of !== "thing" && draft.sketch.find((i) => i.kind === "block" && (typeof of === "string" ? i.of === of : typeof i.of === "object" && i.of.photo === of.photo));
    const block = there || newBlock(shown, of, newId());
    if (!there) keep([...draft.sketch, block]);
    setSelected(block.id);
    setTool("move");
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const undoing = (e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "z" && !(e.target instanceof HTMLInputElement);
      if (e.key !== "Escape" && !undoing) return;
      e.stopPropagation();
      e.preventDefault();
      if (undoing) undo();
      else onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  const at = (e: React.PointerEvent): Point & { scale: number } => {
    const box = paper.current!.getBoundingClientRect();
    const scale = 1280 / box.width;
    return { x: (e.clientX - box.left) * scale, y: (e.clientY - box.top) * scale, scale };
  };
  const down = (e: React.PointerEvent) => {
    if (e.button !== 0 || gesture.current) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const { x, y, scale } = at(e);
    if (tool === "draw") {
      const id = newId();
      gesture.current = { kind: "draw", id };
      setLive([...draft.sketch, { kind: "stroke", id, colour, points: [[x, y]] }]);
    } else if (tool === "erase") {
      gesture.current = { kind: "erase" };
      setLive(erased(draft.sketch, x, y));
    } else {
      const [right, bottom] = chosen ? [chosen.x + chosen.w, chosen.y + chosen.h] : [0, 0];
      const near = CORNER_PX * scale;
      if (chosen && x > right - near && x < right + near / 2 && y > bottom - near && y < bottom + near / 2) {
        gesture.current = { kind: "size", id: chosen.id, dx: right - x, dy: bottom - y };
        return;
      }
      const block = blockAt(shown, x, y);
      setSelected(block?.id);
      if (block) gesture.current = { kind: "move", block, from: { x, y } };
    }
  };
  const move = (e: React.PointerEvent) => {
    const doing = gesture.current;
    if (!doing) return;
    const { x, y } = at(e);
    if (doing.kind === "move") setLive(change(placed(doing.block, { x: doing.block.x + x - doing.from.x, y: doing.block.y + y - doing.from.y })));
    else if (doing.kind === "size") {
      const block = draft.sketch.find((i): i is Block => i.kind === "block" && i.id === doing.id);
      if (block) setLive(change(resized(block, x + doing.dx, y + doing.dy)));
    } else
      setLive((now) => {
        if (!now) return now;
        if (doing.kind === "erase") return erased(now, x, y);
        return now.map((i) => {
          if (i.kind !== "stroke" || i.id !== doing.id) return i;
          const [px, py] = i.points[i.points.length - 1];
          return Math.hypot(x - px, y - py) < 4 ? i : { ...i, points: [...i.points, [x, y]] };
        });
      });
  };
  const up = () => {
    if (!gesture.current) return;
    gesture.current = null;
    if (live && (live.length !== draft.sketch.length || live.some((i, n) => i !== draft.sketch[n]))) keep(live);
    setLive(null);
  };
  const nudge = (e: React.KeyboardEvent) => {
    if (!chosen) return;
    const by = e.shiftKey ? 40 : 10;
    const to = { ArrowLeft: { x: chosen.x - by }, ArrowRight: { x: chosen.x + by }, ArrowUp: { y: chosen.y - by }, ArrowDown: { y: chosen.y + by } }[e.key];
    if (to) keep(change(placed(chosen, to)));
    else if (e.key === "Delete" || e.key === "Backspace") removeChosen();
    else return;
    e.preventDefault();
  };

  return createPortal(
    <DialogBackdrop onClose={onClose} label="Sketch the layout">
      <div className="flex max-h-[94vh] w-full max-w-4xl flex-col overflow-y-auto rounded-panel border border-studio-700 bg-studio-900 p-5 shadow-2xl">
        <header className="mb-3 flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="text-title text-studio-100">Sketch the layout</h2>
            <p className="mt-0.5 text-label text-studio-400">Put things where they should be, about as large. Rough is fine: the lines and boxes never show.</p>
          </div>
          <IconButton icon={X} label="Close" onClick={onClose} />
        </header>
        <div className="mb-3 flex flex-wrap items-center gap-2" role="group" aria-label="Put on the sketch">
          {things.map((p) => (
            <Button key={p.id} size="sm" icon={Plus} title={p.label} onClick={() => place({ photo: p.id })}>
              <span className="max-w-32 truncate">
                @{order.indexOf(p.id) + 1} {p.label}
              </span>
            </Button>
          ))}
          <Button size="sm" icon={Type} onClick={() => place("words")}>
            Words
          </Button>
          <Button size="sm" icon={Square} title="A box for anything else: name it" onClick={() => place("thing")}>
            Something else
          </Button>
        </div>
        <div
          ref={paper}
          role="application"
          aria-label="The sketch. Arrow keys move the chosen box, Delete removes it."
          tabIndex={0}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
          onKeyDown={nudge}
          className={cn("mx-auto w-full max-w-[calc((94vh-19rem)*16/9)] touch-none overflow-hidden rounded-control border border-studio-700", tool === "move" ? "cursor-move" : "cursor-crosshair")}
        >
          <SketchView items={shown} order={order} words={draft.words} selected={tool === "move" ? selected : undefined}>
            {shown.length === 0 && (
              <p className="pointer-events-none absolute inset-0 flex items-center justify-center text-body text-zinc-500">{tool === "draw" ? "Draw here" : "Put a picture or the words on it"}</p>
            )}
            <span className="pointer-events-none absolute bottom-[1.5%] right-[1%] rounded-sm bg-black/70 px-1 text-meta text-white" title="YouTube covers this corner with the video's length">
              12:34
            </span>
          </SketchView>
        </div>
        <div className="mt-3 flex min-h-8 flex-wrap items-center gap-2">
          <Segmented
            label="Tool"
            value={tool}
            onChange={setTool}
            options={[
              { value: "move", label: <><Move className="h-3.5 w-3.5" aria-hidden /> Move</> },
              { value: "draw", label: <><Pencil className="h-3.5 w-3.5" aria-hidden /> Draw</> },
              { value: "erase", label: <><Eraser className="h-3.5 w-3.5" aria-hidden /> Erase</>, title: "Rubs out pen lines" },
            ]}
          />
          {tool === "draw" && (
            <div role="group" aria-label="Pen colour" className="flex items-center gap-1.5">
              {COLOURS.map((c) => (
                <button
                  key={c.value}
                  type="button"
                  title={c.name}
                  aria-label={c.name}
                  aria-pressed={c.value === colour}
                  onClick={() => setColour(c.value)}
                  className={cn("h-6 w-6 rounded-full border border-studio-500", c.value === colour && "ring-2 ring-accent-hover ring-offset-2 ring-offset-studio-900")}
                  style={{ background: c.value }}
                />
              ))}
            </div>
          )}
          {tool === "move" && chosen && (
            <>
              {chosen.of === "thing" && (
                <input
                  key={chosen.id}
                  autoFocus
                  aria-label="What is it?"
                  className="ui-field w-48"
                  maxLength={60}
                  defaultValue={chosen.label}
                  onChange={(e) => edit({ sketch: change({ ...chosen, label: e.target.value }) })}
                  placeholder="What is it? Burning car"
                />
              )}
              <Button size="sm" variant="ghost" icon={Trash2} onClick={removeChosen}>
                Remove
              </Button>
            </>
          )}
          <span className="ml-auto flex items-center gap-1">
            <Button size="sm" variant="ghost" icon={Undo2} disabled={past.length === 0} onClick={undo}>
              Undo
            </Button>
            <Button size="sm" variant="ghost" disabled={draft.sketch.length === 0} onClick={() => keep([])}>
              Clear
            </Button>
          </span>
        </div>
        <footer className="mt-4 flex items-end gap-3 border-t border-studio-800 pt-4">
          <div className="w-40 shrink-0 overflow-hidden rounded-control border border-studio-700">
            <SketchView items={shown} order={order} words={draft.words} />
          </div>
          <p className="min-w-0 flex-1 text-label text-studio-400">As small as on a phone. Can you still tell what is what?</p>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </footer>
      </div>
    </DialogBackdrop>,
    document.body,
  );
};

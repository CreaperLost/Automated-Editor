import React from "react";
import { PAPER, PEN, strokePath, wordsSize, type Block, type SketchItem } from "../../lib/sketch";
import { cn } from "../ui";
import { StudioPicture } from "./StudioPicture";

const across = (n: number) => `${(n / PAPER.w) * 100}%`;
const down = (n: number) => `${(n / PAPER.h) * 100}%`;
/** A size on the paper, whatever size the paper is shown at. */
const size = (n: number) => `${(n / PAPER.w) * 100}cqw`;

const Inside: React.FC<{ block: Block; order: string[]; words: string }> = ({ block, order, words }) => {
  if (block.of === "words") {
    const text = words.trim() || "WORDS";
    return (
      <span className="whitespace-nowrap font-black leading-none text-zinc-900" style={{ fontSize: size(wordsSize(block, text)) }}>
        {text}
      </span>
    );
  }
  if (block.of === "thing")
    return (
      <span className="px-1 text-center font-semibold leading-tight text-zinc-700" style={{ fontSize: size(34) }}>
        {block.label.trim() || "Something"}
      </span>
    );
  return (
    <>
      <StudioPicture of={{ photo: block.of.photo }} alt="" />
      <span className="absolute left-0 top-0 bg-black/80 px-[0.4em] py-[0.2em] font-semibold leading-none text-white" style={{ fontSize: size(30) }}>
        @{order.indexOf(block.of.photo) + 1}
      </span>
    </>
  );
};

/** The sketch as it stands, at any size: the plan of the thumbnail with the real pictures and words in it. */
export const SketchView: React.FC<{ items: SketchItem[]; order: string[]; words: string; selected?: string; className?: string; children?: React.ReactNode }> = ({ items, order, words, selected, className, children }) => (
  <div className={cn("relative aspect-video w-full select-none overflow-hidden bg-white", className)} style={{ containerType: "inline-size" }}>
    {items.map(
      (b) =>
        b.kind === "block" && (
          <div
            key={b.id}
            className={cn("absolute flex items-center justify-center overflow-hidden", b.of === "words" ? "bg-amber-100" : "bg-zinc-200", b.id === selected ? "outline-2 outline-blue-600" : "outline-1 outline-zinc-500")}
            style={{ left: across(b.x), top: down(b.y), width: across(b.w), height: down(b.h) }}
          >
            <Inside block={b} order={order} words={words} />
            {b.id === selected && <span className="absolute bottom-0 right-0 h-4 w-4 cursor-nwse-resize bg-blue-600" />}
          </div>
        ),
    )}
    <svg viewBox={`0 0 ${PAPER.w} ${PAPER.h}`} className="pointer-events-none absolute inset-0 h-full w-full" fill="none" strokeWidth={PEN} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      {items.map((s) => s.kind === "stroke" && <path key={s.id} d={strokePath(s.points)} stroke={s.colour} />)}
    </svg>
    {children}
  </div>
);

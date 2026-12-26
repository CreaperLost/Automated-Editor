/** The layout of a thumbnail as sketched by hand (PUB-3): pen strokes, and boxes for what goes where. */

/** The paper, in its own units. */
export const PAPER = { w: 1280, h: 720 } as const;
const SMALLEST = 60;
export const PEN = 10;
export const COLOURS = [
  { name: "Black", value: "#18181b" },
  { name: "Red", value: "#dc2626" },
  { name: "Orange", value: "#f59e0b" },
  { name: "Green", value: "#16a34a" },
  { name: "Blue", value: "#2563eb" },
] as const;

export interface Stroke {
  kind: "stroke";
  id: string;
  points: [number, number][];
  colour: string;
}

export interface Block {
  kind: "block";
  id: string;
  /** A picked picture of the library, the words on the thumbnail, or something named by the user. */
  of: { photo: string } | "words" | "thing";
  /** What a "thing" is. */
  label: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export type SketchItem = Stroke | Block;

const within = (n: number, low: number, high: number) => Math.min(Math.max(n, low), Math.max(low, high));

/** `items` without the boxes of pictures that are not picked any more. They come back with their picture. */
export const shownItems = (items: SketchItem[], picked: string[]): SketchItem[] =>
  items.filter((i) => i.kind === "stroke" || typeof i.of === "string" || picked.includes(i.of.photo));

/** A block kept whole on the paper. */
export function placed(block: Block, to: Partial<Pick<Block, "x" | "y" | "w" | "h">>): Block {
  const w = within(to.w ?? block.w, SMALLEST, PAPER.w);
  const h = within(to.h ?? block.h, SMALLEST, PAPER.h);
  return { ...block, w, h, x: within(to.x ?? block.x, 0, PAPER.w - w), y: within(to.y ?? block.y, 0, PAPER.h - h) };
}

/** Its corner pulled to a point: it grows from its other corner and stops at the paper's edge. */
export const resized = (block: Block, x: number, y: number): Block =>
  placed(block, { w: Math.min(x, PAPER.w) - block.x, h: Math.min(y, PAPER.h) - block.y });

/** Where a new block starts: pictures side by side from the right, words at the upper left. */
export function newBlock(items: SketchItem[], of: Block["of"], id: string): Block {
  const block = { kind: "block" as const, id, of, label: "" };
  if (of === "words") return { ...block, x: 60, y: 60, w: 620, h: 200 };
  const others = items.filter((i) => i.kind === "block" && i.of !== "words").length;
  return of === "thing" ? { ...block, x: 80 + (others % 4) * 60, y: 330 + (others % 3) * 30, w: 360, h: 280 } : { ...block, x: 780 - (others % 3) * 330, y: 120, w: 420, h: 600 };
}

/** The topmost block at a point. */
export const blockAt = (items: SketchItem[], x: number, y: number): Block | undefined =>
  items
    .filter((i): i is Block => i.kind === "block")
    .filter((b) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h)
    .pop();

function distance([x, y]: [number, number], [ax, ay]: [number, number], [bx, by]: [number, number]): number {
  const [dx, dy] = [bx - ax, by - ay];
  const along = dx || dy ? within(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy), 0, 1) : 0;
  return Math.hypot(x - ax - along * dx, y - ay - along * dy);
}

/** `items` without the pen strokes the eraser touches. Boxes are deleted on their own. */
export const erased = (items: SketchItem[], x: number, y: number, reach = 18): SketchItem[] =>
  items.filter((i) => i.kind === "block" || !i.points.some((p, n) => distance([x, y], i.points[Math.max(0, n - 1)], p) <= reach));

/** How tall words are written to fill a box, on one line. */
export const wordsSize = (block: Block, text: string) => Math.max(18, Math.min(block.h * 0.8, (block.w / Math.max(1, text.length)) * 1.6));

export const strokePath = (points: [number, number][]) =>
  points.length === 1 ? `M${points[0]} l0.1 0` : `M${points.map((p) => p.join(" ")).join(" L")}`;

/** What a block says to the image model. `order`: the picked pictures by their numbers. */
export function markOf(block: Block, order: string[], labels: Record<string, string>, words: string): string[] {
  if (block.of === "words") return ["words", words.trim()].filter(Boolean);
  if (block.of === "thing") return [block.label.trim() || "something"];
  return [`picture ${order.indexOf(block.of.photo) + 1}`, labels[block.of.photo] ?? ""].filter(Boolean);
}

/** The sketch as the image model gets it, or null when there is nothing on it. */
export function sketchImage(items: SketchItem[], order: string[], labels: Record<string, string>, words: string): string | null {
  const shown = shownItems(items, order);
  if (shown.length === 0) return null;
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [PAPER.w, PAPER.h];
  const g = canvas.getContext("2d");
  if (!g) return null;
  g.fillStyle = "#ffffff";
  g.fillRect(0, 0, PAPER.w, PAPER.h);
  g.textAlign = "center";
  g.textBaseline = "middle";
  for (const b of shown) {
    if (b.kind !== "block") continue;
    g.fillStyle = b.of === "words" ? "#fef3c7" : "#e4e4e7";
    g.fillRect(b.x, b.y, b.w, b.h);
    g.strokeStyle = "#71717a";
    g.lineWidth = 4;
    g.strokeRect(b.x, b.y, b.w, b.h);
    const lines = markOf(b, order, labels, words);
    const size = Math.min(34, b.h / (lines.length + 1));
    g.fillStyle = "#18181b";
    g.font = `600 ${size}px sans-serif`;
    lines.forEach((line, n) => g.fillText(line, b.x + b.w / 2, b.y + b.h / 2 + (n - (lines.length - 1) / 2) * size * 1.25, b.w - 16));
  }
  g.lineWidth = PEN;
  g.lineCap = "round";
  g.lineJoin = "round";
  for (const s of shown) {
    if (s.kind !== "stroke") continue;
    g.strokeStyle = s.colour;
    g.stroke(new Path2D(strokePath(s.points)));
  }
  return canvas.toDataURL("image/png");
}

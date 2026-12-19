/**
 * The shared panel kit (UI-13): every dock panel is built from these, so they look and behave
 * the same. A panel is a top bar (its main action and the one or two settings used every time),
 * a body (a list, cards or fields), and an optional bottom bar (Apply). The rest of the settings
 * sit in a `SettingsPopover`, help in tooltips. Lists share one set of keys: up and down move
 * (and seek), Space selects, Enter plays, Delete removes.
 */
import React, { useRef, useState } from "react";
import { ChevronRight, Info, SlidersHorizontal, type LucideIcon } from "lucide-react";
import { Button, IconButton, Popover, cn } from "./index";

/** A whole panel: top bar, a body that scrolls, an optional bottom bar. */
export const Panel: React.FC<{
  top?: React.ReactNode;
  bottom?: React.ReactNode;
  children?: React.ReactNode;
  /** The body scrolls (the default); off when the body handles its own scrolling. */
  scroll?: boolean;
  className?: string;
  bodyClassName?: string;
}> = ({ top, bottom, children, scroll = true, className, bodyClassName }) => (
  <div className={cn("h-full flex flex-col min-h-0 bg-studio-900/95", className)}>
    {top}
    <div className={cn("flex-1 min-h-0", scroll && "overflow-y-auto", bodyClassName)}>{children}</div>
    {bottom}
  </div>
);

/** The panel's top bar: its title or main control on the left, actions on the right. Rows
 *  under the first (an amount, sources) go in `children`. */
export const TopBar: React.FC<{
  title?: React.ReactNode;
  icon?: LucideIcon;
  /** Controls after the title, before the actions (a source picker). */
  lead?: React.ReactNode;
  actions?: React.ReactNode;
  children?: React.ReactNode;
  className?: string;
}> = ({ title, icon: Icon, lead, actions, children, className }) => (
  <div className={cn("shrink-0 px-2 py-2 space-y-2 border-b border-studio-800", className)}>
    <div className="flex items-center gap-1.5 min-h-[32px]">
      {Icon && <Icon className="w-4 h-4 ml-1 text-studio-400 shrink-0" aria-hidden />}
      {title && <h2 className="min-w-0 flex-1 truncate px-1 text-label font-semibold text-studio-100">{title}</h2>}
      {lead}
      {actions && <div className={cn("flex items-center gap-1.5 shrink-0", !title && !lead && "flex-1")}>{actions}</div>}
    </div>
    {children}
  </div>
);

/** The settings not used every time, behind the sliders button in the top bar. */
export const SettingsPopover: React.FC<{
  label: string;
  children: React.ReactNode;
  width?: number;
  align?: "left" | "right";
}> = ({ label, children, width = 300, align }) => (
  <Popover
    label={label}
    width={width}
    align={align}
    trigger={({ open, toggle, ref }) => (
      <IconButton
        ref={ref}
        icon={SlidersHorizontal}
        size="sm"
        label={label}
        aria-expanded={open}
        className={cn(open && "bg-studio-800")}
        onClick={toggle}
      />
    )}
  >
    <div className="space-y-3">{children}</div>
  </Popover>
);

/** Help that used to be a paragraph: an (i) with the words as its tooltip. */
export const Help: React.FC<{ children: string; className?: string }> = ({ children, className }) => (
  <span
    role="img"
    aria-label={children}
    title={children}
    className={cn("inline-flex align-middle ml-1 text-studio-500 hover:text-studio-300 cursor-help", className)}
  >
    <Info className="w-3.5 h-3.5" aria-hidden />
  </span>
);

/** The amber line above a list that says what is chosen and what it does. */
export const Summary: React.FC<{ children: React.ReactNode; className?: string; title?: string }> = ({
  children,
  className,
  title,
}) => (
  <p className={cn("min-w-0 truncate text-meta text-suggest-fg", className)} title={title}>
    {children}
  </p>
);

/** The bottom bar: what is chosen on the left, the main action on the right. */
export const BottomBar: React.FC<{ children: React.ReactNode; className?: string }> = ({ children, className }) => (
  <div className={cn("shrink-0 px-2 py-1.5 border-t border-studio-800 flex items-center gap-2", className)}>{children}</div>
);

/** What a panel shows before there is anything in it: one line and at most one button. */
export const EmptyState: React.FC<{
  children: React.ReactNode;
  action?: { label: string; onClick: () => void; icon?: LucideIcon; disabled?: boolean; title?: string };
  className?: string;
}> = ({ children, action, className }) => (
  <div className={cn("m-2 flex items-center gap-3 rounded-control border border-dashed border-studio-700 px-3 py-2.5", className)}>
    <p className="min-w-0 flex-1 text-label text-studio-400">{children}</p>
    {action && (
      <Button size="sm" variant="primary" icon={action.icon} disabled={action.disabled} title={action.title} onClick={action.onClick}>
        {action.label}
      </Button>
    )}
  </div>
);

/** A folded section: a chevron, its name, and its current value while folded. */
export const Fold: React.FC<{
  title: React.ReactNode;
  /** A few words saying how it is set, shown on the right while folded. */
  value?: React.ReactNode;
  /** A control on the right that stays (a switch). */
  control?: React.ReactNode;
  defaultOpen?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  children: React.ReactNode;
  className?: string;
}> = ({ title, value, control, defaultOpen = false, open: controlled, onOpenChange, children, className }) => {
  const [own, setOwn] = useState(defaultOpen);
  const open = controlled ?? own;
  const toggle = () => {
    setOwn(!open);
    onOpenChange?.(!open);
  };
  return (
    <section className={cn("border-t border-studio-800 first:border-t-0", className)}>
      <div className="flex items-center gap-2 min-h-[36px]">
        <button
          type="button"
          aria-expanded={open}
          onClick={toggle}
          className="flex min-w-0 flex-1 items-center gap-2 py-1.5 text-left text-label text-studio-100 hover:text-white"
        >
          <ChevronRight className={cn("w-3.5 h-3.5 shrink-0 text-studio-500 transition-transform", open && "rotate-90")} aria-hidden />
          <span className="min-w-0 flex-1 truncate">{title}</span>
          {!open && value != null && <span className="min-w-0 max-w-[55%] truncate text-meta text-studio-500">{value}</span>}
        </button>
        {control}
      </div>
      {open && <div className="pb-2.5 pl-5 space-y-2">{children}</div>}
    </section>
  );
};

/** A slider with its number in a field beside it: drag or type. */
export const SliderField: React.FC<{
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onChange: (value: number) => void;
  /** Shown in the field; the value itself by default. */
  format?: (value: number) => string;
  /** Typed text to a value; a plain number by default. */
  parse?: (text: string) => number;
  disabled?: boolean;
  help?: string;
  className?: string;
}> = ({ label, value, min, max, step = 1, unit, onChange, format, parse, disabled, help, className }) => {
  const shown = format ? format(value) : String(value);
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft == null) return;
    const next = parse ? parse(draft) : parseFloat(draft);
    setDraft(null);
    if (Number.isFinite(next)) onChange(Math.min(max, Math.max(min, next)));
  };
  return (
    <div className={cn("grid grid-cols-[minmax(0,7rem)_minmax(0,1fr)_4.5rem] items-center gap-2", className)}>
      <span className="truncate text-label text-studio-400">
        {label}
        {help && <Help>{help}</Help>}
      </span>
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(parseFloat(event.target.value))}
        className="w-full accent-accent"
      />
      <label className="flex h-7 items-center rounded-control border border-studio-700 bg-studio-850 px-1.5 focus-within:border-accent">
        <input
          aria-label={`${label} value`}
          value={draft ?? shown}
          disabled={disabled}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit();
            if (event.key === "Escape") setDraft(null);
            event.stopPropagation();
          }}
          className="w-full min-w-0 bg-transparent text-right font-mono text-meta tabular-nums text-studio-100 outline-none"
        />
        {unit && <span className="pl-0.5 text-meta text-studio-500">{unit}</span>}
      </label>
    </div>
  );
};

/** The keys every list shares. Give it the rows' count and what each key does. */
export function useListKeys({
  count,
  onMove,
  onSelect,
  onPlay,
  onRemove,
  extra,
}: {
  count: number;
  /** The cursor moved to `index` (seek there). */
  onMove?: (index: number) => void;
  onSelect?: (index: number) => void;
  onPlay?: (index: number) => void;
  onRemove?: (index: number) => void;
  /** Other keys: return true when handled. */
  extra?: (event: React.KeyboardEvent, index: number) => boolean;
}) {
  const [cursor, setCursorState] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  const at = Math.max(0, Math.min(cursor, count - 1));
  const setCursor = (index: number, scroll = true) => {
    setCursorState(index);
    if (scroll) listRef.current?.querySelectorAll<HTMLElement>("[role=option]")[index]?.scrollIntoView({ block: "nearest" });
  };
  const move = (index: number) => {
    if (index < 0 || index >= count) return;
    setCursor(index);
    onMove?.(index);
  };
  const onKeyDown = (event: React.KeyboardEvent) => {
    if (count === 0 || event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") move(at + (event.key === "ArrowDown" ? 1 : -1));
    else if (event.key === "Home") move(0);
    else if (event.key === "End") move(count - 1);
    else if (event.key === " " && onSelect) onSelect(at);
    else if (event.key === "Enter" && onPlay) onPlay(at);
    else if ((event.key === "Delete" || event.key === "Backspace") && onRemove) onRemove(at);
    else if (!extra?.(event, at)) return;
    event.preventDefault();
    event.stopPropagation();
  };
  /** Props for the row at `index`: a click moves the cursor there and keeps the keys. */
  const rowProps = (index: number) => ({
    onPointerDown: () => {
      setCursor(index, false);
      // The dock takes focus on a click; the list keeps it for its keys.
      window.setTimeout(() => listRef.current?.focus({ preventScroll: true }));
    },
    current: index === at,
  });
  return { cursor: at, setCursor, listRef, onKeyDown, rowProps };
}

/** `useListKeys` over items: each handler gets the item and its index. */
export function useListKeysFor<T>(
  items: T[],
  on: {
    onMove?: (item: T, index: number) => void;
    onSelect?: (item: T, index: number) => void;
    onPlay?: (item: T, index: number) => void;
    onRemove?: (item: T, index: number) => void;
    extra?: (event: React.KeyboardEvent, item: T, index: number) => boolean;
  },
) {
  const pick = (handler?: (item: T, index: number) => void) =>
    handler && ((index: number) => items[index] !== undefined && handler(items[index], index));
  return useListKeys({
    count: items.length,
    onMove: pick(on.onMove),
    onSelect: pick(on.onSelect),
    onPlay: pick(on.onPlay),
    onRemove: pick(on.onRemove),
    extra: on.extra && ((event, index) => items[index] !== undefined && on.extra!(event, items[index], index)),
  });
}

/** A list with the shared keys: pass `keys` from `useListKeys`. */
export const List: React.FC<{
  label: string;
  keys: Pick<ReturnType<typeof useListKeys>, "listRef" | "onKeyDown">;
  multiselect?: boolean;
  children: React.ReactNode;
  className?: string;
  /** The keys, said once as the list's tooltip. */
  hint?: string;
}> = ({ label, keys, multiselect, children, className, hint }) => (
  <ul
    ref={keys.listRef}
    role="listbox"
    aria-label={label}
    aria-multiselectable={multiselect || undefined}
    tabIndex={0}
    title={hint}
    onKeyDown={keys.onKeyDown}
    className={cn("outline-none py-1", className)}
  >
    {children}
  </ul>
);

/** A dense list row: what it is on the left, a value, then actions that show on hover. */
export const Row: React.FC<{
  current?: boolean;
  selected?: boolean;
  /** A row that is chosen to act on (a check box's state), for `aria-selected`. */
  chosen?: boolean;
  dim?: boolean;
  onClick?: (event: React.MouseEvent) => void;
  onDoubleClick?: (event: React.MouseEvent) => void;
  onPointerDown?: () => void;
  lead?: React.ReactNode;
  children: React.ReactNode;
  value?: React.ReactNode;
  actions?: React.ReactNode;
  tone?: "accent" | "suggest" | "danger";
  title?: string;
  className?: string;
}> = ({ current, selected, chosen, dim, onClick, onDoubleClick, onPointerDown, lead, children, value, actions, tone, title, className }) => (
  <li
    role="option"
    aria-selected={chosen ?? selected ?? false}
    title={title}
    onClick={onClick}
    onDoubleClick={onDoubleClick}
    onPointerDown={onPointerDown}
    className={cn(
      "group flex items-center gap-2 mx-1 rounded-control px-2 min-h-[32px] cursor-pointer transition-colors",
      current && "ring-1 ring-inset ring-accent/50",
      selected ? "bg-accent/10" : "hover:bg-studio-850",
      dim && "text-studio-500",
      tone === "suggest" && "italic text-suggest-fg",
      tone === "danger" && "text-danger-fg",
      className,
    )}
  >
    {lead}
    <div className="min-w-0 flex-1 truncate text-label">{children}</div>
    {value != null && <span className="shrink-0 font-mono text-meta tabular-nums text-studio-400">{value}</span>}
    {actions && (
      <div className="flex shrink-0 items-center gap-0.5 opacity-60 group-hover:opacity-100 group-aria-selected:opacity-100">
        {actions}
      </div>
    )}
  </li>
);

/** A time in a row, in one width so the labels line up. */
export const RowTime: React.FC<{ children: React.ReactNode; className?: string }> = ({ children, className }) => (
  <span className={cn("w-14 shrink-0 font-mono text-meta tabular-nums text-studio-300", className)}>{children}</span>
);

/** Cards in as many columns as fit, each at least `min` px wide. */
export const CardGrid: React.FC<{ min?: number; children: React.ReactNode; className?: string; label?: string }> = ({
  min = 120,
  children,
  className,
  label,
}) => (
  <div role="list" aria-label={label} className={cn("grid gap-2 p-2", className)} style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${min}px, 1fr))` }}>
    {children}
  </div>
);

/** One card: a picture with its length on it, a name, a detail line. */
export const Card: React.FC<{
  picture?: React.ReactNode;
  /** On the picture's corner: a length, a count. */
  badge?: React.ReactNode;
  name: React.ReactNode;
  detail?: React.ReactNode;
  selected?: boolean;
  onClick?: () => void;
  onDoubleClick?: () => void;
  actions?: React.ReactNode;
  title?: string;
  className?: string;
  draggable?: boolean;
  onDragStart?: (event: React.DragEvent) => void;
}> = ({ picture, badge, name, detail, selected, onClick, onDoubleClick, actions, title, className, draggable, onDragStart }) => (
  <div
    role="listitem"
    title={title}
    onClick={onClick}
    onDoubleClick={onDoubleClick}
    draggable={draggable}
    onDragStart={onDragStart}
    className={cn(
      "group relative flex flex-col gap-1 rounded-control p-1 cursor-pointer transition-colors",
      selected ? "bg-accent/10 ring-1 ring-accent/60" : "hover:bg-studio-850",
      className,
    )}
  >
    <div className="relative aspect-video overflow-hidden rounded-sm bg-studio-850">
      {picture}
      {badge != null && (
        <span className="absolute right-1 bottom-1 rounded-sm bg-black/70 px-1 font-mono text-meta tabular-nums text-white">{badge}</span>
      )}
      {actions && <div className="absolute right-1 top-1 flex gap-0.5 opacity-0 group-hover:opacity-100">{actions}</div>}
    </div>
    <div className="min-w-0 px-0.5">
      <p className="truncate text-label text-studio-100">{name}</p>
      {detail && <p className="truncate text-meta text-studio-500">{detail}</p>}
    </div>
  </div>
);

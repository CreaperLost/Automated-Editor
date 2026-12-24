/**
 * The shared UI kit: every screen builds its controls from these, so sizes, colours, focus
 * and disabled states match across the app. Colours come from the tokens in src/index.css.
 */
import React, { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { LucideIcon } from "lucide-react";
import { Check, ChevronDown, ChevronRight, Loader2 } from "lucide-react";

/** Joins class names, skipping empty ones. */
export function cn(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

// ---------------------------------------------------------------- buttons

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "subtle";
export type ButtonSize = "sm" | "md" | "lg";

const BUTTON_VARIANTS: Record<ButtonVariant, string> = {
  primary: "bg-accent text-white hover:bg-accent-hover border border-accent-hover/40 shadow-xs shadow-black/30",
  secondary: "bg-studio-800 text-studio-100 hover:bg-studio-700 border border-studio-700 hover:border-studio-600",
  ghost: "bg-transparent text-studio-300 hover:text-studio-100 hover:bg-studio-800 border border-transparent",
  subtle: "bg-accent/15 text-accent-fg hover:bg-accent/25 border border-accent/40",
  danger: "bg-danger/15 text-danger-fg hover:bg-danger/25 border border-danger/40",
};

const BUTTON_SIZES: Record<ButtonSize, string> = {
  sm: "h-control-sm px-2.5 gap-1.5 text-meta",
  md: "h-control px-3 gap-1.5 text-label",
  lg: "h-control-lg px-4 gap-2 text-body",
};

const ICON_SIZES: Record<ButtonSize, string> = {
  sm: "w-3.5 h-3.5",
  md: "w-4 h-4",
  lg: "w-4 h-4",
};

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: LucideIcon;
  /** Shown after the label (a chevron, a count). */
  trailing?: React.ReactNode;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ variant = "secondary", size = "md", icon: Icon, trailing, className, children, type = "button", ...rest }, ref) => (
    <button
      ref={ref}
      type={type}
      className={cn(
        "inline-flex items-center justify-center shrink-0 rounded-control font-medium whitespace-nowrap transition-colors disabled:opacity-45 disabled:pointer-events-none",
        BUTTON_VARIANTS[variant],
        BUTTON_SIZES[size],
        className,
      )}
      {...rest}
    >
      {Icon && <Icon className={cn(ICON_SIZES[size], "shrink-0", Icon === Loader2 && "animate-spin")} aria-hidden />}
      {children}
      {trailing}
    </button>
  ),
);
Button.displayName = "Button";

export interface IconButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  icon: LucideIcon;
  /** Read by screen readers and shown as the tooltip. */
  label: string;
  size?: ButtonSize;
  variant?: "ghost" | "secondary" | "primary" | "danger";
  /** A toggle that is on. */
  active?: boolean;
}

const ICON_BUTTON_SIZES: Record<ButtonSize, string> = {
  sm: "w-7 h-7",
  md: "w-8 h-8",
  lg: "w-9 h-9",
};

export const IconButton = React.forwardRef<HTMLButtonElement, IconButtonProps>(
  ({ icon: Icon, label, size = "md", variant = "ghost", active, className, title, type = "button", ...rest }, ref) => (
    <button
      ref={ref}
      type={type}
      aria-label={label}
      title={title ?? label}
      aria-pressed={active}
      className={cn(
        "inline-flex items-center justify-center shrink-0 rounded-control transition-colors disabled:opacity-40 disabled:pointer-events-none",
        ICON_BUTTON_SIZES[size],
        active
          ? "bg-accent/20 text-accent-fg border border-accent/40"
          : variant === "ghost"
            ? "text-studio-400 hover:text-studio-100 hover:bg-studio-800 border border-transparent"
            : BUTTON_VARIANTS[variant],
        className,
      )}
      {...rest}
    >
      <Icon className={cn(ICON_SIZES[size], Icon === Loader2 && "animate-spin")} aria-hidden />
    </button>
  ),
);
IconButton.displayName = "IconButton";

// ---------------------------------------------------------------- choices

/** An on/off switch. */
export const Switch: React.FC<{
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: React.ReactNode;
  disabled?: boolean;
  title?: string;
  className?: string;
}> = ({ checked, onChange, label, disabled, title, className }) => (
  <label
    className={cn(
      "inline-flex items-center gap-2 text-label text-studio-200 select-none",
      disabled ? "opacity-45 cursor-not-allowed" : "cursor-pointer",
      className,
    )}
    title={title}
  >
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors",
        checked ? "bg-accent border-accent-hover" : "bg-studio-800 border-studio-600",
      )}
    >
      <span
        className={cn(
          "inline-block h-3.5 w-3.5 rounded-full bg-white shadow-sm transition-transform",
          checked ? "translate-x-[18px]" : "translate-x-[3px]",
        )}
      />
    </button>
    {label}
  </label>
);

export interface SegmentOption<T extends string | number> {
  value: T;
  label: React.ReactNode;
  title?: string;
  disabled?: boolean;
}

/**
 * Arrow keys, Home and End within a group of choices (radio group, tab list): moves to the
 * next enabled choice and picks it, so the group is one Tab stop (GAP-028). Handled keys stop
 * here and never reach the editor's shortcuts. Returns whether it handled the key.
 */
export function groupKey<T>(
  event: React.KeyboardEvent<HTMLElement>,
  values: T[],
  enabled: (index: number) => boolean,
  current: number,
  pick: (value: T) => void,
): boolean {
  const n = values.length;
  if (n === 0) return false;
  const step = (from: number, by: number) => {
    for (let i = 1; i <= n; i++) {
      const at = (((from + by * i) % n) + n) % n;
      if (enabled(at)) return at;
    }
    return from;
  };
  let next: number;
  switch (event.key) {
    case "ArrowRight":
    case "ArrowDown":
      next = step(current, 1);
      break;
    case "ArrowLeft":
    case "ArrowUp":
      next = step(current, -1);
      break;
    case "Home":
      next = step(-1, 1);
      break;
    case "End":
      next = step(n, -1);
      break;
    default:
      return false;
  }
  event.preventDefault();
  event.stopPropagation();
  if (next !== current && enabled(next)) {
    pick(values[next]);
    const buttons = event.currentTarget.querySelectorAll<HTMLElement>("[data-choice]");
    buttons[next]?.focus();
  }
  return true;
}

/** A row of mutually exclusive choices. */
export function Segmented<T extends string | number>({
  options,
  value,
  onChange,
  size = "md",
  label,
  className,
}: {
  options: SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  /** Accessible name of the group. */
  label: string;
  className?: string;
}) {
  const current = options.findIndex((o) => o.value === value);
  // The one Tab stop: the chosen option, else the first that can be chosen.
  const stop = current >= 0 && !options[current].disabled ? current : options.findIndex((o) => !o.disabled);
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={cn("inline-flex flex-wrap max-w-full rounded-control border border-studio-700 bg-studio-900 p-0.5 gap-0.5", className)}
      onKeyDown={(event) =>
        groupKey(
          event,
          options.map((o) => o.value),
          (i) => !options[i].disabled,
          current >= 0 ? current : stop,
          onChange,
        )
      }
    >
      {options.map((option, index) => {
        const selected = option.value === value;
        return (
          <button
            key={String(option.value)}
            type="button"
            role="radio"
            data-choice=""
            tabIndex={index === stop ? 0 : -1}
            aria-checked={selected}
            title={option.title}
            disabled={option.disabled}
            onClick={() => onChange(option.value)}
            className={cn(
              // In a narrow panel the options wrap onto a second row, whole, instead of
              // pushing the group past the panel's edge or cutting their words.
              "flex-1 inline-flex items-center justify-center gap-1.5 rounded-[5px] px-2 font-medium whitespace-nowrap transition-colors disabled:opacity-40",
              size === "sm" ? "h-6 text-meta" : "h-7 text-label",
              selected
                ? "bg-accent/20 text-accent-fg shadow-[inset_0_0_0_1px_rgb(var(--accent-hover)/0.55)]"
                : "text-studio-400 hover:text-studio-100 hover:bg-studio-800",
            )}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

export interface TabItem<T extends string> {
  value: T;
  label: React.ReactNode;
  icon?: LucideIcon;
  title?: string;
}

/** Underlined tabs: workspaces, panel pages. */
export function Tabs<T extends string>({
  items,
  value,
  onChange,
  label,
  className,
  size = "md",
  variant = "underline",
  iconsWhenNarrow = false,
}: {
  items: TabItem<T>[];
  value: T | null;
  onChange: (value: T) => void;
  label: string;
  className?: string;
  size?: "sm" | "md";
  /** `segment`: a pill control, for pages inside a panel that already has a tab row. */
  variant?: "underline" | "segment";
  /** Inside a narrow `@container`, the tabs not selected show only their icon. */
  iconsWhenNarrow?: boolean;
}) {
  const segment = variant === "segment";
  const current = items.findIndex((i) => i.value === value);
  const stop = Math.max(0, current);
  return (
    <div
      role="tablist"
      aria-label={label}
      className={cn(segment ? "flex min-w-0 items-stretch gap-0.5 rounded-control bg-studio-950/70 p-0.5" : "flex items-stretch gap-1", className)}
      onKeyDown={(event) =>
        groupKey(
          event,
          items.map((i) => i.value),
          () => true,
          stop,
          onChange,
        )
      }
    >
      {items.map(({ value: item, label: text, icon: Icon, title }, index) => {
        const selected = item === value;
        return (
          <button
            key={item}
            type="button"
            role="tab"
            data-choice=""
            tabIndex={index === stop ? 0 : -1}
            aria-selected={selected}
            title={title ?? (iconsWhenNarrow && typeof text === "string" ? text : undefined)}
            onClick={() => onChange(item)}
            className={cn(
              "relative inline-flex items-center gap-1.5 px-3 font-medium transition-colors",
              size === "sm" ? "text-label" : "text-body",
              segment && "flex-1 min-w-0 justify-center rounded-[5px] px-2 whitespace-nowrap overflow-hidden",
              selected ? "text-studio-100" : "text-studio-400 hover:text-studio-100",
              segment && selected && "bg-studio-700 shadow-sm",
            )}
          >
            {Icon && <Icon className="w-4 h-4 shrink-0" aria-hidden />}
            {iconsWhenNarrow && Icon && !selected ? <span className="@max-[520px]:sr-only">{text}</span> : text}
            <span
              aria-hidden
              className={cn(
                "absolute left-2 right-2 -bottom-px h-0.5 rounded-full transition-colors",
                selected && !segment ? "bg-accent-hover" : "bg-transparent",
              )}
            />
          </button>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------- menu

export type MenuEntry =
  | {
      kind?: "item";
      label: string;
      icon?: LucideIcon;
      /** Shown on the right: a shortcut or a hint. */
      hint?: string;
      onSelect: () => void;
      disabled?: boolean;
      /** Why it is disabled, shown under the label. */
      disabledReason?: string;
      checked?: boolean;
      danger?: boolean;
    }
  | { kind: "separator" }
  /** A section title; `detail` is a line under it in body text. */
  | { kind: "heading"; label: string; detail?: string }
  | { kind: "submenu"; label: string; icon?: LucideIcon; entries: MenuEntry[]; disabled?: boolean };

/** A dropdown menu on a button: Escape closes it, arrows move, Enter chooses. */
export const Menu: React.FC<{
  trigger: (props: { open: boolean; toggle: () => void; ref: React.Ref<HTMLButtonElement> }) => React.ReactNode;
  entries: MenuEntry[];
  align?: "left" | "right";
  width?: number;
  label: string;
}> = ({ trigger, entries, align = "left", width = 260, label }) => {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown);
    // Focus the first item, so the keyboard can drive the menu at once.
    const focusFirst = window.setTimeout(() =>
      listRef.current?.querySelector<HTMLButtonElement>("[role=menuitem]:not(:disabled)")?.focus(),
    );
    return () => {
      window.clearTimeout(focusFirst);
      window.removeEventListener("pointerdown", onPointerDown);
    };
  }, [open]);

  const close = (refocus = true) => {
    setOpen(false);
    if (refocus) triggerRef.current?.focus();
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const items = [...(listRef.current?.querySelectorAll<HTMLButtonElement>("[role=menuitem]:not(:disabled)") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length];
    next?.focus();
  };

  return (
    <div ref={rootRef} className="relative" onKeyDown={onKeyDown}>
      {trigger({ open, toggle: () => setOpen((value) => !value), ref: triggerRef })}
      {open && (
        <div
          ref={listRef}
          role="menu"
          aria-label={label}
          style={{ width }}
          className={cn(
            "absolute top-full mt-1.5 z-1000 rounded-panel border border-studio-700 bg-studio-850 shadow-popover p-1",
            align === "right" ? "right-0" : "left-0",
          )}
        >
          <MenuEntries entries={entries} onDone={() => close(false)} />
        </div>
      )}
    </div>
  );
};

/** A hint short enough to sit on the right of its label (a key or a few characters); longer
 * ones go on their own line under it, so the label is never cut. */
export const isShortcut = (hint: string) => hint.length <= 12;

const MenuEntries: React.FC<{ entries: MenuEntry[]; onDone: () => void }> = ({ entries, onDone }) => (
  <>
    {entries.map((entry, index) => {
      if (entry.kind === "separator") return <div key={index} role="separator" className="my-1 h-px bg-studio-700/70" />;
      if (entry.kind === "heading")
        return (
          <div key={index} className="px-2.5 pt-2 pb-1">
            <div className="text-meta font-semibold uppercase tracking-wide text-studio-500">{entry.label}</div>
            {entry.detail && <div className="text-meta text-studio-400 break-words">{entry.detail}</div>}
          </div>
        );
      if (entry.kind === "submenu") return <SubMenu key={index} entry={entry} onDone={onDone} />;
      const Icon = entry.icon;
      return (
        <button
          key={index}
          type="button"
          role={entry.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={entry.checked}
          disabled={entry.disabled}
          onClick={() => {
            onDone();
            entry.onSelect();
          }}
          className={cn(
            "w-full flex items-start gap-2.5 rounded-control px-2.5 py-1.5 text-left text-label transition-colors focus-visible:shadow-none focus:bg-studio-700/70",
            entry.danger ? "text-danger-fg hover:bg-danger/15" : "text-studio-100 hover:bg-studio-700/70",
            "disabled:opacity-100 disabled:text-studio-500",
          )}
        >
          <span className="w-4 h-[18px] flex items-center justify-center shrink-0">
            {entry.checked ? <Check className="w-4 h-4 text-accent-fg" /> : Icon ? <Icon className="w-4 h-4 text-studio-400" /> : null}
          </span>
          <span className="flex-1 min-w-0">
            <span className="block break-words">{entry.label}</span>
            {entry.hint && !isShortcut(entry.hint) && (
              <span className="block text-meta text-studio-500 break-words">{entry.hint}</span>
            )}
            {entry.disabled && entry.disabledReason && (
              <span className="block text-meta text-studio-500">{entry.disabledReason}</span>
            )}
          </span>
          {entry.hint && isShortcut(entry.hint) && (
            <span className="text-meta text-studio-500 whitespace-nowrap pt-px">{entry.hint}</span>
          )}
        </button>
      );
    })}
  </>
);

const SubMenu: React.FC<{
  entry: Extract<MenuEntry, { kind: "submenu" }>;
  onDone: () => void;
}> = ({ entry, onDone }) => {
  const [open, setOpen] = useState(false);
  const Icon = entry.icon;
  return (
    <div className="relative" onMouseEnter={() => setOpen(true)} onMouseLeave={() => setOpen(false)}>
      <button
        type="button"
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={entry.disabled}
        onClick={() => setOpen((value) => !value)}
        onKeyDown={(event) => {
          if (event.key === "ArrowRight") {
            event.preventDefault();
            setOpen(true);
          }
        }}
        className="w-full flex items-center gap-2.5 rounded-control px-2.5 py-1.5 text-left text-label text-studio-100 hover:bg-studio-700/70 focus:bg-studio-700/70 focus-visible:shadow-none disabled:text-studio-500"
      >
        <span className="w-4 h-4 flex items-center justify-center shrink-0">
          {Icon && <Icon className="w-4 h-4 text-studio-400" />}
        </span>
        <span className="flex-1 min-w-0 break-words">{entry.label}</span>
        <ChevronRight className="w-3.5 h-3.5 text-studio-500" />
      </button>
      {open && (
        <div
          role="menu"
          aria-label={entry.label}
          className="absolute left-full top-0 -mt-1 ml-1 w-72 rounded-panel border border-studio-700 bg-studio-850 shadow-popover p-1"
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft") {
              event.stopPropagation();
              setOpen(false);
            }
          }}
        >
          <MenuEntries entries={entry.entries} onDone={onDone} />
        </div>
      )}
    </div>
  );
};

/** Where a context menu opens: a point in the window, its entries and a name for screen readers. */
export interface ContextMenuAt {
  x: number;
  y: number;
  entries: MenuEntry[];
  label: string;
}

/**
 * A menu at a point (right-click, Shift+F10 or the menu key): kept inside the window, Escape,
 * an outside click, a scroll or leaving the window close it, arrows move and Enter chooses.
 */
export const ContextMenu: React.FC<{ at: ContextMenuAt | null; onClose: () => void; width?: number }> = ({ at, onClose, width = 240 }) => {
  const listRef = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useLayoutEffect(() => {
    if (!at) return setPlace(null);
    const menu = listRef.current;
    const w = menu?.offsetWidth ?? width;
    const h = menu?.offsetHeight ?? 0;
    const margin = 4;
    setPlace({
      left: Math.max(margin, Math.min(at.x, window.innerWidth - w - margin)),
      top: Math.max(margin, at.y + h + margin > window.innerHeight ? at.y - h : at.y),
    });
  }, [at, width]);

  useEffect(() => {
    if (!at) return;
    const close = () => closeRef.current();
    const onPointerDown = (event: PointerEvent) => {
      if (!listRef.current?.contains(event.target as Node)) close();
    };
    // Only when what was clicked scrolls away under it. Another panel may scroll by itself: a
    // right-click on a clip selects it, and the inspector then shows other settings.
    const onScroll = (event: Event) => {
      const target = event.target as Node;
      if (listRef.current?.contains(target)) return;
      if (target instanceof Element) {
        const box = target.getBoundingClientRect();
        if (at.x < box.left || at.x > box.right || at.y < box.top || at.y > box.bottom) return;
      }
      close();
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    const focusFirst = window.setTimeout(() =>
      listRef.current?.querySelector<HTMLButtonElement>("[role^=menuitem]:not(:disabled)")?.focus(),
    );
    return () => {
      window.clearTimeout(focusFirst);
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
    };
  }, [at]);

  if (!at) return null;
  const onKeyDown = (event: React.KeyboardEvent) => {
    // The editor's own shortcuts wait while the menu is open.
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const items = [...(listRef.current?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]:not(:disabled)") ?? [])];
    const index = items.indexOf(document.activeElement as HTMLButtonElement);
    items[(index + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
  };
  return createPortal(
    <div
      ref={listRef}
      role="menu"
      aria-label={at.label}
      data-context-menu
      onKeyDown={onKeyDown}
      onContextMenu={(event) => event.preventDefault()}
      style={{ width, left: place?.left ?? at.x, top: place?.top ?? at.y, visibility: place ? "visible" : "hidden" }}
      className="fixed z-1000 max-h-[calc(100vh-8px)] overflow-y-auto rounded-panel border border-studio-700 bg-studio-850 shadow-popover p-1"
    >
      <MenuEntries entries={at.entries} onDone={onClose} />
    </div>,
    document.body,
  );
};

/** Where a popover goes: under its trigger, or over it where the window ends below (the bar at
 *  the bottom); kept 8 px inside the window (a dock panel at the
 *  window's edge would otherwise cut it off). */
export function popoverPlace(trigger: { left: number; right: number; top?: number; bottom: number }, width: number, align: "left" | "right", view: { width: number; height: number }) {
  const shown = Math.min(width, view.width - 16);
  const wanted = align === "right" ? trigger.right - shown : trigger.left;
  const left = Math.max(8, Math.min(wanted, view.width - shown - 8));
  const top = trigger.bottom + 6;
  const above = (trigger.top ?? 0) - 6;
  if (view.height - top < 160 && above > view.height - top)
    return { left, bottom: view.height - above, width: shown, maxHeight: Math.min(view.height * 0.7, above - 8) };
  return { left, top, width: shown, maxHeight: Math.max(120, Math.min(view.height * 0.7, view.height - top - 8)) };
}

/** Settings that are not used every time, behind a button: outside click and Escape close it. */
export const Popover: React.FC<{
  trigger: (props: { open: boolean; toggle: () => void; ref: React.Ref<HTMLButtonElement> }) => React.ReactNode;
  /** A function gets `close`, for choices that end the visit. */
  children: React.ReactNode | ((close: () => void) => React.ReactNode);
  label: string;
  align?: "left" | "right";
  width?: number;
}> = ({ trigger, children, label, align = "right", width = 300 }) => {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<ReturnType<typeof popoverPlace> | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    if (!open) return setPlace(null);
    const measure = () => {
      const rect = triggerRef.current?.getBoundingClientRect();
      if (rect) setPlace(popoverPlace(rect, width, align, { width: window.innerWidth, height: window.innerHeight }));
    };
    measure();
    // A panel scrolled or resized under it moves the trigger; scrolling inside it doesn't.
    const onScroll = (event: Event) => {
      if (!popRef.current?.contains(event.target as Node)) measure();
    };
    window.addEventListener("resize", measure);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", measure);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, width, align]);
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!rootRef.current?.contains(target) && !popRef.current?.contains(target)) setOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [open]);
  return (
    <div
      ref={rootRef}
      className="relative"
      onKeyDown={(event) => {
        if (event.key !== "Escape" || !open) return;
        event.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
      }}
    >
      {trigger({ open, toggle: () => setOpen((value) => !value), ref: triggerRef })}
      {open &&
        createPortal(
          <div
            ref={popRef}
            role="dialog"
            aria-label={label}
            style={{ width: place?.width ?? width, left: place?.left ?? 0, top: place?.top ?? (place ? undefined : 0), bottom: place?.bottom, maxHeight: place?.maxHeight, visibility: place ? "visible" : "hidden" }}
            className="fixed z-1000 overflow-y-auto rounded-panel border border-studio-700 bg-studio-850 shadow-popover p-3"
          >
            {typeof children === "function" ? children(() => setOpen(false)) : children}
          </div>,
          document.body,
        )}
    </div>
  );
};

/** The usual trigger for a menu: a ghost button with a chevron. */
export const MenuButton = React.forwardRef<
  HTMLButtonElement,
  { open: boolean; onClick: () => void; children: React.ReactNode; icon?: LucideIcon; className?: string; title?: string }
>(({ open, onClick, children, icon, className, title }, ref) => (
  <Button
    ref={ref}
    variant="ghost"
    icon={icon}
    aria-haspopup="menu"
    aria-expanded={open}
    onClick={onClick}
    title={title}
    className={cn(open && "bg-studio-800 text-studio-100", className)}
    trailing={<ChevronDown className={cn("w-3.5 h-3.5 text-studio-500 transition-transform", open && "rotate-180")} />}
  >
    {children}
  </Button>
));
MenuButton.displayName = "MenuButton";

// ---------------------------------------------------------------- small pieces

export type Tone = "neutral" | "accent" | "video" | "audio" | "caption" | "zoom" | "suggest" | "danger" | "success";

const TONES: Record<Tone, string> = {
  neutral: "bg-studio-800 text-studio-300 border-studio-700",
  accent: "bg-accent/15 text-accent-fg border-accent/40",
  video: "bg-video/15 text-video-fg border-video/40",
  audio: "bg-audio/15 text-audio-fg border-audio/40",
  caption: "bg-caption-fill text-caption border-caption/40",
  zoom: "bg-zoom/15 text-zoom-fg border-zoom/40",
  suggest: "bg-suggest/15 text-suggest-fg border-suggest/40",
  danger: "bg-danger/15 text-danger-fg border-danger/40",
  success: "bg-success/15 text-success-fg border-success/40",
};

/** A small status label. */
export const Badge: React.FC<{ tone?: Tone; children: React.ReactNode; className?: string; title?: string }> = ({
  tone = "neutral",
  children,
  className,
  title,
}) => (
  <span
    title={title}
    className={cn(
      "inline-flex items-center gap-1 h-5 px-1.5 rounded-sm border text-meta font-medium whitespace-nowrap",
      TONES[tone],
      className,
    )}
  >
    {children}
  </span>
);

/** A key on the keyboard, as in a shortcut hint. */
export const Kbd: React.FC<{ children: React.ReactNode; className?: string }> = ({ children, className }) => (
  <kbd
    className={cn(
      "inline-flex items-center h-5 min-w-[20px] justify-center px-1.5 rounded-sm border border-studio-700 bg-studio-850 font-sans text-meta text-studio-300",
      className,
    )}
  >
    {children}
  </kbd>
);

/** The title row of a panel: a name, an optional icon, actions on the right. */
export const PanelHeader: React.FC<{
  title: React.ReactNode;
  icon?: LucideIcon;
  /** A quieter detail after the title. */
  detail?: React.ReactNode;
  actions?: React.ReactNode;
  className?: string;
}> = ({ title, icon: Icon, detail, actions, className }) => (
  <div className={cn("shrink-0 flex items-center gap-1.5 min-h-[48px] px-3 py-2 border-b border-studio-800", className)}>
    {Icon && <Icon className="w-4 h-4 text-studio-400 shrink-0" aria-hidden />}
    <div className="min-w-0 flex-1 flex items-baseline gap-2">
      <h2 className="text-label font-semibold text-studio-100 truncate">{title}</h2>
      {detail && <span className="text-meta text-studio-500 truncate">{detail}</span>}
    </div>
    {actions && <div className="flex items-center gap-1 shrink-0">{actions}</div>}
  </div>
);

/** A labelled row in a settings list: label left, control right. */
export const Field: React.FC<{
  label: React.ReactNode;
  hint?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
  /** The label stays beside the control's first line (a control that opens a list under it). */
  top?: boolean;
}> = ({ label, hint, children, className, top }) => {
  const id = useId();
  return (
    <div className={cn("grid grid-cols-[7rem_minmax(0,1fr)] gap-x-3 gap-y-1", top ? "items-start" : "items-center", className)}>
      <span id={id} className={cn("text-label text-studio-400", top && "leading-8")}>
        {label}
      </span>
      <div aria-labelledby={id} className="min-w-0">
        {children}
      </div>
      {hint && <p className="col-start-2 text-meta text-studio-500">{hint}</p>}
    </div>
  );
};

/** A message in a strip: errors, notices. */
/** The dimmed screen behind a dialog. A press on it, not on the dialog, calls `onClose`. */
const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** Whether a dialog is open: editor shortcuts stay off while one is (GAP-019). */
export function modalOpen(): boolean {
  return typeof document !== "undefined" && document.querySelector("[data-modal]") !== null;
}

/**
 * The backdrop of a dialog, and its keyboard boundary (GAP-019): focus moves into the dialog
 * when it opens, Tab stays inside it, keys pressed in it never reach the editor's shortcuts, and
 * focus goes back where it was when it closes.
 */
export const DialogBackdrop: React.FC<{
  onClose?: () => void;
  selectable?: boolean;
  /** The dialog's accessible name, for dialogs whose own box has none. */
  label?: string;
  children: React.ReactNode;
}> = ({ onClose, selectable, label, children }) => {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const box = ref.current;
    if (!box) return;
    const before = document.activeElement as HTMLElement | null;
    if (!box.contains(document.activeElement)) {
      const first = box.querySelector<HTMLElement>("[autofocus]") ?? box.querySelector<HTMLElement>(FOCUSABLE);
      (first ?? box).focus({ preventScroll: true });
    }
    return () => {
      if (before && document.contains(before)) before.focus({ preventScroll: true });
    };
  }, []);
  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    // Escape still reaches the window, where dialogs close themselves.
    if (event.key !== "Escape") event.stopPropagation();
    if (event.key !== "Tab") return;
    const box = ref.current;
    if (!box) return;
    const stops = Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => !el.closest("[hidden], [inert]"));
    if (stops.length === 0) {
      event.preventDefault();
      return;
    }
    const first = stops[0];
    const last = stops[stops.length - 1];
    const at = document.activeElement;
    if (event.shiftKey && (at === first || at === box)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && at === last) {
      event.preventDefault();
      first.focus();
    }
  };
  return (
    <div
      ref={ref}
      data-modal=""
      tabIndex={-1}
      role={label ? "dialog" : undefined}
      aria-modal={label ? true : undefined}
      aria-label={label}
      className={cn(
        "fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4 outline-hidden",
        !selectable && "select-none",
      )}
      onKeyDown={onKeyDown}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose?.();
      }}
    >
      {children}
    </div>
  );
};

export const Notice: React.FC<{
  tone?: "danger" | "accent" | "suggest" | "neutral";
  children: React.ReactNode;
  onDismiss?: () => void;
  action?: React.ReactNode;
  className?: string;
}> = ({ tone = "neutral", children, onDismiss, action, className }) => (
  <div
    role={tone === "danger" ? "alert" : "status"}
    className={cn(
      "flex items-center gap-3 px-4 py-2 text-label border-b",
      tone === "danger" && "bg-danger/10 border-danger/30 text-danger-fg",
      tone === "accent" && "bg-accent/10 border-accent/30 text-accent-fg",
      tone === "suggest" && "bg-suggest/10 border-suggest/30 text-suggest-fg",
      tone === "neutral" && "bg-studio-900 border-studio-800 text-studio-300",
      className,
    )}
  >
    <div className="flex-1 min-w-0">{children}</div>
    {action}
    {onDismiss && (
      <button
        type="button"
        onClick={onDismiss}
        aria-label="Dismiss"
        className="h-7 w-7 inline-flex items-center justify-center rounded-control opacity-70 hover:opacity-100 hover:bg-white/5"
      >
        ×
      </button>
    )}
  </div>
);

export * from "./panel";

import React, { useEffect, useRef } from "react";
import { cn } from "../ui";

/** A section's page beside the side bar: a title, what it is for, its actions, then the rest. */
export const Page: React.FC<{
  title: string;
  detail?: React.ReactNode;
  actions?: React.ReactNode;
  children?: React.ReactNode;
}> = ({ title, detail, actions, children }) => (
  <div className="min-h-0 flex-1 overflow-y-auto">
    <div className="mx-auto w-full max-w-6xl px-4 py-5 sm:px-8 sm:py-7">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <div className="min-w-0 flex-1">
          <h1 className="font-display text-display text-studio-100">{title}</h1>
          {detail && <p className="mt-0.5 truncate text-body text-studio-400">{detail}</p>}
        </div>
        {actions && <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>}
      </header>
      {children}
    </div>
  </div>
);

/** A box on a page. */
export const Card: React.FC<{ title?: React.ReactNode; actions?: React.ReactNode; className?: string; children?: React.ReactNode; label?: string }> = ({
  title,
  actions,
  className,
  children,
  label,
}) => (
  <section aria-label={label ?? (typeof title === "string" ? title : undefined)} className={cn("rounded-panel border border-studio-800 bg-studio-900 p-4 sm:p-5", className)}>
    {title && (
      <div className="mb-3 flex items-center gap-2">
        <h2 className="min-w-0 flex-1 text-title text-studio-100">{title}</h2>
        {actions}
      </div>
    )}
    {children}
  </section>
);

/**
 * Lies over the editor, which stays open under it as it was. While a video is open it takes the
 * keys, so none of them reaches the timeline underneath (`modalOpen`).
 */
export const OverEditor: React.FC<{ videoOpen: boolean; className?: string; children: React.ReactNode }> = ({ videoOpen, className, children }) => {
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => root.current?.focus({ preventScroll: true }), []);
  return (
    <div ref={root} tabIndex={-1} data-modal={videoOpen ? "" : undefined} data-section-page className={cn("absolute inset-0 z-40 flex flex-col bg-studio-950 outline-hidden focus-visible:shadow-none", className)}>
      {children}
    </div>
  );
};

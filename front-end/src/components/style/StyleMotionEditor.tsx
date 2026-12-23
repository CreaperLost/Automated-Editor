import React from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button, IconButton } from "../ui";
import type { Style } from "../../lib/types";
import { linesOf } from "../../lib/graphicKinds";

/** As many graphics of its own as a style may bring (`style::MAX_OWN_GRAPHICS`). */
const MOST = 4;

/** The style's motion rules and the few graphics it brings of its own (KIT-15). Each field saves
 *  when it loses focus. */
export const StyleMotionEditor: React.FC<{ style: Style; onChange: (next: (style: Style) => Style) => void }> = ({ style, onChange }) => {
  const own = style.ownGraphics ?? [];
  // A row is kept here until both its fields are filled: the app refuses half of one.
  const [draft, setDraft] = React.useState<{ kind: string; graphic: string }>();
  const set = (index: number, patch: Partial<{ kind: string; graphic: string }>) =>
    onChange((s) => ({ ...s, ownGraphics: (s.ownGraphics ?? []).map((o, i) => (i === index ? { ...o, ...patch } : o)) }));
  const field = (label: string, value: string, placeholder: string, max: number, save: (v: string) => void) => (
    <input
      key={`${label}-${value}`}
      aria-label={label}
      placeholder={placeholder}
      defaultValue={value}
      maxLength={max}
      onBlur={(e) => e.target.value.trim() !== value && save(e.target.value.trim())}
      className="ui-field w-full min-w-0"
    />
  );
  const fill = (patch: Partial<{ kind: string; graphic: string }>) => {
    const next = { kind: "", graphic: "", ...draft, ...patch };
    if (next.kind && next.graphic) {
      setDraft(undefined);
      onChange((s) => ({ ...s, ownGraphics: [...(s.ownGraphics ?? []), next] }));
    } else setDraft(next);
  };
  return (
    <div className="space-y-3">
      <label className="block space-y-1">
        <span className="text-label text-studio-400">Motion, one rule a line</span>
        <textarea
          key={`motion-${(style.motion ?? []).join("\n")}`}
          aria-label="Motion rules, one a line"
          defaultValue={(style.motion ?? []).join("\n")}
          placeholder={"Cards rise 20 px in 0.3 s\nNothing bounces"}
          onBlur={(e) => {
            const motion = linesOf(e.target.value);
            if (motion.join("\n") !== (style.motion ?? []).join("\n")) onChange((s) => ({ ...s, motion }));
          }}
          className="ui-field w-full h-16 resize-y"
        />
      </label>
      <div className="space-y-1" role="list" aria-label="Graphics of its own">
        <div className="flex items-center">
          <span className="flex-1 text-label text-studio-400">Graphics of its own, {MOST} at most</span>
          <Button
            size="sm"
            variant="ghost"
            icon={Plus}
            disabled={own.length >= MOST || draft !== undefined}
            onClick={() => setDraft({ kind: "", graphic: "" })}
          >
            Add
          </Button>
        </div>
        {own.length === 0 && !draft && (
          <p className="text-meta text-studio-500">None: the preset&apos;s graphics, drawn in this look.</p>
        )}
        {own.map((o, index) => (
          <div key={index} role="listitem" className="flex items-center gap-1">
            {field(`Own graphic ${index + 1}: for`, o.kind, "For: verdict", 40, (kind) => kind && set(index, { kind }))}
            {field(`Own graphic ${index + 1}: graphic`, o.graphic, "Graphic: my-stamp", 80, (graphic) => graphic && set(index, { graphic }))}
            <IconButton
              icon={Trash2}
              size="sm"
              label={`Remove ${o.graphic}`}
              onClick={() => onChange((s) => ({ ...s, ownGraphics: (s.ownGraphics ?? []).filter((_, i) => i !== index) }))}
            />
          </div>
        ))}
        {draft && (
          <div role="listitem" className="flex items-center gap-1">
            {field("New own graphic: for", draft.kind, "For: verdict", 40, (kind) => fill({ kind }))}
            {field("New own graphic: graphic", draft.graphic, "Graphic: my-stamp", 80, (graphic) => fill({ graphic }))}
            <IconButton icon={Trash2} size="sm" label="Remove the new row" onClick={() => setDraft(undefined)} />
          </div>
        )}
      </div>
    </div>
  );
};

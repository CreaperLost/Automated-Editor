import React from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button, IconButton } from "../ui";
import type { Style, StyleGraphicKind } from "../../lib/types";
import { freeKindName, kindInPlaybook, linesOf, namesOf, withKind } from "../../lib/styleKinds";

const field = "ui-field w-full";
const area = "ui-field w-full h-16 resize-y";

/**
 * The style's motion rules and scene types (STY-2, KIT-13), edited by hand: until now only the
 * agent's tools reached them. Each field saves when it loses focus, so a name half typed is
 * never checked.
 */
export const StyleKindsEditor: React.FC<{ style: Style; onChange: (next: (style: Style) => Style) => void }> = ({ style, onChange }) => {
  const kinds = style.kinds ?? [];
  const setKind = (index: number, patch: Partial<StyleGraphicKind>) =>
    onChange((s) => withKind(s, index, { ...(s.kinds ?? [])[index], ...patch }));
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
          className={area}
        />
      </label>
      <div className="space-y-2" role="list" aria-label="Scene types">
        <div className="flex items-center">
          <span className="flex-1 text-label text-studio-400">Scene types: why a graphic is there, then how it looks</span>
          <Button
            size="sm"
            variant="ghost"
            icon={Plus}
            disabled={kinds.length >= 24}
            onClick={() => onChange((s) => ({ ...s, kinds: [...(s.kinds ?? []), { name: freeKindName(s.kinds ?? []), trigger: "" }] }))}
          >
            Add
          </Button>
        </div>
        {kinds.length === 0 && <p className="text-meta text-studio-500">None: the agent picks from every template.</p>}
        {kinds.map((kind, index) => {
          const used = kindInPlaybook(style, kind.name);
          // Remounted when the saved kind changes, so the fields show what was saved.
          const key = `${index}-${JSON.stringify(kind)}`;
          const text = (label: string, value: string | undefined, save: (v: string) => void, placeholder: string) => (
            <input
              aria-label={`${kind.name}: ${label}`}
              placeholder={placeholder}
              defaultValue={value ?? ""}
              maxLength={240}
              onBlur={(e) => e.target.value.trim() !== (value ?? "") && save(e.target.value.trim())}
              className={field}
            />
          );
          return (
            <div key={key} role="listitem" className="space-y-1 rounded-control border border-studio-800 bg-studio-850 p-2">
              <div className="flex items-center gap-1">
                <input
                  aria-label="Scene type name"
                  defaultValue={kind.name}
                  maxLength={40}
                  onBlur={(e) => {
                    const name = e.target.value.trim();
                    if (!name || kinds.some((k, i) => i !== index && k.name === name)) e.target.value = kind.name;
                    else if (name !== kind.name) setKind(index, { name });
                  }}
                  className={`${field} font-semibold`}
                />
                <IconButton
                  icon={Trash2}
                  size="sm"
                  label={used ? `${kind.name} is in the style's playbook: it stays` : `Remove ${kind.name}`}
                  disabled={used}
                  onClick={() => onChange((s) => ({ ...s, kinds: (s.kinds ?? []).filter((_, i) => i !== index) }))}
                />
              </div>
              {text("job", kind.job, (job) => setKind(index, { job }), "Job for the viewer: pin a number")}
              {text("trigger", kind.trigger, (trigger) => setKind(index, { trigger }), "Called for by: a number the speaker gives")}
              {text("timing", kind.timing, (timing) => setKind(index, { timing }), "Timing: on the number, 3 s")}
              {text("look", kind.look, (look) => setKind(index, { look }), "Look: one big number, small label")}
              <textarea
                aria-label={`${kind.name}: examples, one a line`}
                defaultValue={(kind.examples ?? []).join("\n")}
                placeholder={"Up to 3 examples, one a line\n1:02 the 40% pin"}
                onBlur={(e) => {
                  const examples = linesOf(e.target.value).slice(0, 3);
                  if (examples.join("\n") !== (kind.examples ?? []).join("\n")) setKind(index, { examples });
                }}
                className={area}
              />
              <input
                aria-label={`${kind.name}: graphics`}
                placeholder="Graphics, the usual first: key-point, hub"
                defaultValue={(kind.graphics ?? []).join(", ")}
                onBlur={(e) => {
                  const graphics = namesOf(e.target.value).slice(0, 8);
                  if (graphics.join(",") !== (kind.graphics ?? []).join(",")) setKind(index, { graphics });
                }}
                className={field}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
};

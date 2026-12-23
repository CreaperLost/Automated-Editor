import React from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button, IconButton } from "../ui";
import type { GraphicKind } from "../../lib/types";
import { freeKindName, kindInPlaybook, linesOf, namesOf, withKind, type KindsOf } from "../../lib/graphicKinds";

const field = "ui-field w-full";
const area = "ui-field w-full h-16 resize-y";

/**
 * Which graphics a preset uses and when (KIT-15), edited by hand. Each field saves into the page
 * when it loses focus, so a name half typed is never checked.
 */
export const GraphicKindsEditor: React.FC<{ of: KindsOf; onChange: (next: (of: KindsOf) => KindsOf) => void }> = ({ of, onChange }) => {
  const kinds = of.kinds ?? [];
  const setKind = (index: number, patch: Partial<GraphicKind>) =>
    onChange((s) => withKind(s, index, { ...(s.kinds ?? [])[index], ...patch }));
  return (
      <div className="space-y-2" role="list" aria-label="Graphics it uses">
        <div className="flex items-center">
          <span className="flex-1 text-label text-studio-400">Graphics: what calls for each one</span>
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
        {kinds.length === 0 && <p className="text-meta text-studio-500">None: your agent picks from every graphic.</p>}
        {kinds.map((kind, index) => {
          const used = kindInPlaybook(of, kind.name);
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
                  aria-label="Kind of graphic"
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
                  label={used ? `${kind.name} is in the video it was copied from: it stays` : `Remove ${kind.name}`}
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
  );
};

import React, { useEffect, useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import { api } from "../../lib/ipc";
import type { VoiceChoice } from "../../lib/types";
import { Button, List, Row, cn, useListKeysFor } from "../ui";

/** The voices to pick from, asked for once per page. */
export function useVoiceChoices(onError: (message: string) => void): VoiceChoice[] | undefined {
  const [choices, setChoices] = useState<VoiceChoice[]>();
  useEffect(() => {
    let active = true;
    api
      .characterVoices()
      .then((got) => active && setChoices(got))
      .catch((err) => active && onError(String(err)));
    return () => {
      active = false;
    };
  }, [onError]);
  return choices;
}

/** What a group's heading says under its provider. */
const GROUP_NOTE: Record<string, string> = {
  "Free draft": "draft only",
};

/** The voices whose id, name, provider or gender and accent hold `query`; all for "". */
export function filterVoices(choices: VoiceChoice[], query: string): VoiceChoice[] {
  const q = query.trim().toLowerCase();
  if (!q || choices.some((c) => c.id === q)) return choices;
  return choices.filter((c) => [c.id, c.name, c.provider, c.about].some((field) => field.toLowerCase().includes(q)));
}

/** A voice: type any voice id, or pick one from the list under the field. */
export const VoicePicker: React.FC<{
  value: string;
  onChange: (voice: string) => void;
  choices: VoiceChoice[] | undefined;
  placeholder?: string;
}> = ({ value, onChange, choices, placeholder }) => {
  const [open, setOpen] = useState(false);
  const shown = filterVoices(choices ?? [], value);
  const pick = (choice: VoiceChoice) => {
    onChange(choice.id);
    setOpen(false);
  };
  const keys = useListKeysFor(shown, { onSelect: pick, onPlay: pick });
  const current = choices?.find((c) => c.id === value.trim());
  const at = shown.findIndex((c) => c.id === value.trim());
  const { setCursor } = keys;
  // The list starts at the listed voice, else at its top (typing filters it).
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    if (at > 0) return setCursor(at);
    setCursor(0, false);
    box.current?.scrollTo({ top: 0 });
  }, [open, at, value]); // not setCursor: a new function on every render

  return (
    <div className="space-y-1.5">
      <div className="flex gap-1.5">
        <input
          aria-label="Voice"
          placeholder={placeholder}
          value={value}
          onChange={(e) => {
            onChange(e.target.value);
            setOpen(true);
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && open) {
              e.stopPropagation();
              setOpen(false);
            }
          }}
          className="ui-field min-w-0 flex-1"
        />
        <Button
          size="md"
          variant="secondary"
          aria-expanded={open}
          aria-label="Voices to pick from"
          disabled={!choices?.length}
          onClick={() => setOpen((was) => !was)}
          trailing={<ChevronDown className={cn("w-3.5 h-3.5 text-studio-500 transition-transform", open && "rotate-180")} />}
        >
          Voices
        </Button>
      </div>
      {current && !open && (
        <p className="text-meta text-studio-500">
          {current.name}: {current.provider}
          {current.about && `, ${current.about}`}
        </p>
      )}
      {open && (
        <div ref={box} className="max-h-64 overflow-y-auto rounded-panel border border-studio-800 bg-studio-950">
          {shown.length === 0 ? (
            <p className="px-3 py-2 text-meta text-studio-500">No voice in the list matches: it is kept as you typed it.</p>
          ) : (
            <List label="Voices" keys={keys} hint="Arrows move, Enter picks">
              {shown.map((choice, index) => {
                const heading = index === 0 || shown[index - 1].provider !== choice.provider;
                const note = GROUP_NOTE[choice.provider];
                return (
                  <React.Fragment key={choice.id}>
                    {heading && (
                      <li role="presentation" className="px-3 pt-2 pb-1 truncate text-meta font-semibold text-studio-400">
                        {choice.provider}
                        <span className="font-normal text-studio-500"> · {note ?? choice.model}</span>
                      </li>
                    )}
                    <Row
                      {...keys.rowProps(index)}
                      selected={choice.id === value.trim()}
                      onClick={() => pick(choice)}
                      value={choice.id}
                    >
                      {choice.name}
                      {choice.about && <span className="text-studio-500"> · {choice.about}</span>}
                    </Row>
                  </React.Fragment>
                );
              })}
            </List>
          )}
        </div>
      )}
    </div>
  );
};

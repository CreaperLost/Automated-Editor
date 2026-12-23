import React, { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../../lib/ipc";
import { errorMessage } from "../../lib/format";
import { Help } from "../ui";

/// The script the user records from (SCR-1), saved when they leave the field. Mounted once per
/// project: what is typed is only ever saved to the project it was typed in.
export const ScriptEditor: React.FC<{ projectHandle: string }> = ({ projectHandle }) => {
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const typed = useRef<string | null>(null);

  useEffect(() => {
    let gone = false;
    api.projectScript(projectHandle).then(
      (script) => !gone && setText(script),
      (e) => !gone && setError(errorMessage(e)),
    );
    return () => {
      gone = true;
    };
  }, [projectHandle]);

  const save = useCallback(() => {
    const script = typed.current;
    if (script === null) return;
    typed.current = null;
    api.projectScriptSave(projectHandle, script).then(
      () => setSaved(true),
      (e) => {
        // Kept as unsaved, unless something newer was typed meanwhile.
        typed.current ??= script;
        setError(errorMessage(e));
      },
    );
  }, [projectHandle]);
  // Leaving the tab without leaving the field first saves too.
  useEffect(() => save, [save]);

  return (
    <div className="flex flex-col h-full gap-2 p-3">
      {error && <p role="alert" className="text-label text-danger-fg">{error}</p>}
      <textarea
        aria-label="Your script"
        disabled={text === null}
        maxLength={60000}
        value={text ?? ""}
        placeholder="Paste the script you record from"
        onChange={(e) => {
          typed.current = e.target.value;
          setText(e.target.value);
          setSaved(false);
          setError(null);
        }}
        onBlur={save}
        className="flex-1 min-h-40 w-full resize-none px-2 py-1.5 rounded-control bg-studio-850 border border-studio-700 text-label text-studio-100"
      />
      <div className="flex items-center gap-1 text-meta text-studio-400" role="status">
        {saved ? "Saved. Ask your agent to cut against your script." : "Headings and [notes in brackets] are not lines you say."}
        <Help>Paste it before you transcribe: names in it are then spelled your way. Your agent keeps the last good take of each line and tells you which lines you never said.</Help>
      </div>
    </div>
  );
};

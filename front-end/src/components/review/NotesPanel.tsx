import React, { useState } from "react";
import { Check, Circle, MessageSquare, MessageSquarePlus, Pencil, RotateCcw, Square, Trash2 } from "lucide-react";
import { useProjectStore } from "../../stores/projectStore";
import { useNotesStore } from "../../stores/notesStore";
import { seekPlayback } from "../../lib/playbackControl";
import { formatTime } from "../../lib/format";
import { placeOf } from "../../lib/shortNotes";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import type { NoteView } from "../../lib/types";
import { Badge, Button, EmptyState, Help, IconButton, List, Panel, Row, RowTime, Segmented, TopBar, useListKeysFor } from "../ui";
import { ScriptEditor } from "./ScriptEditor";

type Shown = "open" | "done" | "script";

/** By their place in the video now, the cut ones last. */
const byTime = (a: NoteView, b: NoteView) => (a.editedUs ?? Infinity) - (b.editedUs ?? Infinity) || 0;

/// Notes (NOTE-1): what the user wants changed, each at its moment. The agent reads the open ones
/// and closes each with a line on what it did; the user can tick one off or open it again.
export const NotesPanel: React.FC = () => {
  const project = useProjectStore((s) => s.openedProject);
  const notes = useNotesStore((s) => s.notes);
  const error = useNotesStore((s) => s.error);
  const { start, edit, close, remove } = useNotesStore.getState();
  const [shown, setShown] = useState<Shown>("open");
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);

  // On a short, a note that plays in it has its time there; the others are the video's.
  const inShort = !!project?.shortView;
  const placed = inShort ? notes.map((n) => ({ ...n, inVideo: n.editedUs, editedUs: placeOf(project, n) })) : notes.map((n) => ({ ...n, inVideo: n.editedUs }));
  const items = placed.filter((n) => !n.closed === (shown !== "done")).sort(byTime);
  const show = (note: NoteView & { inVideo: number | null }) => {
    if (note.editedUs === null) {
      if (note.inVideo === null) return;
      // Not in this short: the video at that moment, in Edit.
      useWorkspaceStore.getState().setWorkspace("edit");
      seekPlayback(note.inVideo);
      useProjectStore.getState().revealPlayhead();
      return;
    }
    seekPlayback(note.editedUs);
    useProjectStore.getState().revealPlayhead();
  };
  const toggle = (note: NoteView) => void close(note.id, !note.closed);
  const keys = useListKeysFor(items, { onMove: show, onPlay: show, onSelect: toggle });

  if (!project) return <EmptyState>Open a project to write notes for the agent.</EmptyState>;

  const saveEdit = () => {
    if (!editing?.text.trim()) return;
    void edit(editing.id, editing.text);
    setEditing(null);
  };
  const open = notes.filter((n) => !n.closed).length;

  return (
    <Panel
      top={
        <TopBar
          title="Notes"
          icon={MessageSquare}
          actions={
            <Button size="sm" variant="secondary" icon={MessageSquarePlus} title="A note at the playhead" onClick={() => void start()}>
              Add note
            </Button>
          }
        >
          <Segmented
            size="sm"
            label="Notes to show"
            value={shown}
            onChange={setShown}
            options={[
              { value: "open", label: `Open ${open}` },
              { value: "done", label: `Done ${notes.length - open}` },
              { value: "script", label: "Script" },
            ]}
          />
        </TopBar>
      }
    >
      {error && <p role="alert" className="px-3 py-2 text-label text-danger-fg">{error}</p>}
      {shown === "script" ? (
        <ScriptEditor key={project.projectHandle} projectHandle={project.projectHandle} />
      ) : items.length === 0 ? (
        <EmptyState>
          {shown === "open" ? "No open notes." : "No notes are done yet."}
          <Help>Pause where something is wrong and add a note, with a circle on the picture if it helps. Or say it while you record: “Editor, zoom in here”. Then ask your agent to go through your notes.</Help>
        </EmptyState>
      ) : (
        <List label={shown === "open" ? "Open notes" : "Done notes"} keys={keys} hint="Up and down move, Space ticks a note off or opens it again">
          {items.map((note, i) => {
            const cut = note.editedUs === null && note.inVideo === null;
            const elsewhere = !cut && note.editedUs === null;
            const Shape = note.mark?.shape === "box" ? Square : Circle;
            return (
              <Row
                key={note.id}
                {...(editing?.id === note.id ? {} : keys.rowProps(i))}
                dim={cut}
                onClick={() => editing?.id !== note.id && show(note)}
                className="py-1.5"
                title={cut ? "This moment was cut from the video" : elsewhere ? `In the video at ${formatTime(note.inVideo!)}: click to go there in Edit` : undefined}
                lead={cut || elsewhere ? <span className="w-14 shrink-0"><Badge>{cut ? "cut" : "video"}</Badge></span> : <RowTime>{formatTime(note.editedUs!)}</RowTime>}
                actions={
                  editing?.id === note.id ? undefined : (
                    // Pressing a button is not picking the row.
                    <div className="flex items-center gap-0.5" onClick={(e) => e.stopPropagation()} onPointerDown={(e) => e.stopPropagation()}>
                      <IconButton icon={note.closed ? RotateCcw : Check} size="sm" label={note.closed ? "Open it again" : "Mark done"} onClick={() => toggle(note)} />
                      {!note.closed && <IconButton icon={Pencil} size="sm" label="Edit" onClick={() => setEditing({ id: note.id, text: note.text })} />}
                      <IconButton icon={Trash2} size="sm" label="Delete" onClick={() => void remove(note.id)} />
                    </div>
                  )
                }
              >
                {editing?.id === note.id ? (
                  <textarea
                    autoFocus
                    rows={2}
                    maxLength={1000}
                    aria-label="Edit the note"
                    value={editing.text}
                    onChange={(e) => setEditing({ id: note.id, text: e.target.value })}
                    onBlur={() => (editing.text.trim() && editing.text !== note.text ? saveEdit() : setEditing(null))}
                    onKeyDown={(e) => {
                      if (e.key === "Escape") {
                        e.stopPropagation();
                        setEditing(null);
                      } else if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                        e.preventDefault();
                        saveEdit();
                      }
                    }}
                    className="block w-full resize-none px-2 py-1 rounded-control bg-studio-850 border border-studio-700 text-label text-studio-100"
                  />
                ) : (
                  <>
                    <p className="whitespace-pre-wrap break-words">
                      {note.mark && <Shape className="inline w-3 h-3 mr-1 -mt-0.5 text-suggest-fg" aria-label={`With a ${note.mark.shape} on the picture`} />}
                      {note.text}
                    </p>
                    {note.spoken && (
                      <p className="text-meta text-studio-400">
                        {note.heard ? "You said this while recording. The words are still in the video." : "You said this while recording. The words are cut."}
                      </p>
                    )}
                    {note.closed && (
                      <p className="whitespace-normal break-words text-meta text-studio-400">
                        {note.closed.by ?? "You"}: {note.closed.did ?? "marked done"}
                      </p>
                    )}
                  </>
                )}
              </Row>
            );
          })}
        </List>
      )}
    </Panel>
  );
};

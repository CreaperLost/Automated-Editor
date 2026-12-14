import React, { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, ImagePlus, Plus, Trash2, UserRound, X } from "lucide-react";
import { api } from "../../lib/ipc";
import type { CharacterView, LookPicture, VoiceChoice } from "../../lib/types";
import { Button, DialogBackdrop, Field, IconButton } from "../ui";
import { VoicePicker, useVoiceChoices } from "./VoicePicker";

/** A character has this many look pictures at most (`character_library`). */
const MAX_LOOKS = 12;

/// Characters, a page of Settings (GEN-2): the series' cast your agent casts from in the
/// Faceless tab. Each has a name, a voice, a note and look pictures. Shot settings per maker
/// stay your agent's; the page only counts them.
export const CharactersPage: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const [characters, setCharacters] = useState<CharacterView[]>();
  const [open, setOpen] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const voices = useVoiceChoices(onError);

  const reload = useCallback(
    () =>
      api
        .charactersList()
        .then(setCharacters)
        .catch((err) => onError(String(err))),
    [onError],
  );
  useEffect(() => {
    void reload();
  }, [reload]);

  const character = open ? characters?.find((c) => c.id === open) : undefined;
  if (open && character) {
    return <CharacterPage key={character.id} character={character} voices={voices} onBack={() => setOpen(null)} onChanged={reload} onError={onError} />;
  }

  return (
    <div className="space-y-4 text-label">
      <p className="text-studio-400">
        The cast of your stories. In the Faceless tab your agent casts a story&apos;s speakers from here: each line is read
        in its character&apos;s voice, and its look pictures guide the shots.
      </p>
      <div className="flex justify-end">
        <Button size="sm" variant="primary" icon={Plus} onClick={() => setCreating(true)} disabled={!characters}>
          New character
        </Button>
      </div>
      {characters && characters.length === 0 && (
        <p className="text-studio-500">No characters yet. Make one here, or ask your agent to.</p>
      )}
      {characters && characters.length > 0 && (
        <ul aria-label="Your characters" className="divide-y divide-studio-800/60 rounded-control border border-studio-800">
          {characters.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => setOpen(c.id)}
                className="w-full flex items-center gap-3 px-3 py-2 text-left hover:bg-studio-850 focus-visible:bg-studio-850 outline-hidden"
              >
                <Thumb src={c.picture} />
                <span className="min-w-0 flex-1">
                  <span className="block font-medium text-studio-100 truncate">{c.name}</span>
                  <span className="block text-meta text-studio-400">{c.voice ? `Voice: ${c.voice}` : "No voice yet"}</span>
                  {c.note && <span className="block text-meta text-studio-500 line-clamp-1">{c.note}</span>}
                </span>
                <span className="shrink-0 text-meta text-studio-500">
                  {c.looks.length === 1 ? "1 picture" : `${c.looks.length} pictures`}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {creating &&
        createPortal(
          <NewCharacterDialog
            voices={voices}
            onClose={() => setCreating(false)}
            onSaved={(made) => {
              setCreating(false);
              void reload().then(() => setOpen(made.id));
            }}
            onError={onError}
          />,
          document.body,
        )}
    </div>
  );
};

const Thumb: React.FC<{ src: string | null }> = ({ src }) => (
  <span className="shrink-0 w-12 h-12 rounded-sm border border-studio-800 bg-studio-950 overflow-hidden flex items-center justify-center">
    {src ? (
      <img src={src} alt="" className="w-full h-full object-cover" draggable={false} />
    ) : (
      <UserRound className="w-5 h-5 text-studio-600" aria-hidden />
    )}
  </span>
);

/** A character's voice is read by the channel's speech model. */
const VOICE_HINT = "Pick a voice of your channel's speech model, or type any voice id.";

/** A character's page: name, voice, note, look pictures; Remove with a second click. */
const CharacterPage: React.FC<{
  character: CharacterView;
  voices: VoiceChoice[] | undefined;
  onBack: () => void;
  onChanged: () => Promise<void>;
  onError: (message: string) => void;
}> = ({ character, voices, onBack, onChanged, onError }) => {
  const [name, setName] = useState(character.name);
  const [voice, setVoice] = useState(character.voice);
  const [note, setNote] = useState(character.note);
  const [pictures, setPictures] = useState<LookPicture[]>();
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState(false);
  const looksKey = character.looks.join("/");

  useEffect(() => {
    let active = true;
    api
      .characterPictures(character.id)
      .then((got) => active && setPictures(got))
      .catch((err) => active && onError(String(err)));
    return () => {
      active = false;
    };
  }, [character.id, looksKey, onError]);

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await work();
      await onChanged();
    } catch (err) {
      onError(String(err));
    } finally {
      setBusy(false);
    }
  };
  const changed = name.trim() !== character.name || voice.trim() !== character.voice || note.trim() !== character.note;
  const save = () => {
    if (!changed || !name.trim()) return;
    void run(() => api.characterSave(character.id, name.trim(), voice.trim(), note.trim()));
  };
  const addPictures = () =>
    void run(async () => {
      const paths = await api.pickLookPictures();
      if (paths?.length) await api.characterLooksAdd(character.id, paths);
    });
  const makers = character.makers;

  return (
    <div className="space-y-4 text-label" role="region" aria-label={`${character.name} character`}>
      <div className="flex items-center gap-2">
        <IconButton icon={ArrowLeft} size="sm" label="All characters" onClick={onBack} />
        <h3 className="flex-1 min-w-0 text-body font-semibold text-studio-100 truncate">{character.name}</h3>
        {removing ? (
          <Button
            size="sm"
            variant="danger"
            icon={Trash2}
            onClick={() =>
              void run(async () => {
                await api.characterRemove(character.id);
                onBack();
              })
            }
            onBlur={() => setRemoving(false)}
            autoFocus
          >
            Remove it
          </Button>
        ) : (
          <IconButton icon={Trash2} size="sm" label="Remove this character" onClick={() => setRemoving(true)} />
        )}
      </div>

      <form
        aria-label="Name, voice and note"
        className="space-y-2"
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <Field label="Name">
          <input aria-label="Name" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} className="ui-field w-full" />
        </Field>
        <Field label="Voice" hint={VOICE_HINT} top>
          <VoicePicker value={voice} onChange={setVoice} choices={voices} />
        </Field>
        <Field label="Note">
          <input
            aria-label="Note"
            placeholder="Who it is, in a line"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            className="ui-field w-full"
          />
        </Field>
        <div className="flex justify-end gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={!changed || busy}
            onClick={() => {
              setName(character.name);
              setVoice(character.voice);
              setNote(character.note);
            }}
          >
            Take back
          </Button>
          <Button type="submit" size="sm" variant="primary" disabled={!changed || !name.trim() || busy}>
            Save
          </Button>
        </div>
      </form>

      <section className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <h4 className="text-label font-semibold text-studio-300">
            Look pictures ({character.looks.length} of {MAX_LOOKS})
          </h4>
          <Button size="sm" icon={ImagePlus} disabled={busy || character.looks.length >= MAX_LOOKS} onClick={addPictures}>
            Add pictures…
          </Button>
        </div>
        {character.looks.length === 0 ? (
          <p className="text-meta text-studio-500">No pictures yet: PNG, JPEG, WebP or SVG, up to 25 MB each.</p>
        ) : (
          <ul aria-label="Look pictures" className="grid grid-cols-3 sm:grid-cols-4 gap-2">
            {character.looks.map((file) => {
              const src = pictures?.find((p) => p.file === file)?.src;
              return (
                <li key={file} className="relative aspect-square rounded-sm border border-studio-800 bg-studio-950 overflow-hidden">
                  {src && <img src={src} alt={file} title={file} className="w-full h-full object-contain" draggable={false} />}
                  <IconButton
                    icon={X}
                    size="sm"
                    label={`Remove ${file}`}
                    disabled={busy}
                    onClick={() => void run(() => api.characterLookRemove(character.id, file))}
                    className="absolute top-1 right-1 bg-studio-900/80"
                  />
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <p className="text-meta text-studio-500">
        {makers.length === 0
          ? "No shot settings yet: your agent adds them per shot maker."
          : `Shot settings from your agent: ${makers.join(", ")}.`}
      </p>
    </div>
  );
};

/** A new character: its name, voice and note; pictures come on its page. */
const NewCharacterDialog: React.FC<{
  voices: VoiceChoice[] | undefined;
  onClose: () => void;
  onSaved: (made: CharacterView) => void;
  onError: (message: string) => void;
}> = ({ voices, onClose, onSaved, onError }) => {
  const [name, setName] = useState("");
  const [voice, setVoice] = useState("");
  const [note, setNote] = useState("");
  const trimmed = name.trim();
  const save = () => {
    if (!trimmed) return;
    void api
      .characterSave(null, trimmed, voice.trim(), note.trim())
      .then(onSaved)
      .catch((err) => onError(String(err)));
  };
  return (
    <DialogBackdrop onClose={onClose} selectable>
      <form
        role="dialog"
        aria-modal="true"
        aria-label="New character"
        className="w-full max-w-sm flex flex-col gap-3 rounded-panel border border-studio-700 bg-studio-900 shadow-dialog p-4"
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") onClose();
        }}
      >
        <h2 className="text-body font-semibold text-studio-100">New character</h2>
        <input
          autoFocus
          aria-label="Character name"
          placeholder="Name, e.g. Mara"
          maxLength={40}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className="ui-field"
        />
        <VoicePicker value={voice} onChange={setVoice} choices={voices} placeholder="Voice, e.g. will" />
        <input aria-label="Note" placeholder="Who it is, in a line" value={note} onChange={(e) => setNote(e.target.value)} className="ui-field" />
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!trimmed}>
            Make it
          </Button>
        </div>
      </form>
    </DialogBackdrop>
  );
};

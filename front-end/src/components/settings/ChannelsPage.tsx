import React, { useEffect, useState } from "react";
import { ArrowLeft, Check, Plus, Trash2, X } from "lucide-react";
import { api } from "../../lib/ipc";
import type { StudioChannel, PublishAccounts, WaitingName } from "../../lib/types";
import { CHANNEL_COLOURS, LANGUAGES, useChannels } from "../../stores/channelStore";
import { ChannelDot } from "../navigation/ChannelSwitcher";
import { Button, Field, IconButton, cn } from "../ui";
import { troubleOf } from "../../lib/places";

const blank = (preset: string): StudioChannel => ({
  id: "",
  name: "",
  topic: "",
  language: "en",
  colour: CHANNEL_COLOURS[2],
  preset,
  style: "",
  accounts: {},
  names: [],
});

const languageText = (id: StudioChannel["language"]) => LANGUAGES.find((l) => l.id === id)?.label ?? id;

/** What a new video of the channel gets, and where its ideas and uploads come from. */
interface Choices {
  presets: string[];
  styles: string[];
  profiles: { slug: string; title: string }[];
  accounts?: PublishAccounts;
}

function useChoices(onError: (message: string) => void): Choices | undefined {
  const [choices, setChoices] = useState<Choices>();
  useEffect(() => {
    let active = true;
    void Promise.all([
      api.presets(),
      api.styles(),
      api.ideasPage().catch(() => null),
      api.publishAccounts().catch(() => undefined),
    ])
      .then(([presets, styles, ideas, accounts]) => {
        if (!active) return;
        setChoices({
          // A faceless genre makes its own videos: a channel's videos start from the others.
          presets: presets.presets.filter((p) => !p.preset.faceless).map((p) => p.name),
          styles: styles.styles.map((s) => s.name),
          profiles: ideas?.profiles ?? [],
          accounts,
        });
      })
      .catch((err) => active && onError(String(err)));
    return () => {
      active = false;
    };
  }, [onError]);
  return choices;
}

/// Channels, a page of Settings (STU-9): each channel's name, topic, language and colour, and
/// what it points to: the preset and style a new video starts with, the research profile its
/// ideas come from and the YouTube account its uploads go to.
export const ChannelsPage: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const channels = useChannels((s) => s.channels);
  const load = useChannels((s) => s.load);
  const [open, setOpen] = useState<StudioChannel | null>(null);
  const choices = useChoices(onError);
  useEffect(() => void load(), [load]);

  if (open) {
    return <ChannelForm key={open.id || "new"} channel={open} choices={choices} onBack={() => setOpen(null)} onError={onError} />;
  }
  return (
    <div className="space-y-4 text-label">
      <p className="text-studio-400">
        Each channel has its own videos, ideas and uploads. Pick one at the top of the side bar: Home and Ideas show only
        its own, and a new video starts with its preset and style.
      </p>
      <div className="flex justify-end">
        <Button size="sm" variant="primary" icon={Plus} disabled={!choices} onClick={() => setOpen(blank(choices?.presets[0] ?? "Tutorial"))}>
          New channel
        </Button>
      </div>
      {channels && channels.length === 0 && <p className="text-studio-500">No channels. Every video is in one list.</p>}
      {channels && channels.length > 0 && (
        <ul aria-label="Your channels" className="divide-y divide-studio-800/60 rounded-control border border-studio-800">
          {channels.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => setOpen(c)}
                className="w-full flex items-center gap-3 px-3 py-2.5 text-left hover:bg-studio-850 focus-visible:bg-studio-850 outline-hidden"
              >
                <ChannelDot channel={c} className="h-4 w-4" />
                <span className="min-w-0 flex-1">
                  <span className="block font-medium text-studio-100 truncate">{c.name}</span>
                  <span className="block text-meta text-studio-400 truncate">
                    {[c.topic, languageText(c.language)].filter(Boolean).join(" · ")}
                  </span>
                </span>
                {(c.namesWaiting?.length ?? 0) > 0 && (
                  <span className="shrink-0 rounded-full bg-amber-500/15 px-2 py-0.5 text-meta text-amber-300">
                    {c.namesWaiting!.length === 1 ? "1 name to check" : `${c.namesWaiting!.length} names to check`}
                  </span>
                )}
                <span className="shrink-0 text-right text-meta text-studio-500">
                  <span className="block">{c.preset}</span>
                  <span className="block">{c.style || "its preset's style"}</span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};

const ChannelForm: React.FC<{
  channel: StudioChannel;
  choices: Choices | undefined;
  onBack: () => void;
  onError: (message: string) => void;
}> = ({ channel: opened, choices, onBack, onError }) => {
  const save = useChannels((s) => s.save);
  const remove = useChannels((s) => s.remove);
  const answerName = useChannels((s) => s.answerName);
  // Answering a waiting name saves at once: it moves the saved channel and the draft alike.
  const [channel, setChannel] = useState(opened);
  const [draft, setDraft] = useState(opened);
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState(false);
  const isNew = !channel.id;
  const set = (change: Partial<StudioChannel>) => setDraft((d) => ({ ...d, ...change }));
  const changed = JSON.stringify(draft) !== JSON.stringify(channel);
  const youtube = choices?.accounts?.channels.filter((c) => c.active) ?? [];
  // "Aero (needs reconnecting in Zernio)": the picked one may have been parked or disconnected since.
  const label = (id: string, name: string) => {
    const trouble = troubleOf(choices?.accounts?.channels.find((c) => c.id === id));
    return trouble ? `${name} (${trouble})` : name;
  };

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await work();
      onBack();
    } catch (err) {
      onError(String(err));
    } finally {
      setBusy(false);
    }
  };
  const answer = async (name: string, yes: boolean) => {
    try {
      const saved = (await answerName(channel.id, name, yes)).find((c) => c.id === channel.id);
      if (!saved) return;
      const lists = { namesWaiting: saved.namesWaiting, namesRefused: saved.namesRefused };
      setChannel((c) => ({ ...c, ...lists, names: saved.names }));
      setDraft((d) => {
        const names = d.names ?? [];
        return { ...d, ...lists, names: yes && !names.includes(name) ? [...names, name] : names };
      });
    } catch (err) {
      onError(String(err));
    }
  };
  const presets = choices?.presets ?? [draft.preset];
  const styles = choices?.styles ?? (draft.style ? [draft.style] : []);

  return (
    <div className="space-y-4 text-label" role="region" aria-label={isNew ? "New channel" : `${channel.name} channel`}>
      <div className="flex items-center gap-2">
        <IconButton icon={ArrowLeft} size="sm" label="All channels" onClick={onBack} />
        <ChannelDot channel={draft} className="h-3.5 w-3.5" />
        <h3 className="flex-1 min-w-0 text-body font-semibold text-studio-100 truncate">{isNew ? "New channel" : channel.name}</h3>
        {!isNew &&
          (removing ? (
            <Button size="sm" variant="danger" icon={Trash2} onClick={() => void run(() => remove(channel.id))} onBlur={() => setRemoving(false)} autoFocus>
              Remove it
            </Button>
          ) : (
            <IconButton icon={Trash2} size="sm" label="Remove this channel. Its videos stay, with no channel." onClick={() => setRemoving(true)} />
          ))}
      </div>

      <form
        aria-label="The channel"
        className="space-y-2.5"
        onSubmit={(event) => {
          event.preventDefault();
          if (changed && draft.name.trim()) void run(() => save(draft));
        }}
      >
        <Field label="Name">
          <input aria-label="Name" maxLength={40} value={draft.name} onChange={(e) => set({ name: e.target.value })} className="ui-field w-full" />
        </Field>
        <Field label="Topic" hint="Shown with the name everywhere, so two channels with nearly the same name are told apart.">
          <input aria-label="Topic" maxLength={80} placeholder="GTA 6 and myths" value={draft.topic} onChange={(e) => set({ topic: e.target.value })} className="ui-field w-full" />
        </Field>
        <Field label="Colour">
          <div role="radiogroup" aria-label="Colour" className="flex flex-wrap gap-1.5">
            {CHANNEL_COLOURS.map((colour) => (
              <button
                key={colour}
                type="button"
                role="radio"
                aria-checked={draft.colour === colour}
                aria-label={colour}
                onClick={() => set({ colour })}
                className={cn("h-7 w-7 rounded-full border-2 flex items-center justify-center", draft.colour === colour ? "border-studio-100" : "border-transparent")}
                style={{ background: colour }}
              >
                {draft.colour === colour && <Check className="h-4 w-4 text-white" aria-hidden />}
              </button>
            ))}
          </div>
        </Field>
        <Field label="Language" hint="What its videos speak: transcripts and the AI passes follow it.">
          <select aria-label="Language" className="ui-field w-full" value={draft.language} onChange={(e) => set({ language: e.target.value as StudioChannel["language"] })}>
            {LANGUAGES.map((l) => (
              <option key={l.id} value={l.id}>
                {l.label}
              </option>
            ))}
          </select>
        </Field>

        <NamesField
          names={draft.names ?? []}
          waiting={isNew ? [] : (channel.namesWaiting ?? [])}
          onChange={(names) => set({ names })}
          onAnswer={(name, yes) => void answer(name, yes)}
        />

        <h4 className="pt-2 text-label font-semibold text-studio-300">A new video of this channel</h4>
        <Field label="Preset" hint="How it is edited.">
          <select aria-label="Preset" className="ui-field w-full" value={draft.preset} onChange={(e) => set({ preset: e.target.value })}>
            {presets.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Style" hint="How it looks.">
          <select aria-label="Style" className="ui-field w-full" value={draft.style} onChange={(e) => set({ style: e.target.value })}>
            <option value="">The preset&apos;s own style</option>
            {styles.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Ideas from" hint="The channels it follows on the Ideas page.">
          <select aria-label="Ideas from" className="ui-field w-full" value={draft.profile ?? ""} onChange={(e) => set({ profile: e.target.value || undefined })}>
            <option value="">No research yet</option>
            {(choices?.profiles ?? []).map((p) => (
              <option key={p.slug} value={p.slug}>
                {p.title}
              </option>
            ))}
          </select>
        </Field>
        <Field
          label="YouTube"
          hint={
            choices?.accounts?.connected
              ? "Where its uploads go."
              : "Connect Zernio in Settings › Accounts to pick a YouTube channel. Until then uploads go to the one picked there."
          }
        >
          <select
            aria-label="YouTube"
            className="ui-field w-full"
            value={draft.accounts.youtube ?? ""}
            disabled={youtube.length === 0 && !draft.accounts.youtube}
            onChange={(e) => {
              const picked = youtube.find((c) => c.id === e.target.value);
              set({ accounts: { ...draft.accounts, youtube: picked?.id, youtubeName: picked?.name } });
            }}
          >
            <option value="">The one picked in Accounts</option>
            {draft.accounts.youtube && !youtube.some((c) => c.id === draft.accounts.youtube) && (
              <option value={draft.accounts.youtube}>{label(draft.accounts.youtube, draft.accounts.youtubeName ?? draft.accounts.youtube)}</option>
            )}
            {youtube.map((c) => (
              <option key={c.id} value={c.id}>
                {label(c.id, c.name)}
              </option>
            ))}
          </select>
        </Field>
        <div className="flex justify-end gap-2 pt-1">
          <Button size="sm" variant="ghost" disabled={!changed || busy} onClick={() => setDraft(channel)}>
            Take back
          </Button>
          <Button type="submit" size="sm" variant="primary" disabled={!changed || !draft.name.trim() || busy}>
            {isNew ? "Make the channel" : "Save"}
          </Button>
        </div>
      </form>
    </div>
  );
};

/** Most names a channel keeps (Scribe takes 100 hints a transcription). */
const MAX_NAMES = 100;

/// The channel's names list (NAM-1): names its videos keep saying, spelled the user's way, and
/// the names the app noticed in a fixed word, each waiting for a yes or a no.
const NamesField: React.FC<{
  names: string[];
  waiting: WaitingName[];
  onChange: (names: string[]) => void;
  onAnswer: (name: string, yes: boolean) => void;
}> = ({ names, waiting, onChange, onAnswer }) => {
  const [typed, setTyped] = useState("");
  const add = () => {
    const name = typed.trim().replace(/\s+/g, " ");
    if (!name) return;
    if (!names.some((n) => n.toLowerCase() === name.toLowerCase())) onChange([...names, name]);
    setTyped("");
  };
  return (
    <Field
      label="Names, spelled your way"
      hint="Captions, titles and descriptions of its videos spell these names this way. A name the app finds is added only when you say yes."
    >
      <div className="space-y-2">
        {waiting.length > 0 && (
          <ul aria-label="Names to check" className="space-y-1.5 rounded-control border border-amber-500/30 bg-amber-500/5 p-2">
            {waiting.map((w) => (
              <li key={w.name} className="flex flex-wrap items-center gap-2">
                <span className="min-w-0 flex-1">
                  <span className="font-medium text-studio-100">Add {w.name}?</span>{" "}
                  <span className="text-meta text-studio-400">
                    {w.heard ? `You fixed “${w.heard}” to it` : "You wrote it"}
                    {w.video ? ` in ${w.video}` : ""}.
                  </span>
                </span>
                <Button size="sm" variant="primary" onClick={() => onAnswer(w.name, true)}>
                  Add
                </Button>
                <Button size="sm" variant="ghost" onClick={() => onAnswer(w.name, false)}>
                  No
                </Button>
              </li>
            ))}
          </ul>
        )}
        {names.length > 0 ? (
          <ul aria-label="Names" className="flex flex-wrap gap-1.5">
            {names.map((name) => (
              <li key={name} className="flex items-center gap-1 rounded-full bg-studio-800 py-0.5 pl-2.5 pr-1 text-studio-100">
                {name}
                <IconButton icon={X} size="sm" label={`Take ${name} off the list`} onClick={() => onChange(names.filter((n) => n !== name))} />
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-meta text-studio-500">No names yet.</p>
        )}
        <div className="flex gap-2">
          <input
            aria-label="A name to add"
            maxLength={50}
            placeholder="Vice City"
            value={typed}
            disabled={names.length >= MAX_NAMES}
            onChange={(e) => setTyped(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                add();
              }
            }}
            className="ui-field min-w-0 flex-1"
          />
          <Button size="sm" icon={Plus} disabled={!typed.trim() || names.length >= MAX_NAMES} onClick={add}>
            Add
          </Button>
        </div>
      </div>
    </Field>
  );
};

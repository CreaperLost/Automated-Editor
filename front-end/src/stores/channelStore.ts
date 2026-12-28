import { create } from "zustand";
import { api } from "../lib/ipc";
import type { StudioChannel } from "../lib/types";

const PICKED_KEY = "aeroedits.channel";
/** What the switcher shows when no single channel is picked. */
export const ALL_CHANNELS = "all";

function loadPicked(): string {
  try {
    return window.localStorage.getItem(PICKED_KEY) || ALL_CHANNELS;
  } catch {
    return ALL_CHANNELS;
  }
}

interface ChannelStore {
  /** Null until read once. */
  channels: StudioChannel[] | null;
  /** The channel picked in the side bar, or `ALL_CHANNELS`. */
  picked: string;
  error?: string;
  load: () => Promise<void>;
  pick: (id: string) => void;
  save: (channel: StudioChannel) => Promise<StudioChannel[]>;
  remove: (id: string) => Promise<void>;
  /** Yes or no to a name waiting on channel `id`'s names list. */
  answerName: (id: string, name: string, yes: boolean) => Promise<StudioChannel[]>;
}

/** The channels (STU-9) and the one picked: Home, Ideas and a new video follow it. */
export const useChannels = create<ChannelStore>((set, get) => ({
  channels: null,
  picked: loadPicked(),
  load: async () => {
    try {
      const channels = await api.channelsList();
      // A picked channel that was removed falls back to all of them.
      const picked = channels.some((c) => c.id === get().picked) ? get().picked : ALL_CHANNELS;
      set({ channels, picked, error: undefined });
    } catch (err) {
      set({ error: String(err) });
    }
  },
  pick: (picked) => {
    try {
      window.localStorage.setItem(PICKED_KEY, picked);
    } catch {
      // Not remembering it is harmless.
    }
    set({ picked });
  },
  save: async (channel) => {
    const channels = await api.channelSave(channel);
    set({ channels });
    return channels;
  },
  answerName: async (id, name, yes) => {
    const channels = await api.channelNameAnswer(id, name, yes);
    set({ channels });
    return channels;
  },
  remove: async (id) => {
    const channels = await api.channelRemove(id);
    set({ channels, picked: get().picked === id ? ALL_CHANNELS : get().picked });
  },
}));

/** The picked channel, or undefined for all of them. */
export const usePickedChannel = () =>
  useChannels((s) => (s.picked === ALL_CHANNELS ? undefined : s.channels?.find((c) => c.id === s.picked)));

/** The picked channel's id now, for a handler (undefined for all). */
export const pickedChannelId = () => {
  const { picked, channels } = useChannels.getState();
  return picked !== ALL_CHANNELS && channels?.some((c) => c.id === picked) ? picked : undefined;
};

export const CHANNEL_COLOURS = ["#e0533d", "#3d8be0", "#43b06b", "#d6a12b", "#9b5de5", "#e05497", "#2bb3c0", "#8a8f98"];

export const LANGUAGES: { id: StudioChannel["language"]; label: string }[] = [
  { id: "el", label: "Greek" },
  { id: "en", label: "English" },
  { id: "auto", label: "Found from the speech" },
];

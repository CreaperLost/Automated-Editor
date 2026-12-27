import React, { useEffect } from "react";
import { ChevronsUpDown, Layers, Pencil } from "lucide-react";
import type { StudioChannel } from "../../lib/types";
import { ALL_CHANNELS, useChannels, usePickedChannel } from "../../stores/channelStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { Menu, cn, type MenuEntry } from "../ui";

/** A channel's colour as a dot; all channels as two halves. */
export const ChannelDot: React.FC<{ channel?: Pick<StudioChannel, "colour">; className?: string }> = ({ channel, className }) => (
  <span
    aria-hidden
    className={cn("inline-block shrink-0 rounded-full", className ?? "h-2.5 w-2.5")}
    style={{ background: channel ? channel.colour : "conic-gradient(#e0533d 0 50%, #3d8be0 0 100%)" }}
  />
);

/** "The Aero · GTA 6 and myths": the two names are nearly the same, so the topic goes with it. */
export const channelLabel = (channel: StudioChannel) => (channel.topic ? `${channel.name} · ${channel.topic}` : channel.name);

/** The entries of a channel menu: all channels, each one, and editing them. */
export function channelEntries(channels: StudioChannel[], picked: string, pick: (id: string) => void, edit: () => void): MenuEntry[] {
  return [
    { label: "All channels", hint: "Home shows every video", checked: picked === ALL_CHANNELS, onSelect: () => pick(ALL_CHANNELS) },
    ...channels.map((c): MenuEntry => ({ label: channelLabel(c), checked: picked === c.id, onSelect: () => pick(c.id) })),
    { kind: "separator" },
    { label: "Edit channels…", icon: Pencil, onSelect: edit },
  ];
}

/**
 * The channel switcher (STU-9), at the top of the side bar: Home, Ideas and a new video follow
 * the channel picked here.
 */
export const ChannelSwitcher: React.FC<{ narrow: boolean }> = ({ narrow }) => {
  const channels = useChannels((s) => s.channels);
  const picked = useChannels((s) => s.picked);
  const load = useChannels((s) => s.load);
  const pick = useChannels((s) => s.pick);
  const channel = usePickedChannel();
  const openSettings = useSettingsWindow((s) => s.openSettings);
  useEffect(() => void load(), [load]);

  const name = channel?.name ?? "All channels";
  const detail = channel ? channel.topic : `${channels?.length ?? 0} channels`;
  return (
    <Menu
      label="Channels"
      width={260}
      entries={channelEntries(channels ?? [], picked, pick, () => openSettings("channels"))}
      trigger={({ open, toggle, ref }) => (
        <button
          ref={ref}
          type="button"
          aria-haspopup="menu"
          aria-expanded={open}
          aria-label={`Channel: ${channel ? channelLabel(channel) : "all channels"}`}
          title={`Channel: ${channel ? channelLabel(channel) : "all channels"}. Click to switch.`}
          onClick={toggle}
          className={cn(
            "mb-3 flex items-center gap-2.5 rounded-control border border-studio-800 bg-studio-950/50 text-left transition-colors hover:border-studio-700 hover:bg-studio-850",
            narrow ? "h-10 w-10 justify-center" : "w-full px-2.5 py-2",
          )}
        >
          {channel ? <ChannelDot channel={channel} className="h-3 w-3" /> : <Layers className="h-4 w-4 shrink-0 text-studio-400" aria-hidden />}
          {!narrow && (
            <>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-label font-semibold text-studio-100">{name}</span>
                <span className="block truncate text-meta text-studio-400">{detail}</span>
              </span>
              <ChevronsUpDown className="h-4 w-4 shrink-0 text-studio-500" aria-hidden />
            </>
          )}
        </button>
      )}
    />
  );
};

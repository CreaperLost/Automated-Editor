import React from "react";
import type { PublishAccounts, PublishPackageView } from "../../lib/types";
import { cn } from "../ui";

export const channelOf = (accounts: PublishAccounts | null) => accounts?.channels.find((c) => c.id === accounts.channel);

const clock = (us: number) => {
  const s = Math.round(us / 1e6);
  const h = Math.floor(s / 3600);
  const mm = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(mm).padStart(2, "0")}:${ss}` : `${mm}:${ss}`;
};

/** The channel's picture, or its first letter. */
export const ChannelPicture: React.FC<{ name: string; picture?: string; className?: string }> = ({ name, picture, className }) =>
  picture ? (
    <img src={picture} alt="" referrerPolicy="no-referrer" className={cn("shrink-0 rounded-full object-cover", className)} />
  ) : (
    <span aria-hidden className={cn("shrink-0 rounded-full bg-studio-700 inline-flex items-center justify-center text-label font-semibold text-studio-100", className)}>
      {name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );

/** "Set by your agent" beside a field, until the user changes it. */
export const AgentMark: React.FC<{ view: PublishPackageView; field: string }> = ({ view, field }) =>
  view.package.agentSet?.includes(field) ? (
    <span className="rounded-sm bg-accent/15 px-1.5 py-px text-meta text-accent-fg" title="Your agent wrote this. Change it and the mark goes.">
      Set by your agent
    </span>
  ) : null;

/** The video as a list on YouTube shows it: thumbnail with its length, title and channel. */
export const AsOnYouTube: React.FC<{
  view: PublishPackageView;
  accounts: PublishAccounts | null;
  durationUs?: number;
  tall?: boolean;
}> = ({ view, accounts, durationUs, tall = false }) => {
  const channel = channelOf(accounts);
  return (
    <div className="space-y-2">
      <div className={cn("relative overflow-hidden rounded-panel bg-studio-950 border border-studio-800 flex items-center justify-center", tall ? "aspect-9/16 max-w-40" : "aspect-video")}>
        {view.thumbnailData ? (
          <img src={view.thumbnailData} alt="The thumbnail" className="h-full w-full object-cover" />
        ) : (
          <span className="px-3 text-center text-meta text-studio-400">No thumbnail: YouTube picks a frame</span>
        )}
        {!!durationUs && <span className="absolute bottom-1.5 right-1.5 rounded-sm bg-black/80 px-1 text-meta font-medium tabular-nums text-white">{clock(durationUs)}</span>}
      </div>
      <div className="flex gap-2.5">
        <ChannelPicture name={channel?.name ?? "?"} picture={channel?.picture} className="h-9 w-9" />
        <div className="min-w-0">
          <p className="line-clamp-2 text-body font-medium text-studio-100">{view.package.title.trim() || "No title yet"}</p>
          <p className="truncate text-meta text-studio-400">{channel?.name ?? (accounts ? "No channel connected" : "Reading the channel…")}</p>
        </div>
      </div>
    </div>
  );
};

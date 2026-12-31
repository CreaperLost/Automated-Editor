import React from "react";
import { Settings } from "lucide-react";
import { shownSections, type Section } from "../../lib/sections";
import { useAgentStore } from "../../stores/agentStore";
import { useSection } from "../../stores/sectionStore";
import { useSettingsWindow } from "../../stores/settingsWindowStore";
import { cn } from "../ui";
import { ChannelSwitcher } from "./ChannelSwitcher";

/** What each entry looks like, wide (icon and name) or narrow (icon, the name as its tooltip). */
const entry = (narrow: boolean, on: boolean) =>
  cn(
    "relative flex h-10 items-center gap-3 rounded-control text-body transition-colors max-sm:w-12 max-sm:justify-center",
    narrow ? "sm:w-10 sm:justify-center" : "sm:px-3",
    on ? "bg-accent/15 font-medium text-accent-fg" : "text-studio-300 hover:bg-studio-850 hover:text-studio-100",
  );

/**
 * The sections, the agent and Settings (STU-2). Narrow in Edit, which needs the room; along the
 * bottom of a phone-sized window. It lies over the window's left edge, so going from Edit to
 * another section never moves the editor underneath.
 */
export const SideBar: React.FC<{ narrow: boolean; children?: React.ReactNode }> = ({ narrow, children }) => {
  const section = useSection((s) => s.section);
  const go = useSection((s) => s.go);
  // A number, not a list: a new empty list each time would make React draw this again forever.
  const agents = useAgentStore((s) => s.status?.connected.length ?? 0);
  const openSettings = useSettingsWindow((s) => s.openSettings);
  const name = (label: string) => <span className={cn("max-sm:sr-only", narrow && "sm:sr-only")}>{label}</span>;
  const agentText = agents > 0 ? "Your agent is connected" : "No agent connected";

  return (
    <nav
      aria-label="Sections"
      className={cn(
        "z-50 flex shrink-0 select-none border-studio-800 bg-studio-900",
        "max-sm:h-13 max-sm:items-center max-sm:justify-around max-sm:border-t",
        "sm:absolute sm:inset-y-0 sm:left-0 sm:flex-col sm:border-r sm:py-3",
        narrow ? "sm:w-14 sm:items-center sm:px-2" : "sm:w-56 sm:px-3",
      )}
    >
      <div className={cn("hidden items-center gap-2.5 pb-4 sm:flex", narrow ? "justify-center" : "px-2")}>
        <img src="/aeroedits-icon.svg" alt="" className="h-7 w-7" draggable={false} />
        {!narrow && <span className="font-display text-title text-studio-100">Aero Studio</span>}
      </div>
      <div className={cn("hidden sm:block", narrow ? "self-center" : "w-full")}>
        <ChannelSwitcher narrow={narrow} />
      </div>
      <ul className={cn("flex gap-1 sm:flex-col", narrow && "sm:items-center")}>
        {shownSections().map(({ id, label, icon: Icon, title }) => (
          <li key={id}>
            <button
              type="button"
              aria-current={section === id ? "page" : undefined}
              title={narrow ? `${label}: ${title}` : title}
              onClick={() => go(id as Section)}
              className={cn(entry(narrow, section === id), !narrow && "sm:w-full")}
            >
              {section === id && <span className="absolute inset-y-2 left-0 hidden w-0.5 rounded-full bg-accent-hover sm:block" aria-hidden />}
              <Icon className="h-5 w-5 shrink-0" aria-hidden />
              {name(label)}
            </button>
          </li>
        ))}
      </ul>
      <div className={cn("flex gap-1 sm:mt-auto sm:flex-col", narrow && "sm:items-center")}>
        {children}
        <button type="button" title={`${agentText}. Click for how to connect one.`} onClick={() => openSettings("agents")} className={cn(entry(narrow, false), "text-label! max-sm:hidden")}>
          <span className="flex h-5 w-5 shrink-0 items-center justify-center" aria-hidden>
            <span className={cn("h-2 w-2 rounded-full", agents > 0 ? "bg-success" : "bg-studio-600")} />
          </span>
          {name(agentText)}
        </button>
        <button type="button" title="Settings" onClick={() => openSettings("general")} className={entry(narrow, false)}>
          <Settings className="h-5 w-5 shrink-0" aria-hidden />
          {name("Settings")}
        </button>
      </div>
    </nav>
  );
};

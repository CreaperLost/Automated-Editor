import React, { Suspense, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { Bot, Keyboard, Layers, Tv, Lightbulb, Palette, SlidersHorizontal, Upload, UsersRound, X, type LucideIcon } from "lucide-react";
import { DialogBackdrop, IconButton, Switch, cn, groupKey } from "../ui";
import { SETTINGS_PAGES, useSettingsWindow, type SettingsPage } from "../../stores/settingsWindowStore";
import { useUiMode } from "../../stores/uiModeStore";

// Each page loads when first opened.
const AccountsPage = React.lazy(() => import("./AccountsDialog").then((m) => ({ default: m.AccountsPage })));
const AgentsPage = React.lazy(() => import("./AgentsDialog").then((m) => ({ default: m.AgentsPage })));
const HotkeysPage = React.lazy(() => import("./HotkeysDialog").then((m) => ({ default: m.HotkeysPage })));
const PresetsPage = React.lazy(() => import("./PresetsPage").then((m) => ({ default: m.PresetsPage })));
const StylesPage = React.lazy(() => import("./StylesPage").then((m) => ({ default: m.StylesPage })));
const SuggestionsPage = React.lazy(() => import("./SuggestionsPage").then((m) => ({ default: m.SuggestionsPage })));
const ChannelsPage = React.lazy(() => import("./ChannelsPage").then((m) => ({ default: m.ChannelsPage })));
const CharactersPage = React.lazy(() => import("./CharactersPage").then((m) => ({ default: m.CharactersPage })));

const PAGES: Record<SettingsPage, { label: string; icon: LucideIcon }> = {
  general: { label: "General", icon: SlidersHorizontal },
  channels: { label: "Channels", icon: Tv },
  accounts: { label: "Accounts", icon: Upload },
  agents: { label: "AI agents", icon: Bot },
  presets: { label: "Presets", icon: Layers },
  styles: { label: "Styles", icon: Palette },
  suggestions: { label: "Suggestions", icon: Lightbulb },
  characters: { label: "Characters", icon: UsersRound },
  shortcuts: { label: "Shortcuts", icon: Keyboard },
};

/// Settings (UI-15): one window with a side list of pages. Accounts, AI agents and Keyboard
/// shortcuts, once dialogs of their own, are pages here; Presets lists every preset and what
/// the agent can do; Styles shows every style as a card with a sketch of its look (UI-17);
/// Suggestions are changes to them learned across videos (LOOP-1); Characters is the series'
/// cast (GEN-2); Channels are The Aero and Aero, and what a new video of each starts with (STU-9).
export const SettingsWindow: React.FC<{ onError: (message: string) => void }> = ({ onError }) => {
  const page = useSettingsWindow((s) => s.page);
  const openSettings = useSettingsWindow((s) => s.openSettings);
  const close = useSettingsWindow((s) => s.closeSettings);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!page) return;
    // Escape closes Settings, unless it was pressed in a dialog opened from a page (it closes
    // that one) or while a shortcut waits for its keys (that page takes it).
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      const target = event.target as Node | null;
      if (target && target !== document.body && !box.current?.contains(target)) return;
      close();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [page, close]);

  if (!page) return null;
  const { label, icon: Icon } = PAGES[page];
  const stop = SETTINGS_PAGES.indexOf(page);

  // On the body: an ancestor with a backdrop filter (the top bar) would otherwise become the
  // box `fixed` positions against.
  return createPortal(
    <DialogBackdrop onClose={close} selectable>
      <div
        ref={box}
        role="dialog"
        aria-modal="true"
        aria-label="Settings"
        className="w-full max-w-4xl h-[85vh] flex flex-col sm:flex-row overflow-hidden rounded-panel border border-studio-700 bg-studio-900 shadow-dialog"
      >
        <nav className="shrink-0 sm:w-48 border-b sm:border-b-0 sm:border-r border-studio-800 bg-studio-950/40 p-2">
          <div className="hidden sm:block px-2 pt-1 pb-2 text-label font-semibold text-studio-300">Settings</div>
          <div
            role="tablist"
            aria-label="Settings pages"
            aria-orientation="vertical"
            className="flex sm:flex-col gap-0.5 overflow-x-auto sm:mac:overflow-visible"
            onKeyDown={(event) => groupKey(event, [...SETTINGS_PAGES], () => true, stop, openSettings)}
          >
            {SETTINGS_PAGES.map((p, index) => {
              const { label: name, icon: PageIcon } = PAGES[p];
              const selected = p === page;
              return (
                <button
                  key={p}
                  type="button"
                  role="tab"
                  data-choice=""
                  aria-selected={selected}
                  tabIndex={index === stop ? 0 : -1}
                  onClick={() => openSettings(p)}
                  className={cn(
                    "shrink-0 flex items-center gap-2 rounded-control px-2 py-1.5 text-label font-medium whitespace-nowrap transition-colors mac:focus-visible:relative mac:focus-visible:z-10",
                    selected ? "bg-studio-800 text-studio-100" : "text-studio-400 hover:text-studio-100 hover:bg-studio-850",
                  )}
                >
                  <PageIcon className="w-4 h-4" aria-hidden />
                  {name}
                </button>
              );
            })}
          </div>
        </nav>
        <div className="flex-1 min-w-0 min-h-0 flex flex-col">
          <div className="shrink-0 flex items-center gap-2 px-4 py-3 border-b border-studio-800">
            <Icon className="w-4 h-4 text-studio-400" aria-hidden />
            <h2 className="flex-1 text-heading text-studio-100">{label}</h2>
            <IconButton icon={X} size="sm" label="Close" onClick={close} />
          </div>
          <div role="tabpanel" aria-label={label} className="flex-1 min-h-0 overflow-y-auto px-4 py-3">
            <Suspense fallback={null}>
              {page === "general" && <GeneralPage />}
              {page === "channels" && <ChannelsPage onError={onError} />}
              {page === "accounts" && <AccountsPage />}
              {page === "agents" && <AgentsPage />}
              {page === "presets" && <PresetsPage onError={onError} />}
              {page === "styles" && <StylesPage onError={onError} />}
              {page === "suggestions" && <SuggestionsPage onError={onError} />}
              {page === "characters" && <CharactersPage onError={onError} />}
              {page === "shortcuts" && <HotkeysPage />}
            </Suspense>
          </div>
        </div>
      </div>
    </DialogBackdrop>,
    document.body,
  );
};

/** The app's own switches. */
const GeneralPage: React.FC = () => {
  const advanced = useUiMode((s) => s.advanced);
  const setAdvanced = useUiMode((s) => s.setAdvanced);
  return (
    <div className="space-y-3 text-label">
      <div className="rounded-control border border-studio-800 px-3 py-2 space-y-1">
        <Switch checked={advanced} onChange={setAdvanced} label="Advanced settings" />
        <p className="text-meta text-studio-400">
          Shows every setting in the panels, not only the ones most videos need. File › Advanced settings switches it
          too.
        </p>
      </div>
    </div>
  );
};

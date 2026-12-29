import React, { useEffect, useState } from "react";
import { CheckCircle2, ExternalLink, Loader2, RefreshCw } from "lucide-react";
import { api } from "../../lib/ipc";
import type { PublishAccount, PublishAccounts, PublishPlace } from "../../lib/types";
import { troubleOf } from "../../lib/places";
import { Button, IconButton } from "../ui";

/**
 * Accounts (PUB-2), a page of Settings: uploads go to YouTube through Zernio, using the channel connected in the
 * Zernio dashboard, so Aero Studio needs no Google sign-in. Paste a Zernio key once; the key is
 * kept in the system's keychain.
 */
export const AccountsPage: React.FC = () => {
  const [accounts, setAccounts] = useState<PublishAccounts | null>(null);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  const [tregSource, setTregSource] = useState<string | null>(null);
  const [tregKey, setTregKey] = useState("");
  useEffect(() => {
    void api.tregKeySource().then(setTregSource).catch(() => undefined);
  }, []);
  const saveTreg = async () => {
    setError(undefined);
    try {
      setTregSource(await api.tregSetKey(tregKey.trim()));
      setTregKey("");
    } catch (err) {
      setError(String(err));
    }
  };

  const load = () => {
    setBusy(true);
    void api
      .publishAccounts()
      .then(setAccounts)
      .catch((err) => setError(String(err)))
      .finally(() => setBusy(false));
  };
  useEffect(load, []);

  const saveKey = async () => {
    setBusy(true);
    setError(undefined);
    try {
      setAccounts(await api.publishSetKey(key.trim()));
      setKey("");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const pick = async (channel: string) => {
    try {
      await api.publishSetChannel(channel);
      setAccounts((a) => (a ? { ...a, channel } : a));
    } catch (err) {
      setError(String(err));
    }
  };

  const pickFor = async (place: PublishPlace, id: string) => {
    try {
      await api.publishSetAccount(place, id);
      setAccounts((a) => (a ? { ...a, picked: { ...a.picked, [place]: id || undefined } } : a));
    } catch (err) {
      setError(String(err));
    }
  };

  const dashboard = accounts?.dashboard ?? "https://zernio.com/dashboard";
  const youtube = accounts?.channels ?? [];

  return (
    <div className="space-y-4 text-label">
      <div className="flex items-start gap-2">
        <p className="flex-1 text-studio-400">
          Uploads go to YouTube, TikTok and Instagram through <b className="text-studio-200">Zernio</b>, with the
          accounts you connect in Zernio's dashboard. Aero Studio never signs in to Google, TikTok or Instagram.
        </p>
        <IconButton icon={RefreshCw} size="sm" label="Check again" onClick={load} disabled={busy} />
      </div>

      {busy && !accounts && (
        <p className="flex items-center gap-2 text-studio-400">
          <Loader2 className="w-4 h-4 animate-spin" /> Checking…
        </p>
      )}

      {accounts && (
        <div className="rounded-control border border-studio-800 p-3 space-y-3">
          <div className="flex items-center gap-2">
            <span className="font-medium text-studio-200">Zernio</span>
            {accounts.connected ? (
              <span className="inline-flex items-center gap-1 text-success-fg">
                <CheckCircle2 className="w-4 h-4" /> Connected
              </span>
            ) : (
              <span className="text-studio-500">{accounts.keySource ? "Key not accepted" : "Not connected"}</span>
            )}
          </div>
          {accounts.error && <p className="text-meta text-danger-fg">{accounts.error}</p>}

          <ol className="list-decimal pl-5 space-y-1 text-meta text-studio-400">
            <li>
              Make an account and an API key in Zernio.{" "}
              <button type="button" className="inline-flex items-center gap-1 text-accent-fg hover:underline" onClick={() => void api.openUrl(dashboard)}>
                Open Zernio <ExternalLink className="w-3 h-3" />
              </button>
            </li>
            <li>Connect your YouTube channel there, and your TikTok and Instagram accounts for shorts.</li>
            <li>Paste the key here.</li>
          </ol>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void saveKey();
            }}
          >
            <input
              type="password"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder={accounts.keySource ? "Paste a new key to replace it" : "Zernio API key"}
              autoComplete="off"
              className="flex-1 min-w-0 h-8 rounded-control border border-studio-700 bg-studio-950 px-2 text-label text-studio-100 placeholder:text-studio-600 focus:outline-hidden focus:border-accent"
            />
            <Button type="submit" size="sm" variant="primary" disabled={busy || !key.trim()}>
              Save key
            </Button>
          </form>

          {accounts.connected && (
            <div className="space-y-1">
              <p className="text-meta text-studio-400">Upload to</p>
              {youtube.length === 0 ? (
                <p className="text-meta text-studio-500">
                  No YouTube channel is connected in Zernio yet. Connect one there, then check again.
                </p>
              ) : (
                youtube.map((c) => (
                  <label key={c.id} className="flex items-center gap-2 text-label text-studio-200">
                    <input
                      type="radio"
                      name="channel"
                      checked={accounts.channel === c.id}
                      onChange={() => void pick(c.id)}
                    />
                    {c.name}
                    <AccountTrouble account={c} />
                  </label>
                ))
              )}
            </div>
          )}
          {accounts.connected &&
            (["tiktok", "instagram"] as const).map((place) => {
              const of = (accounts.others ?? []).filter((a) => a.place === place);
              const name = place === "tiktok" ? "TikTok" : "Instagram";
              return (
                <div key={place} className="space-y-1">
                  <p className="text-meta text-studio-400">Shorts to {name}</p>
                  {of.length === 0 ? (
                    <p className="text-meta text-studio-500">No {name} account is connected in Zernio yet. Connect one there, then check again.</p>
                  ) : (
                    <>
                      {of.map((c) => (
                        <label key={c.id} className="flex items-center gap-2 text-label text-studio-200">
                          <input type="radio" name={place} checked={accounts.picked?.[place] === c.id} onChange={() => void pickFor(place, c.id)} />
                          {c.name}
                          <AccountTrouble account={c} />
                        </label>
                      ))}
                      <label className="flex items-center gap-2 text-label text-studio-400">
                        <input type="radio" name={place} checked={!accounts.picked?.[place]} onChange={() => void pickFor(place, "")} />
                        None
                      </label>
                    </>
                  )}
                </div>
              );
            })}
          {accounts.connected && (
            <p className="text-meta text-studio-500">
              TikTok business accounts can only post publicly: a private post goes to your TikTok inbox as a draft, and you post it from the app.
            </p>
          )}
        </div>
      )}
      <div className="rounded-control border border-studio-800 p-3 space-y-2">
        <div className="flex items-center gap-2">
          <span className="font-medium text-studio-200">Treg</span>
          {tregSource ? (
            <span className="inline-flex items-center gap-1 text-success-fg">
              <CheckCircle2 className="w-4 h-4" /> Key saved{tregSource === "environment" ? " (from TREG_API_KEY)" : ""}
            </span>
          ) : (
            <span className="text-studio-500">No key</span>
          )}
        </div>
        <p className="text-meta text-studio-400">
          Research for faceless videos: X and Reddit in the story search, web search, and reading PDFs and Google News
          links. Paid per answer from your Treg balance, usually a fraction of a cent.{" "}
          <button
            type="button"
            className="inline-flex items-center gap-1 text-accent-fg hover:underline"
            onClick={() => void api.openUrl("https://treg.to/app#orgs/keys")}
          >
            Make a key <ExternalLink className="w-3 h-3" />
          </button>
        </p>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void saveTreg();
          }}
        >
          <input
            type="password"
            value={tregKey}
            onChange={(e) => setTregKey(e.target.value)}
            placeholder={tregSource ? "Paste a new key to replace it" : "Treg key"}
            autoComplete="off"
            className="flex-1 min-w-0 h-8 rounded-control border border-studio-700 bg-studio-950 px-2 text-label text-studio-100 placeholder:text-studio-600 focus:outline-hidden focus:border-accent"
          />
          <Button type="submit" size="sm" variant="primary" disabled={!tregKey.trim()}>
            Save key
          </Button>
        </form>
      </div>
      <KeyRow
        name="Pexels"
        env="PEXELS_API_KEY"
        keysUrl="https://www.pexels.com/api/"
        load={api.pexelsKeySource}
        save={api.pexelsSetKey}
        onError={setError}
      >
        Stock video and photos the agent can propose for B-roll. Free with your own key; each file is downloaded
        only when you accept it in the Agent panel, and keeps its licence (free to use, no credit needed).
      </KeyRow>
      <KeyRow
        name="Pixabay"
        env="PIXABAY_API_KEY"
        keysUrl="https://pixabay.com/api/docs/"
        load={api.pixabayKeySource}
        save={api.pixabaySetKey}
        onError={setError}
      >
        More stock video and photos, searched together with Pexels. Free: make an account, then copy the key shown
        on that page. Free to use, no credit needed. Searches are kept for a day.
      </KeyRow>
      <p className="text-meta text-studio-400">
        NASA space footage and photos need no key and are always searched. Their licence asks you to name NASA
        in the video's description.
      </p>
      {error && <p className="text-meta text-danger-fg">{error}</p>}
    </div>
  );
};

/** One service's key: whether one is saved, where to make one, and a field to save a new one. */
/** "(needs reconnecting in Zernio)" beside an account that can't take a post as it is. */
const AccountTrouble: React.FC<{ account: PublishAccount }> = ({ account }) => {
  const trouble = troubleOf(account);
  return trouble ? <span className="text-meta text-danger-fg">({trouble})</span> : null;
};

const KeyRow: React.FC<{
  name: string;
  env: string;
  keysUrl: string;
  load: () => Promise<string | null>;
  save: (key: string) => Promise<string | null>;
  onError: (error: string | undefined) => void;
  children: React.ReactNode;
}> = ({ name, env, keysUrl, load, save, onError, children }) => {
  const [source, setSource] = useState<string | null>(null);
  const [key, setKey] = useState("");
  useEffect(() => {
    void load().then(setSource).catch(() => undefined);
  }, [load]);
  const submit = async () => {
    onError(undefined);
    try {
      setSource(await save(key.trim()));
      setKey("");
    } catch (err) {
      onError(String(err));
    }
  };
  return (
    <div className="rounded-control border border-studio-800 p-3 space-y-2">
      <div className="flex items-center gap-2">
        <span className="font-medium text-studio-200">{name}</span>
        {source ? (
          <span className="inline-flex items-center gap-1 text-success-fg">
            <CheckCircle2 className="w-4 h-4" /> Key saved{source === "environment" ? ` (from ${env})` : ""}
          </span>
        ) : (
          <span className="text-studio-500">No key</span>
        )}
      </div>
      <p className="text-meta text-studio-400">
        {children}{" "}
        <button
          type="button"
          className="inline-flex items-center gap-1 text-accent-fg hover:underline"
          onClick={() => void api.openUrl(keysUrl)}
        >
          Make a key <ExternalLink className="w-3 h-3" />
        </button>
      </p>
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <input
          type="password"
          value={key}
          onChange={(e) => setKey(e.target.value)}
          placeholder={source ? "Paste a new key to replace it" : `${name} key`}
          autoComplete="off"
          className="flex-1 min-w-0 h-8 rounded-control border border-studio-700 bg-studio-950 px-2 text-label text-studio-100 placeholder:text-studio-600 focus:outline-hidden focus:border-accent"
        />
        <Button type="submit" size="sm" variant="primary" disabled={!key.trim()}>
          Save key
        </Button>
      </form>
    </div>
  );
};

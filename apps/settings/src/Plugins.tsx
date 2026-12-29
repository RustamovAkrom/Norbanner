import { useCallback, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Card, Toggle } from "./controls";
import { Markdown } from "./Markdown";
import type { Reader } from "./Markdown";
import type { Texts } from "./i18n";

/** Mirrors `norbanner_shell::plugins::Plugin`, and whether it is open. */
export interface Plugin {
  id: string; name: string; description: string; github: boolean;
  version: string; latest: string; path: string; autostart: boolean; running: boolean;
}

/** A download the app is making, whether or not this page was open. */
interface Download { received: number; total: number | null; error: string | null }

/** Mirrors `norbanner_shell::plugins::Entry`. */
export interface Entry {
  id: string; name: string; kind: string; official: boolean; stays: boolean;
  uses: string[]; icon: string; description: Record<string, string>;
}

const KINDS = ["companion", "widget", "tool", "media", "launcher"] as const;
type Kind = (typeof KINDS)[number];
const KIND_ICONS: Record<Kind, ReactNode> = {
  companion: <><circle cx="12" cy="12" r="8" /><path d="M9 10h.01M15 10h.01M8.5 14a4.2 4.2 0 0 0 7 0" /></>,
  widget: <><rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" /><rect x="4" y="13" width="7" height="7" rx="2" /><path d="M16.5 13.5v6M13.5 16.5h6" /></>,
  tool: <path d="M14.5 6.5a4 4 0 0 0-5.3 5L4 16.7 7.3 20l5.2-5.2a4 4 0 0 0 5-5.3L15 12l-3-3z" />,
  media: <><path d="M9 17.5V6l10-2v11.5" /><circle cx="6.5" cy="17.5" r="2.5" /><circle cx="16.5" cy="15.5" r="2.5" /></>,
  launcher: <><circle cx="10.5" cy="10.5" r="6" /><path d="m15 15 5 5" /></>,
};
const isKind = (kind: string): kind is Kind => (KINDS as readonly string[]).includes(kind);

/** `mascot-v0.1.0` is `v0.1.0` for who reads it. */
const version = (tag: string) => tag.replace(/^.*-(?=v\d)/, "");
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** A plugin's picture, once it is here, over its first letter. */
function Mark({ entry, name }: { entry?: Entry; name: string }) {
  const [picture, setPicture] = useState<string | null>(null);
  const id = entry?.id;
  const icon = entry?.icon;
  useEffect(() => {
    let here = true;
    if (id && icon) {
      invoke<string | null>("plugin_picture", { id, link: icon })
        .then((found) => { if (here) setPicture(found); }, () => {});
    }
    return () => { here = false; };
  }, [id, icon]);
  return picture
    ? <img className="plugin-mark" src={picture} alt="" />
    : <span className="plugin-mark" aria-hidden="true">{name.slice(0, 1).toUpperCase()}</span>;
}

/** What a plugin says about itself, or how to make one (without `id`). */
function Readme({ id, lang, t }: { id?: string; lang: string; t: Texts }) {
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let here = true;
    setText(null);
    setError(null);
    invoke<string>("plugin_readme", { id: id ?? null, lang }).then(
      (found) => { if (here) setText(found); },
      (reason) => { if (here) setError(String(reason)); },
    );
    return () => { here = false; };
  }, [id, lang]);
  const place = id ?? "NobodyNot543/Norbanner";
  const reader = useMemo<Reader>(() => ({
    picture: (link) => invoke<string>("plugin_picture", { id: place, link }),
    open: (link) => { void invoke("open_plugin_link", { id: place, link }).catch(() => {}); },
  }), [place]);
  if (error) return <p className="google-fonts-hint">{error === "no_readme" ? t.pluginsNoReadme : `${t.pluginsReadFailed} (${error})`}</p>;
  return text === null
    ? <p className="google-fonts-hint" role="status">{t.pluginsReading}</p>
    : <Markdown text={text} reader={reader} />;
}

/** Programs from GitHub or the computer, opened from here or the launcher. */
export function Plugins({ t, lang }: { t: Texts; lang: string }) {
  const [plugins, setPlugins] = useState<Plugin[]>([]);
  const [catalogue, setCatalogue] = useState<Entry[]>([]);
  const [repository, setRepository] = useState("");
  const [downloads, setDownloads] = useState<Record<string, Download>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asking, setAsking] = useState<string | null>(null);
  /** The one being read about; `guide`: how to make one. */
  const [reading, setReading] = useState<string | null>(null);

  const reload = useCallback(() => invoke<Plugin[] | null>("list_plugins").then((list) => setPlugins(list ?? [])), []);
  useEffect(() => {
    const known = (list: Entry[] | null) => { if (list) setCatalogue(list); };
    reload()
      .then(() => invoke<Plugin[] | null>("refresh_plugins"))
      .then((list) => { if (list) setPlugins(list); })
      .catch(() => {});
    invoke<Entry[] | null>("plugin_catalogue", { newest: false })
      .then(known)
      .then(() => invoke<Entry[] | null>("plugin_catalogue", { newest: true }))
      .then(known)
      .catch(() => {});
    // Opened and closed from other places too.
    const again = () => { reload().catch(() => {}); };
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [reload]);

  // Asked of the app, so a download started before leaving the page, or
  // closing the window, is found again.
  const look = () => invoke<Record<string, Download> | null>("plugin_downloads")
    .then((now) => setDownloads(now ?? {})).catch(() => {});
  const coming = Object.values(downloads).some((d) => d.error === null);
  useEffect(() => { void look(); }, []);
  useEffect(() => {
    if (!coming) return;
    const timer = setInterval(() => { void look(); }, 300);
    return () => { clearInterval(timer); void reload().catch(() => {}); };
  }, [coming]);
  const install = (id: string) => {
    setDownloads((now) => ({ ...now, [id]: { received: 0, total: null, error: null } }));
    void invoke("install_plugin", { id }).catch(() => {}).finally(() => { void look(); void reload().catch(() => {}); });
  };

  const words: Record<string, string> = {
    bad_repository: t.pluginErrorRepository, not_found: t.pluginErrorNotFound,
    no_release: t.pluginErrorNoRelease, no_program: t.pluginErrorNoProgram,
    bad_download: t.pluginErrorDownload, in_use: t.pluginErrorInUse,
    not_installed: t.pluginErrorNotInstalled, not_a_program: t.pluginErrorNoProgram,
  };
  const run = async (key: string, action: () => Promise<unknown>) => {
    setBusy(key);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(words[String(reason)] ?? String(reason));
    } finally {
      await reload().catch(() => {});
      setBusy(null);
    }
  };
  const add = (id: string) => run("add", async () => {
    await invoke("add_plugin_repository", { repository: id });
    setRepository("");
  });
  /** From the catalogue: added and installed at once. */
  const get = (id: string) => run(id, async () => {
    const { id: added } = await invoke<Plugin>("add_plugin_repository", { repository: id });
    install(added);
  });

  const entryOf = (id: string) => catalogue.find((e) => same(e.id, id));
  const about = (entry?: Entry) => entry?.description[lang] ?? entry?.description.en ?? "";
  const kindName = (kind: string) => (isKind(kind) ? t.pluginsKindNames[kind] : kind);
  const newer = (p: Plugin) => p.github && p.path !== "" && p.latest !== "" && p.latest !== p.version;
  const loading = (id: string) => downloads[id] !== undefined && downloads[id].error === null;
  const progress = (id: string) => {
    const download = downloads[id];
    if (!download) return null;
    if (download.error !== null) {
      return <small className="google-fonts-error" role="alert">{words[download.error] ?? download.error}</small>;
    }
    const percent = download.total
      ? Math.min(100, Math.floor((download.received / download.total) * 100)) : undefined;
    return <span className="plugin-progress">
      <progress max={100} value={percent} />
      <small>{percent === undefined ? "" : `${percent}% · `}{(download.received / 1048576).toFixed(1)}
        {download.total ? ` / ${(download.total / 1048576).toFixed(1)}` : ""} MB</small>
    </span>;
  };
  const failure = error ? <p className="google-fonts-error" role="alert">{error}</p> : null;

  const actions = (p: Plugin) => asking === p.id ? <>
    <button type="button" className="text-button" disabled={busy !== null}
      onClick={() => { setAsking(null); void run(p.id, () => invoke("remove_plugin", { id: p.id })); }}>
      {t.pluginsRemoveSure}
    </button>
    <button type="button" className="tonal-button" onClick={() => setAsking(null)}>{t.pluginsKeep}</button>
  </> : <>
    {p.path === "" || newer(p) ? <button type="button" className="tonal-button" disabled={busy !== null || loading(p.id)}
      onClick={() => install(p.id)}>
      {busy === p.id || loading(p.id) ? t.pluginsWorking : newer(p) ? `${t.pluginsUpdate} ${version(p.latest)}` : t.pluginsInstall}
    </button> : null}
    {p.path !== "" && !p.running ? <button type="button" className="tonal-button" disabled={busy !== null}
      onClick={() => { void run(p.id, () => invoke("open_plugin", { id: p.id })); setTimeout(() => { reload().catch(() => {}); }, 1500); }}>
      {t.pluginsOpen}
    </button> : null}
    {p.running ? <button type="button" className="text-button plain" disabled={busy !== null}
      onClick={() => { void run(p.id, () => invoke("close_plugin", { id: p.id })); }}>{t.pluginsClose}</button> : null}
    {p.github && reading === null ? <button type="button" className="text-button plain"
      onClick={() => setReading(p.id)}>{t.pluginsAbout}</button> : null}
    <button type="button" className="text-button" disabled={busy !== null || loading(p.id)}
      onClick={() => setAsking(p.id)}>{t.pluginsRemove}</button>
  </>;

  const autostart = (p: Plugin) => p.path === "" ? null : <div className="plugin-start">
    <span>{t.pluginsAutostart}</span>
    <Toggle checked={p.autostart} label={`${t.pluginsAutostart}: ${p.name}`} disabled={busy !== null}
      onChange={(on) => { void run(p.id, () => invoke("set_plugin_autostart", { id: p.id, on })); }} />
  </div>;

  const chips = (entry?: Entry) => entry ? <span className="plugin-chips">
    <span>{kindName(entry.kind)}</span>
    {entry.official ? <span data-kind="official">{t.pluginsOfficial}</span> : null}
  </span> : null;

  if (reading !== null) {
    const mine = plugins.find((p) => same(p.id, reading));
    const entry = entryOf(reading);
    const guide = reading === "guide";
    const name = guide ? t.pluginsGuide : mine?.name ?? entry?.name ?? reading;
    const uses = entry?.uses.map((u) => (t.pluginsUseNames as Record<string, string>)[u] ?? u) ?? [];
    return <>
      <div className="plugin-back">
        <button type="button" className="text-button plain" onClick={() => { setReading(null); setAsking(null); }}>← {t.pluginsBack}</button>
      </div>
      {guide ? null : <Card>
        <div className="plugins-list">
          <div className="plugin">
            <Mark entry={entry} name={name} />
            <span className="plugin-text wide">
              <strong>{name}{mine?.version ? <em>{version(mine.version)}</em> : null}{mine?.running ? <em className="plugin-on">{t.pluginsRunning}</em> : null}</strong>
              {chips(entry)}
              <small>{about(entry) || mine?.description || reading}</small>
              {uses.length > 0 ? <small>{t.pluginsUses} {uses.join(", ")}</small> : null}
              {progress(mine?.id ?? reading)}
            </span>
            <span className="plugin-actions">
              {mine ? actions(mine) : <button type="button" className="tonal-button" disabled={busy !== null || loading(reading)}
                onClick={() => { void get(reading); }}>{busy === reading || loading(reading) ? t.pluginsWorking : t.pluginsInstall}</button>}
              <button type="button" className="text-button plain"
                onClick={() => { void invoke("open_plugin_page", { repository: reading }); }}>GitHub</button>
            </span>
            {mine ? autostart(mine) : null}
          </div>
          {failure}
        </div>
      </Card>}
      <Card title={guide ? name : t.pluginsAbout}>
        <div className="plugin-readme"><Readme id={guide ? undefined : reading} lang={lang} t={t} /></div>
      </Card>
    </>;
  }

  return <>
    <Card id="plugins-list" title={t.pluginsMine}>
      <div className="plugins-list">
        {failure}
        {plugins.length === 0 ? <p className="google-fonts-hint">{t.pluginsEmpty}</p> : null}
        {plugins.map((p) => <div key={p.id} className="plugin">
          <Mark entry={entryOf(p.id)} name={p.name} />
          <span className="plugin-text">
            <strong>{p.name}{p.version ? <em>{version(p.version)}</em> : null}{p.running ? <em className="plugin-on">{t.pluginsRunning}</em> : null}</strong>
            <small title={p.id}>{about(entryOf(p.id)) || p.description || p.id}</small>
            {progress(p.id)}
          </span>
          <span className="plugin-actions">{actions(p)}</span>
          {autostart(p)}
        </div>)}
      </div>
    </Card>
    <Card id="plugins-compatible" title={t.pluginsCompatible} hint={t.pluginsCompatibleHint}>
      <div className="plugins-list">
        {catalogue.map((entry) => {
          const mine = plugins.find((p) => same(p.id, entry.id));
          return <div key={entry.id} className="plugin">
            <Mark entry={entry} name={entry.name} />
            <span className="plugin-text wide">
              <strong>{entry.name}</strong>
              {chips(entry)}
              <small>{about(entry)}</small>
            </span>
            <span className="plugin-actions">
              {mine?.path ? <span className="plugin-have">{t.pluginsInstalled}</span>
                : <button type="button" className="tonal-button" disabled={busy !== null || loading(mine?.id ?? entry.id)}
                  onClick={() => { void get(entry.id); }}>{busy === entry.id || loading(mine?.id ?? entry.id) ? t.pluginsWorking : t.pluginsInstall}</button>}
              <button type="button" className="text-button plain" onClick={() => setReading(entry.id)}>{t.pluginsAbout}</button>
            </span>
          </div>;
        })}
      </div>
    </Card>
    <Card id="plugins-add" title={t.pluginsAdd}>
      <div className="plugins-add">
        <p className="google-fonts-hint">{t.pluginsHint}</p>
        <form onSubmit={(event) => { event.preventDefault(); void add(repository); }}>
          <input className="text-input" value={repository} placeholder="https://github.com/…"
            aria-label={t.pluginsRepository} spellCheck={false}
            onChange={(event) => setRepository(event.target.value)} />
          <button type="submit" className="tonal-button" disabled={busy !== null || repository.trim() === ""}>
            {busy === "add" ? t.pluginsWorking : t.pluginsAddButton}
          </button>
          <button type="button" className="tonal-button" disabled={busy !== null}
            onClick={() => { void run("program", () => invoke("add_plugin_program", { filter: t.pluginsProgram })); }}>
            {t.pluginsProgram}
          </button>
        </form>
      </div>
    </Card>
    <Card id="plugins-what" title={t.pluginsWhat} hint={t.pluginsWhatHint}>
      <div className="plugins-list">
        <ul className="plugin-kinds">
          {KINDS.map((kind) => <li key={kind}>
            <svg viewBox="0 0 24 24" aria-hidden="true">{KIND_ICONS[kind]}</svg>
            <span><strong>{t.pluginsKindNames[kind]}</strong><small>{t.pluginsKindHints[kind]}</small></span>
          </li>)}
        </ul>
        <strong className="plugin-needs">{t.pluginsNeeds}</strong>
        <ul className="plugin-list">{t.pluginsNeedsList.map((need) => <li key={need}>{need}</li>)}</ul>
        <div><button type="button" className="tonal-button" onClick={() => setReading("guide")}>{t.pluginsGuide}</button></div>
      </div>
    </Card>
    <p className="card-note">{t.pluginsSafety}</p>
  </>;
}

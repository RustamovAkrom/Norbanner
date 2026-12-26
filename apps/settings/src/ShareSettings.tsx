import { useEffect, useRef, useState } from "react";
import { Card, Row, Segmented } from "./controls";
import { canUndoSetup, fetchTemplate, listTemplates, loadSetup, pickSetup, saveSetup, templatePreview, undoSetup, type Config, type SetupInfo, type Template } from "./config";
import { useScreens } from "./monitors";
import type { Texts } from "./i18n";

interface Props {
  t: Texts;
  /** Saves what was just changed, before the setup is read or replaced. */
  settle: () => Promise<void>;
  /** Another setup is in place. */
  onLoaded: (config: Config) => void;
}

type Side = "export" | "import" | "templates";

/** The whole setup, its look or one screen's, to a file and back: to keep it, take it
 * to another computer or give it to someone. */
export function ShareSettings({ t, settle, onLoaded }: Props) {
  const [busy, setBusy] = useState<Side | null>(null);
  const [found, setFound] = useState<SetupInfo | null>(null);
  const [undo, setUndo] = useState(false);
  const [templates, setTemplates] = useState<Template[] | null>(null);
  /** The screen to export. */
  const [from, setFrom] = useState(0);
  /** Where to put what was found: a screen, or all of them. */
  const [onto, setOnto] = useState("all");
  const screens = useScreens();
  const importCard = useRef<HTMLDivElement>(null);
  const [said, setSaid] = useState<{ side: Side; text: string; failed?: boolean } | null>(null);
  useEffect(() => { canUndoSetup().then(setUndo).catch(() => {}); }, []);

  const run = async (side: Side, action: () => Promise<string>) => {
    setBusy(side);
    setSaid(null);
    try {
      setSaid({ side, text: (await action()).trim() });
    } catch (e) {
      setSaid({ side, failed: true, text: String(e) === "newer" ? t.setupNewer : t.setupError.replace("{error}", String(e)) });
    } finally {
      setBusy(null);
    }
  };
  const screenName = (number: number) => t.screenNumber.replace("{number}", String(number + 1));
  const chosen = from < screens.length ? from : 0;
  const save = (theme: boolean, screen: number | null = null) => run("export", async () => {
    await settle();
    const name = screen !== null ? screenName(screen) : theme ? t.setupThemeName : t.setupName;
    const saved = await saveSetup(t.setupFiles, name, theme, screen);
    if (!saved) return "";
    return [t.setupSaved.replace("{path}", saved.path), saved.engine ? t.setupEngine : ""].join(" ");
  });
  const show = (info: SetupInfo | null) => {
    setFound(info);
    setOnto(info?.oneScreen ? "0" : "all");
  };
  const choose = () => run("import", async () => { show(await pickSetup(t.setupFiles)); return ""; });
  const look = () => run("templates", async () => {
    const list = await listTemplates();
    setTemplates(list);
    return list.length ? "" : t.templatesNone;
  });
  const take = ({ file }: Template) => run("templates", async () => {
    show(await fetchTemplate(file));
    importCard.current?.scrollIntoView({ behavior: "smooth", block: "center" });
    return "";
  });
  const load = ({ path }: SetupInfo) => run("import", async () => {
    await settle();
    const { config, missingFonts, leftOut } = await loadSetup(path, onto === "all" ? null : Number(onto));
    setFound(null);
    setUndo(true);
    onLoaded(config);
    return [
      t.setupLoaded,
      leftOut ? t.setupLeftOut.replace("{count}", String(leftOut)) : "",
      missingFonts.length ? t.setupFonts.replace("{fonts}", missingFonts.join(", ")) : "",
    ].join(" ");
  });
  const goBack = () => run("import", async () => {
    await settle();
    onLoaded(await undoSetup());
    setUndo(false);
    return t.setupUndone;
  });

  const summary = found && [
    fileName(found.path),
    found.oneScreen ? t.setupScreen : found.theme ? t.setupTheme : t.setup,
    found.moves ? t.setupHasVideo : found.wallpaper ? t.setupHasPicture : "",
    t.setupHasWidgets.replace("{count}", String(found.widgets)),
    found.screens.map((s) => s.replace(/x/g, "×").replace(/\+/g, " + ")).join(", "),
  ].filter(Boolean).join(" · ");
  const status = (side: Side) => busy === side ? t.setupBusy : said?.side === side ? said.text : "";
  const failed = (side: Side) => said?.side === side && said.failed ? "missing" : undefined;
  const waiting = busy !== null;
  // Only one screen's wallpaper and widgets are changed.
  const single = onto !== "all";
  const places = found ? [
    ...(found.oneScreen ? [] : [{ value: "all", label: t.setupEverywhere }]),
    ...screens.map(({ number }) => ({ value: String(number), label: screenName(number) })),
  ] : [];
  return <>
    <Card id="share-export" title={t.setupExport} hint={t.setupExportHint}>
      <Row label={t.setup} hint={t.setupHint}>
        <button type="button" className="tonal-button" disabled={waiting} aria-label={`${t.setupExport}: ${t.setup}`} onClick={() => void save(false)}>{t.setupExport}</button>
      </Row>
      <Row label={t.setupTheme} hint={t.setupThemeHint}>
        <button type="button" className="tonal-button" disabled={waiting} aria-label={`${t.setupExport}: ${t.setupTheme}`} onClick={() => void save(true)}>{t.setupExport}</button>
      </Row>
      <Row label={t.setupScreen} hint={t.setupScreenHint} stacked={screens.length > 1}>
        <div className="share-screen">
          {screens.length > 1 ? <Segmented label={t.setupScreen} value={String(chosen)}
            options={screens.map(({ number }) => ({ value: String(number), label: screenName(number) }))}
            onChange={(number) => setFrom(Number(number))} /> : null}
          <button type="button" className="tonal-button" disabled={waiting} aria-label={`${t.setupExport}: ${t.setupScreen}`} onClick={() => void save(true, chosen)}>{t.setupExport}</button>
        </div>
      </Row>
      <div className="folder-status share-status" data-kind={failed("export")} role="status">{status("export")}</div>
    </Card>
    <Card id="share-import" title={t.setupImport} hint={t.setupImportHint}>
      <div ref={importCard} className="folder-status" data-kind={failed("import")} role="status">
        {found && !waiting && !said?.failed
          ? <><strong>{summary}</strong><br />{single ? t.setupAskScreen : found.theme ? t.setupAskTheme : t.setupAsk}</>
          : status("import") || t.setupImportFile}
      </div>
      {places.length > 1 ? <Row label={t.setupWhere} stacked>
        <Segmented label={t.setupWhere} value={onto} options={places} onChange={setOnto} />
      </Row> : null}
      <div className="folder-actions">
        {found ? <>
          <button type="button" className="text-link" disabled={waiting} onClick={() => { setFound(null); setSaid(null); }}>{t.setupCancel}</button>
          <button type="button" className="tonal-button" disabled={waiting} onClick={() => void load(found)}>{t.setupImport}</button>
        </> : <>
          {undo ? <button type="button" className="text-link" disabled={waiting} onClick={() => void goBack()}>{t.setupUndo}</button> : null}
          <button type="button" className="tonal-button" disabled={waiting} onClick={() => void choose()}>{t.setupChoose}</button>
        </>}
      </div>
    </Card>
    <Card id="share-templates" title={t.templates} hint={t.templatesHint}>
      {templates?.length ? <div className="template-grid">
        {templates.map((template) => <TemplateTile key={template.file} template={template} disabled={waiting} onTake={() => void take(template)} />)}
      </div> : null}
      <div className="folder-status" data-kind={failed("templates")} role="status">{status("templates") || t.templatesAsk}</div>
      <div className="folder-actions">
        <button type="button" className="tonal-button" disabled={waiting} onClick={() => void look()}>{templates ? t.templatesAgain : t.templatesSee}</button>
      </div>
    </Card>
  </>;
}

function TemplateTile({ template, disabled, onTake }: { template: Template; disabled: boolean; onTake: () => void }) {
  const [picture, setPicture] = useState<string | null>(null);
  const { name, preview, size } = template;
  useEffect(() => {
    let alive = true;
    if (preview) templatePreview(preview).then((uri) => { if (alive) setPicture(uri); }).catch(() => {});
    return () => { alive = false; };
  }, [preview]);
  return <button type="button" className="template-tile" disabled={disabled} onClick={onTake}>
    <span className="template-picture" style={picture ? { backgroundImage: `url(${picture})` } : undefined} />
    <strong>{name}</strong>
    <small>{(size / 1048576).toFixed(1)} MB</small>
  </button>;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

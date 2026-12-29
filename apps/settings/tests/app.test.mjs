import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithEsbuild } from "vite";

// Compile a source module to CommonJS without a WebView, network or Tauri.
const source = fileURLToPath(new URL("../src/", import.meta.url));
async function load(file, stubs = {}) {
  const filename = path.join(source, file);
  const { code } = await transformWithEsbuild(readFileSync(filename, "utf8"), filename, {
    format: "cjs", jsx: "automatic",
  });
  const module = { exports: {} };
  const base = createRequire(filename);
  const require = (id) => (id in stubs ? stubs[id] : base(id));
  new Function("require", "module", "exports", code)(require, module, module.exports);
  return module.exports;
}

const tauri = { "@tauri-apps/api/core": { invoke: async () => null } };

test("every language has exactly the English keys", () => {
  const dir = path.join(source, "i18n");
  const english = JSON.parse(readFileSync(path.join(dir, "en.json"), "utf8"));
  const keys = Object.keys(english).sort();
  for (const file of readdirSync(dir)) {
    const texts = JSON.parse(readFileSync(path.join(dir, file), "utf8"));
    assert.deepEqual(Object.keys(texts).sort(), keys, file);
    assert.equal(texts.variantNames.length, english.variantNames.length, file);
    assert.deepEqual(Object.keys(texts.entryNames).sort(), Object.keys(english.entryNames).sort(), file);
    assert.deepEqual(Object.keys(texts.statusNames).sort(), Object.keys(english.statusNames).sort(), file);
    assert.equal(texts.wallpaperNames.length, 6, file);
  }
});

test("the search leads to cards that exist, in the section that has them", () => {
  const app = readFileSync(path.join(source, "App.tsx"), "utf8");
  const pages = app.slice(app.indexOf("const pages: Record<Section"));
  const starts = [...pages.matchAll(/^ {4}(\w+): (?:<>|<Plugins|<ShareSettings)/gm)];
  const ids = new Map();
  starts.forEach((start, i) => {
    const page = pages.slice(start.index, starts[i + 1]?.index);
    for (const [, id] of page.matchAll(/ id="([\w-]+)"/g)) ids.set(id, start[1]);
  });
  for (const [file, section] of [["Plugins", "plugins"], ["WallpaperSettings", "wallpaper"], ["ShareSettings", "share"], ["CommandShortcuts", "shortcuts"]]) {
    const code = readFileSync(path.join(source, `${file}.tsx`), "utf8");
    for (const [, id] of code.matchAll(/ id="([\w-]+)"/g)) ids.set(id, section);
  }
  const entries = [...app.matchAll(/section: "(\w+)"(?: as Section)?, label.*?target: "([\w-]+)"/g)];
  assert.ok(entries.length > 60);
  for (const [, section, target] of entries) assert.equal(ids.get(target), section, target);
});

test("screens are numbered as the shell does: the main one, then left to right", async () => {
  const { numbered } = await load("monitors.ts", { ...tauri, "@tauri-apps/api/window": {} });
  const monitor = (x, y, width, height) => ({ position: { x, y }, size: { width, height } });
  const found = numbered([monitor(1920, 0, 100, 1), monitor(-1280, 0, 200, 1), monitor(0, 0, 300, 1)]);
  assert.deepEqual(found.map(({ number, width }) => [number, width]), [[0, 300], [1, 200], [2, 100]]);
});

test("patches merge into nested objects and replace lists", async () => {
  const { merge } = await load("config.ts", tauri);
  const config = { bar: { persistent: true, clock: { showIcon: true, showDate: false }, entries: [{ id: "a", enabled: true }] } };
  const merged = merge(config, { bar: { clock: { showDate: true }, entries: [] } });
  assert.deepEqual(merged, { bar: { persistent: true, clock: { showIcon: true, showDate: true }, entries: [] } });
  // The original is untouched.
  assert.equal(config.bar.clock.showDate, false);
});

test("cards in a scrollable page keep their height", () => {
  // An untitled card is a flex child with `overflow: hidden`; without
  // `flex: none` it collapses to its padding when the page is taller than
  // the window, hiding the bar's position controls.
  const css = readFileSync(path.join(source, "styles.css"), "utf8");
  assert.match(css, /\.page > \*[^{]*\{[^}]*flex:\s*none/);
});

test("clearing the wallpaper invalidates the cached preview", async () => {
  let previews = 0;
  const invoke = async (name) => {
    if (name === "wallpaper_preview") {
      previews += 1;
      return `preview-${previews}`;
    }
    if (name === "clear_wallpaper") return null;
    throw new Error(`unexpected invoke: ${name}`);
  };
  const { clearWallpaper, loadWallpaperPreview } = await load("config.ts", {
    "@tauri-apps/api/core": { invoke },
  });
  assert.equal(await loadWallpaperPreview(), "preview-1");
  assert.equal(await loadWallpaperPreview(), "preview-1");
  await clearWallpaper();
  assert.equal(await loadWallpaperPreview(), "preview-2");
});

test("the list editor renders entries with switches and reorder buttons", async () => {
  const { ListEditor } = await load("controls.tsx");
  const html = renderToStaticMarkup(React.createElement(ListEditor, {
    items: [{ id: "logo", enabled: true }, { id: "clock", enabled: false }],
    names: { logo: "Logo", clock: "Clock" },
    upLabel: "Up", downLabel: "Down", onChange: () => {},
  }));
  assert.match(html, /Logo/);
  assert.match(html, /data-enabled="false"/);
  assert.equal((html.match(/role="switch"/g) ?? []).length, 2);
  // The first item cannot move up, the last cannot move down.
  assert.match(html, /aria-label="Up" disabled/);
  assert.match(html, /aria-label="Down" disabled/);
});

test("the stepper clamps to its range", async () => {
  const { Stepper } = await load("controls.tsx");
  const html = renderToStaticMarkup(React.createElement(Stepper, {
    value: 1, min: 1, max: 10, label: "Shown", onChange: () => {},
  }));
  assert.match(html, /aria-label="−" disabled/);
  assert.match(html, /<output class="stepper-value">1<\/output>/);
});

test("every text is used somewhere", () => {
  const code = readdirSync(source).filter((file) => /\.tsx?$/.test(file))
    .map((file) => readFileSync(path.join(source, file), "utf8")).join("\n");
  const english = JSON.parse(readFileSync(path.join(source, "i18n", "en.json"), "utf8"));
  const unused = Object.keys(english).filter((key) => !new RegExp(`\\b${key}\\b`).test(code));
  assert.deepEqual(unused, []);
});

test("every command with a shortcut has a name in every language", async () => {
  const { SHORTCUT_COMMANDS } = await load("shortcuts.ts");
  const dir = path.join(source, "i18n");
  for (const file of readdirSync(dir)) {
    const { commandNames } = JSON.parse(readFileSync(path.join(dir, file), "utf8"));
    assert.deepEqual(Object.keys(commandNames).sort(), [...SHORTCUT_COMMANDS].sort(), file);
  }
});

test("shortcuts are read as the shell writes them, and never take a typing key", async () => {
  const { shortcutOf, sameShortcut, showShortcut } = await load("shortcuts.ts");
  const press = (keyCode, held = {}) =>
    shortcutOf({ keyCode, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...held });
  assert.deepEqual(press(87, { ctrlKey: true, shiftKey: true }), { keys: "ctrl+shift+w" });
  assert.deepEqual(press(32, { altKey: true }), { keys: "alt+space" });
  assert.deepEqual(press(119), { keys: "f8" });
  assert.equal(press(17, { ctrlKey: true }), "pending");
  assert.equal(press(87), "typing");
  assert.equal(press(87, { shiftKey: true }), "typing");
  assert.ok(sameShortcut("shift+ctrl+w", "ctrl+shift+w"));
  assert.ok(!sameShortcut("", ""));
  assert.equal(showShortcut("ctrl+shift+w"), "Ctrl + Shift + W");
});

test("an animated wallpaper leaves no picture marked in the gallery", async () => {
  const config = await load("config.ts", tauri);
  const controls = await load("controls.tsx");
  const { WallpaperGallery } = await load("WallpaperGallery.tsx", {
    "./config": config, "./controls": controls, "./wallpaper-catalog": { WALLPAPERS: [{ id: 1, preview: "a.jpg" }] },
  });
  const texts = { ...JSON.parse(readFileSync(path.join(source, "i18n", "en.json"), "utf8")) };
  const html = renderToStaticMarkup(React.createElement(WallpaperGallery, {
    texts, animated: true, onApplied: () => {}, onAnimated: () => {},
  }));
  assert.doesNotMatch(html, /aria-pressed="true"/);
});

test("the settings window stays solid with liquid glass on", () => {
  const app = readFileSync(path.join(source, "App.tsx"), "utf8");
  const css = readFileSync(path.join(source, "styles.css"), "utf8");
  assert.doesNotMatch(app, /data-glass|data-lens|<canvas/);
  assert.doesNotMatch(css, /data-glass|data-lens/);
});

test("the colour editor turns colours into hue, saturation and brightness and back", async () => {
  const { hexToHsv, hsvToHex } = await load("ColourEditor.tsx");
  for (const hex of ["#000000", "#ffffff", "#808080", "#d32f2f", "#00ff88", "#123456", "#ff00ff", "#fbc02d"]) {
    assert.equal(hsvToHex(hexToHsv(hex)), hex);
  }
  assert.equal(hexToHsv("#808080", 210).h, 210, "a grey keeps the hue in use");
});

test("a README becomes elements, and nothing in it becomes a page of its own", async () => {
  const { Markdown } = await load("Markdown.tsx");
  const reader = { picture: async () => "", open: () => {} };
  const show = (text) => renderToStaticMarkup(React.createElement(Markdown, { text, reader }));
  const html = show([
    "<h1 align=\"center\">Her <b>name</b></h1>", "", "# Title", "", "Some **bold**, *slanted* and `a < b`, snake_case_name.",
    "Next line.", "", "- one", "  - inner", "- two", "", "1. first", "2. second", "", "> [!WARNING]", "> Careful.", "",
    "| A | B |", "| --- | --- |", "| 1 | `x` |", "", "```rust", "fn main() { <b>no</b> }", "```", "",
    "[site](https://example.com) [here](#part) [bad](javascript:alert(1)) ![pic](art/a.png)", "",
    "<script>alert(1)</script><iframe src=\"https://example.com\"></iframe>",
  ].join("\n"));
  assert.match(html, /<h2 class="centred">Her <strong>name<\/strong><\/h2>/);
  assert.match(html, /<strong>bold<\/strong>, <em>slanted<\/em> and <code>a &lt; b<\/code>, snake_case_name\./);
  assert.match(html, /<ul><li>one<ul><li>inner<\/li><\/ul><\/li><li>two<\/li><\/ul>/);
  assert.match(html, /<ol start="1"><li>first<\/li><li>second<\/li><\/ol>/);
  assert.match(html, /<blockquote data-kind="warning"><p>Careful\.<\/p>/);
  assert.match(html, /<th>A<\/th>.*<td>1<\/td><td><code>x<\/code><\/td>/);
  assert.match(html, /fn main\(\) \{ &lt;b&gt;no&lt;\/b&gt; \}/);
  assert.match(html, /<a href="https:\/\/example\.com" title="https:\/\/example\.com">site<\/a> here bad/);
  assert.doesNotMatch(html, /<script|<iframe|javascript:|href="#/);
  // Odd text ends too.
  for (const text of ["", "- ", "|", "```", "> > > > > > x", "[![", "**", "<h1>", "1. a\n   - b\n\n   c\n2. d", "a\n\n\n<!-- x"]) show(text);
});

test("the plugins page shows the catalogue in the user's language", async () => {
  const code = readFileSync(path.join(source, "Plugins.tsx"), "utf8");
  const catalogue = JSON.parse(readFileSync(path.join(source, "../../../plugins/catalog.json"), "utf8"));
  const kinds = JSON.parse(readFileSync(path.join(source, "i18n", "en.json"), "utf8")).pluginsKindNames;
  for (const { id, kind, uses } of catalogue.plugins) {
    assert.ok(kind in kinds, id);
    for (const use of uses) for (const file of readdirSync(path.join(source, "i18n"))) {
      const texts = JSON.parse(readFileSync(path.join(source, "i18n", file), "utf8"));
      assert.ok(texts.pluginsUseNames[use], `${file} ${use}`);
      assert.deepEqual(Object.keys(texts.pluginsKindHints), Object.keys(kinds), file);
      assert.equal(texts.pluginsNeedsList.length, 4, file);
    }
  }
  assert.doesNotMatch(code, /dangerouslySetInnerHTML/);
});

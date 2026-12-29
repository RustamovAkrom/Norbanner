import { Fragment, useEffect, useState } from "react";
import type { ReactNode } from "react";

/** What a README needs from the page around it. */
export interface Reader {
  /** A picture as something the window may draw; it fails for the ones it may not. */
  picture: (link: string) => Promise<string>;
  open: (link: string) => void;
}

/**
 * GitHub's Markdown as elements. Nothing in the text becomes HTML: the few
 * tags READMEs use are read here, and the rest are left out.
 */
export function Markdown({ text, reader }: { text: string; reader: Reader }) {
  return <div className="markdown">{blocks(text.replace(/\r\n?/g, "\n").split("\n"), reader)}</div>;
}

function Picture({ link, alt, width, reader }: { link: string; alt: string; width?: number; reader: Reader }) {
  const [source, setSource] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let here = true;
    reader.picture(link).then((found) => { if (here) setSource(found); }, () => { if (here) setFailed(true); });
    return () => { here = false; };
  }, [link, reader]);
  // Badges and pictures kept elsewhere are left out.
  if (failed) return null;
  return source ? <img src={source} alt={alt} width={width} /> : <span className="markdown-picture" aria-hidden="true" />;
}

const attribute = (tag: string, name: string) =>
  new RegExp(`\\b${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, "i").exec(tag)?.slice(1).find((v) => v !== undefined);

const plain = (text: string) => text
  .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"").replace(/&#39;/g, "'")
  .replace(/&nbsp;/g, "\u00a0").replace(/&amp;/g, "&");

/** The marks inside of a line, the first that starts is read first. */
const MARKS: [RegExp, (m: RegExpExecArray, reader: Reader, inner: (t: string) => ReactNode) => ReactNode][] = [
  [/(`+)(.+?)\1(?!`)/, (m) => <code>{m[2].trim()}</code>],
  [/<!--[\s\S]*?-->/, () => null],
  [/!\[([^\]]*)\]\(\s*<?([^\s)>]+)>?(?:\s+"[^"]*")?\s*\)/, (m, reader) => <Picture link={m[2]} alt={m[1]} reader={reader} />],
  [/<img\b[^>]*>/i, (m, reader) => {
    const link = attribute(m[0], "src");
    const width = Number(attribute(m[0], "width"));
    return link ? <Picture link={link} alt={attribute(m[0], "alt") ?? ""} width={width > 0 ? width : undefined} reader={reader} /> : null;
  }],
  [/\[((?:!\[[^\]]*\]\([^)]*\)|[^\][])*)\]\(\s*<?([^\s)>]+)>?(?:\s+"[^"]*")?\s*\)/, (m, reader, inner) => <Link link={m[2]} reader={reader}>{inner(m[1])}</Link>],
  [/<a\b[^>]*>([\s\S]*?)<\/a>/i, (m, reader, inner) => <Link link={attribute(m[0], "href") ?? ""} reader={reader}>{inner(m[1])}</Link>],
  [/<(https:\/\/[^\s>]+)>/, (m, reader) => <Link link={m[1]} reader={reader}>{m[1]}</Link>],
  [/\bhttps:\/\/[^\s<>()"'`]+[^\s<>()"'`.,;:!?]/, (m, reader) => <Link link={m[0]} reader={reader}>{m[0]}</Link>],
  [/<br\s*\/?>/i, () => <br />],
  [/<kbd>([\s\S]*?)<\/kbd>/i, (m) => <kbd>{plain(m[1])}</kbd>],
  [/<(b|strong)>([\s\S]*?)<\/\1>/i, (m, _, inner) => <strong>{inner(m[2])}</strong>],
  [/<(i|em)>([\s\S]*?)<\/\1>/i, (m, _, inner) => <em>{inner(m[2])}</em>],
  [/\*\*(?=\S)([\s\S]*?\S)\*\*/, (m, _, inner) => <strong>{inner(m[1])}</strong>],
  [/(?<![\w*])\*(?=[^\s*])([^*]*[^\s*])\*(?!\*)/, (m, _, inner) => <em>{inner(m[1])}</em>],
  [/(?<!\w)_(?=[^\s_])([^_]*[^\s_])_(?!\w)/, (m, _, inner) => <em>{inner(m[1])}</em>],
  [/~~(?=\S)([\s\S]*?\S)~~/, (m, _, inner) => <s>{inner(m[1])}</s>],
  [/<\/?[a-z][^>]*>/i, () => null],
];

function Link({ link, reader, children }: { link: string; reader: Reader; children: ReactNode }) {
  // A place in the same page, or a kind of address that is never opened.
  if (!link || link.startsWith("#") || /^(?!https:)[a-z][\w+.-]*:/i.test(link)) return <>{children}</>;
  return <a href={link} title={link} onClick={(event) => { event.preventDefault(); reader.open(link); }}>{children}</a>;
}

function inline(text: string, reader: Reader, depth = 0): ReactNode {
  const out: ReactNode[] = [];
  let rest = text;
  while (rest !== "") {
    let first: [RegExpExecArray, (typeof MARKS)[number][1]] | null = null;
    if (depth < 6) {
      for (const [mark, make] of MARKS) {
        const found = mark.exec(rest);
        if (found && (first === null || found.index < first[0].index)) first = [found, make];
      }
    }
    if (!first) break;
    const [found, make] = first;
    if (found.index > 0) out.push(plain(rest.slice(0, found.index)));
    out.push(<Fragment key={out.length}>{make(found, reader, (t) => inline(t, reader, depth + 1))}</Fragment>);
    rest = rest.slice(found.index + found[0].length);
  }
  if (rest !== "") out.push(plain(rest));
  return out;
}

const ITEM = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/;
const RULE = /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/;
const HEADING = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const ROW = /^\s*\|.*\|\s*$/;
const FENCE = /^\s*(```+|~~~+)/;

const cells = (line: string) => line.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));

function blocks(lines: string[], reader: Reader, depth = 0): ReactNode[] {
  const out: ReactNode[] = [];
  const put = (node: ReactNode) => out.push(<Fragment key={out.length}>{node}</Fragment>);
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const fence = FENCE.exec(line);
    if (fence) {
      const code: string[] = [];
      for (i += 1; i < lines.length && !lines[i].trim().startsWith(fence[1]); i += 1) code.push(lines[i]);
      i += 1;
      put(<pre><code>{code.join("\n")}</code></pre>);
      continue;
    }
    if (line.trim() === "") { i += 1; continue; }
    if (/^\s*<!--/.test(line)) {
      while (i < lines.length && !lines[i].includes("-->")) i += 1;
      i += 1;
      continue;
    }
    if (RULE.test(line)) { put(<hr />); i += 1; continue; }
    const heading = HEADING.exec(line);
    if (heading) {
      put(title(heading[1].length, inline(heading[2], reader)));
      i += 1;
      continue;
    }
    if (/^\s*>/.test(line) && depth < 4) {
      const quoted: string[] = [];
      for (; i < lines.length && /^\s*>/.test(lines[i]); i += 1) quoted.push(lines[i].replace(/^\s*> ?/, ""));
      const kind = /^\[!(\w+)\]\s*$/.exec(quoted[0] ?? "")?.[1].toLowerCase();
      put(<blockquote data-kind={kind}>{blocks(kind ? quoted.slice(1) : quoted, reader, depth + 1)}</blockquote>);
      continue;
    }
    if (ROW.test(line) && /^\s*\|?[\s:|-]+\|?\s*$/.test(lines[i + 1] ?? "") && (lines[i + 1] ?? "").includes("-")) {
      const head = cells(line);
      const rows: string[][] = [];
      for (i += 2; i < lines.length && ROW.test(lines[i]); i += 1) rows.push(cells(lines[i]));
      put(<div className="markdown-table"><table>
        <thead><tr>{head.map((c, n) => <th key={n}>{inline(c, reader)}</th>)}</tr></thead>
        <tbody>{rows.map((row, n) => <tr key={n}>{head.map((_, m) => <td key={m}>{inline(row[m] ?? "", reader)}</td>)}</tr>)}</tbody>
      </table></div>);
      continue;
    }
    const item = ITEM.exec(line);
    if (item) {
      const [list, next] = listFrom(lines, i, reader, depth);
      put(list);
      i = next;
      continue;
    }
    // A heading or a centred part written as HTML.
    const tag = /^\s*<h([1-6])\b[^>]*>([\s\S]*)$/i.exec(line);
    if (tag) {
      let whole = tag[2];
      for (i += 1; !/<\/h[1-6]>/i.test(whole) && i < lines.length; i += 1) whole += ` ${lines[i]}`;
      const centred = /align\s*=\s*["']center/i.test(line);
      put(title(Number(tag[1]), inline(whole.replace(/<\/h[1-6]>[\s\S]*$/i, ""), reader), centred));
      continue;
    }
    const words: string[] = [];
    const start = i;
    for (; i < lines.length && lines[i].trim() !== ""; i += 1) {
      const other = [HEADING, RULE, FENCE, ITEM].some((r) => r.test(lines[i])) || /^\s*(>|<h[1-6]\b)/i.test(lines[i]) || ROW.test(lines[i]);
      if (i > start && other) break;
      words.push(lines[i].trim());
    }
    const centred = /^<(p|div)\b[^>]*align\s*=\s*["']center/i.test(words[0]);
    const inside = inline(words.join("\n"), reader);
    put(centred ? <p className="centred">{inside}</p> : <p>{inside}</p>);
  }
  return out;
}

function title(level: number, inside: ReactNode, centred = false) {
  const Tag = level <= 1 ? "h2" : level === 2 ? "h3" : "h4";
  return <Tag className={centred ? "centred" : undefined}>{inside}</Tag>;
}

function listFrom(lines: string[], from: number, reader: Reader, depth: number): [ReactNode, number] {
  const first = ITEM.exec(lines[from]);
  if (!first) return [null, from + 1];
  const indent = first[1].length;
  const ordered = first[2] !== undefined;
  const items: string[][] = [];
  let i = from;
  for (; i < lines.length; i += 1) {
    const found = ITEM.exec(lines[i]);
    const inset = /^\s*/.exec(lines[i])?.[0].length ?? 0;
    if (found && found[1].length <= indent + 1) {
      if (found[1].length < indent || (found[2] !== undefined) !== ordered) break;
      items.push([found[3]]);
    } else if (lines[i].trim() === "") {
      const next = lines[i + 1] ?? "";
      if (!/^\s{2,}\S/.test(next) && !ITEM.test(next)) break;
      items[items.length - 1].push("");
    } else if (inset > indent || lines[i - 1]?.trim() !== "") {
      items[items.length - 1].push(lines[i].slice(Math.min(inset, indent + 2)));
    } else break;
  }
  const inside = items.map((item, n) => {
    const [words, ...more] = item;
    // What follows the first line is its own only if it is a list or a part.
    const cut = more.findIndex((l) => l.trim() === "" || ITEM.test(l) || FENCE.test(l));
    const same = cut < 0 ? more : more.slice(0, cut);
    const rest = cut < 0 ? [] : more.slice(cut);
    const box = /^\[([ xX])\]\s+/.exec(words);
    return <li key={n} data-box={box ? (box[1] === " " ? "off" : "on") : undefined}>
      {inline([box ? words.slice(box[0].length) : words, ...same.map((l) => l.trim())].join(" "), reader)}
      {rest.length > 0 && depth < 4 ? blocks(rest, reader, depth + 1) : null}
    </li>;
  });
  return [ordered ? <ol start={Number(first[2])}>{inside}</ol> : <ul>{inside}</ul>, i];
}

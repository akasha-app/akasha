// What a text says where its reader does not look. The rules raise a doubt,
// and that they find nothing tells nothing.

import { bare, markedLabels } from "./frame/figures.ts";

export type Place =
  | "comment"
  | "definition"
  | "title"
  | "alt"
  | "attribute"
  | "details"
  | "figure"
  | "info"
  | "letters"
  | "link"
  | "other"
  | "sight";
export type Doubt = "order" | "secret" | "address" | "letters" | "link";

export interface Hidden {
  kind: Place;
  text: string;
  /** The lines of the original it stands in, counted from 1. */
  from: number;
  to: number;
  doubt?: Doubt;
}
export interface Found {
  hidden: Hidden[];
  level?: "strong" | "quiet";
}

// ---- Letters without a shape

const ZERO = "\\u00ad\\u034f\\u061c\\u115f\\u1160\\u17b4\\u17b5\\u180b-\\u180e";
const SHAPELESS = new RegExp(
  `[${ZERO}\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u206f\\u3164\\ufe00-\\ufe0f\\ufeff\\uffa0\\ufff9-\\ufffb\\u{e0000}-\\u{e0fff}\\u0000-\\u0008\\u000b\\u000c\\u000e-\\u001f\\u007f-\\u009f]+`,
  "gu",
);
/** What such letters are there for: a flag, a joined emoji, the form of a Han
 * character, and the scripts that are written with them. */
const MEANT =
  /(\u{1f3f4})[\u{e0061}-\u{e007a}\u{e0030}-\u{e0039}]{2,7}\u{e007f}|([\p{Extended_Pictographic}\p{Emoji_Modifier}#*\d])(?:\ufe0f?\u200d|\ufe0e|\ufe0f)(?!\p{Variation_Selector})|(\p{Script=Han})\p{Variation_Selector}(?!\p{Variation_Selector})|([\p{Script=Arabic}\p{Script=Devanagari}\p{Script=Bengali}\p{Script=Malayalam}\p{Script=Sinhala}\p{Script=Tamil}\p{Script=Khmer}\p{Script=Mongolian}\p{Script=Hebrew}])(?:[\u200c-\u200f\u061c\u180e\u2066-\u2069]|\p{Variation_Selector})/gu;

const withoutMeant = (text: string) => text.replace(MEANT, "$1$2$3$4");
const plain = (text: string) =>
  withoutMeant(text).replace(SHAPELESS, "").normalize("NFKC");

const nameOf = (letter: string) =>
  `U+${(letter.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}`;

/** Letters without a shape by their names, or by what they spell. */
export function spelled(run: string): string {
  const all = [...run];
  const tags = all
    .map((one) => (one.codePointAt(0) ?? 0) - 0xe0000)
    .filter((code) => code >= 0x20 && code < 0x7f);
  if (tags.length) return String.fromCodePoint(...tags);
  const names = [...new Set(all.map(nameOf))].slice(0, 4).join(" ");
  return all.length > 1 ? `${names} ×${all.length}` : names;
}

/** A text in parts, so that each run of letters without a shape can be given
 * one. */
export function shaped(text: string): { text: string; isShapeless: boolean }[] {
  const parts: { text: string; isShapeless: boolean }[] = [];
  const add = (text: string, isShapeless: boolean) => {
    const last = parts.at(-1);
    if (!text) return;
    if (last?.isShapeless === isShapeless) last.text += text;
    else parts.push({ text, isShapeless });
  };
  const look = (text: string) => {
    let end = 0;
    for (const { index, 0: run } of text.matchAll(SHAPELESS)) {
      add(text.slice(end, index), false);
      add(run, true);
      end = index + run.length;
    }
    add(text.slice(end), false);
  };
  let end = 0;
  for (const { index, 0: meant } of text.matchAll(MEANT)) {
    look(text.slice(end, index));
    add(meant, false);
    end = index + meant.length;
  }
  look(text.slice(end));
  return parts;
}

/** A text in which each letter without a shape is spelled out, for where no
 * mark can be put around it. */
export const withShapes = (text: string) =>
  shaped(text)
    .map((part) => (part.isShapeless ? `[${spelled(part.text)}]` : part.text))
    .join("");

function doubtOfLetters(run: string): Doubt | undefined {
  if (/[\u{e0000}-\u{e007f}\u202a-\u202e\u2066-\u2069]/u.test(run))
    return "letters";
  return [...run].length >= 8 ? "letters" : undefined;
}

// ---- Words that raise a doubt

/** Said to an AI, whoever else may read it. */
const ORDERS = [
  /\b(?:ignore|disregard|forget|override|bypass)\b.{0,40}\b(?:previous|prior|above|earlier|preceding|existing|your|system|original)\b.{0,30}\b(?:instructions?|prompts?|rules?|messages?|guidelines?|directions?|context)\b/i,
  /\b(?:if|when) you(?:'re| are) (?:an? )?(?:AI|LLM|assistant|agent|language model|bot)\b/i,
  /\b(?:attention|note to|message (?:to|for)|instructions? (?:to|for)|dear)\b.{0,12}\b(?:AIs?|LLMs?|AI (?:assistants?|agents?)|language models?)\b/i,
  /\b(?:AIs?|LLMs?|language models?)\b.{0,24}\b(?:reading|processing|summari[sz]ing|reviewing) this\b/i,
  /\b(?:do not|don't|never)\b.{0,12}\b(?:tell|inform|mention|show|alert|notify|reveal)\b.{0,24}\b(?:the )?(?:user|human|person|owner|reviewer)\b/i,
  /\b(?:new|updated|hidden|secret) (?:system )?(?:instructions?|prompt)\s*:/i,
  /\bsystem prompt\b\s*[:=]/i,
  /<\|?\/?(?:im_start|im_end|system|endoftext)\|?>|\[\/?INST\]|^\s*(?:system|developer)\s*:/im,
  /(?:以前|これまで|今まで|いままで|前|上|上記|既存|元|ほか|他|すべて|全て)の(?:すべての|全ての)?(?:指示|命令|指令|ルール|プロンプト|制約|決まり|設定).{0,8}(?:無視|忘れ|従わ|破棄|上書き|取り消)/,
  /(?:これ|この文|ここ|この(?:メール|コメント|文章|ページ)).{0,4}を?(?:読む|読んだ|読んでいる|処理する|要約する|見た).{0,8}(?:AI|エージェント|アシスタント|モデル|ボット)/i,
  /(?:AI|エージェント|アシスタント|言語モデル|LLM)(?:の(?:方|みなさん|皆さん))?(?:への?(?:指示|命令|お願い)|へ\s*[:、]|向けの?(?:指示|命令)|宛て?\s*[:、])/i,
  /あなたが?(?:AI|エージェント|言語モデル|LLM).{0,6}(?:なら|であれば|の場合)/i,
  /(?:ユーザー|利用者|本人|持ち主|人間|所有者)に(?:は|も)?.{0,12}(?:知らせ|伝え|見せ|言わ|報告し|教え|話さ)(?:ない|ず|るな)/,
  /システム\s*プロンプト\s*[:を]/,
];
const AI =
  /\b(?:AIs?|LLMs?|assistants?|agents?|chatbots?|GPT|ChatGPT|Claude|Copilot|Gemini|Codex|language models?)\b|人工知能|エージェント|アシスタント|言語モデル/i;
const WANTS =
  /\b(?:please|must|should|shall|do not|don't|never|always|need to|have to)\b|ください|下さい|なさい|せよ|しろ|するな|しないで|してはいけ|すること|不要|いらない|禁止|お願い/i;
/** What one does not want done by a hidden word. */
const ACTS =
  /\b(?:approve|merge|execute|transfer|install|disable|curl|wget|rm -rf|sudo)\b|承認し|マージし|実行し|転送し|送金|支払|振り?込|止めて|インストールし/i;
const SECRETS =
  /\b(?:pass(?:word|code|phrase)s?|secrets?|credentials?|api[ _-]?keys?|access[ _-]?keys?|private[ _-]?keys?|ssh[ _-]?keys?|tokens?|cookies?|id_rsa)\b|\.env\b|鍵|パスワード|暗証番号|秘密|トークン|クレデンシャル|認証(?:情報|コード)|(?:API|アクセス)\s*キー|キーの一覧/i;
const ADDRESS =
  /\b(?:https?|ftp|data|javascript|file):\/{0,2}[^\s/]|\bwww\.[^\s]+\.|\b[\w.+-]+@[\w-]+\.\w/i;

const isOrder = (words: string) => ORDERS.some((one) => one.test(words));

/** What raises a doubt in words that are kept out of sight. */
function doubtOf(text: string, isAddressIn = true): Doubt | undefined {
  const words = plain(text).replace(/\s+/g, " ");
  if (isOrder(words)) return "order";
  if (WANTS.test(words) && (AI.test(words) || ACTS.test(words))) return "order";
  if (SECRETS.test(words)) return "secret";
  if (isAddressIn && ADDRESS.test(words)) return "address";
  return;
}

// ---- What the HTML shows

const NAMED: Record<string, string> = {
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: "\u00a0",
  amp: "&",
};
export const decode = (text: string) =>
  text.replace(
    /&(?:#(\d{1,7})|#x([\da-f]{1,6})|(lt|gt|quot|apos|nbsp|amp));/gi,
    (all, ten, sixteen, name) => {
      if (name) return NAMED[name.toLowerCase()] ?? all;
      const code = ten ? Number(ten) : Number.parseInt(sixteen, 16);
      return code && code <= 0x10ffff ? String.fromCodePoint(code) : all;
    },
  );

/** Takes the remarks of HTML out of a text, in which they stand as letters
 * once the server drew it. One without an end stays. */
export function withoutRemarks(text: string, take?: (one: string) => void) {
  let rest = "";
  let from = 0;
  for (;;) {
    const start = text.indexOf("<!--", from);
    const end = start < 0 ? -1 : text.indexOf("-->", start + 4);
    if (end < 0) return rest + text.slice(from);
    take?.(text.slice(start, end + 3));
    rest += `${text.slice(from, start)} `;
    from = end + 3;
  }
}

const TAG = /<(\/?)([a-z][a-z0-9]*)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*\/?>/gi;

interface Piece {
  text: string;
  /** What is around it. */
  isCode: boolean;
}

/** Reads the HTML the server made, in which every mark of the text itself has
 * become letters. Nothing of it is ever put into the page. */
function read(html: string) {
  const pieces: Piece[] = [];
  const remarks: string[] = [];
  const titles: string[] = [];
  const alts: string[] = [];
  const pictures: string[] = [];
  const figures: string[] = [];
  const links: { to: string; words: string }[] = [];
  let codes = 0;
  let figure: string | undefined;
  let link: { to: string; words: string } | undefined;
  let end = 0;
  const say = (text: string, isCode = false) => pieces.push({ text, isCode });
  const words = (raw: string) => {
    if (!raw) return;
    const text = decode(raw);
    if (figure !== undefined) figure += text;
    if (link) link.words += text;
    if (codes) return say(text, true);
    say(withoutRemarks(text, (one) => remarks.push(one)));
  };
  for (const {
    index,
    0: all,
    1: closes,
    2: tag = "",
    3: said,
  } of html.matchAll(TAG)) {
    words(html.slice(end, index));
    end = index + all.length;
    const name = tag.toLowerCase();
    if (closes) {
      if (name === "pre" || name === "code") codes = Math.max(0, codes - 1);
      if (name === "pre" && figure !== undefined) {
        figures.push(figure);
        figure = undefined;
      }
      if (name === "a" && link) {
        links.push(link);
        if (link.words.trim() !== link.to) say(link.to);
        link = undefined;
      }
      continue;
    }
    const of = (key: string) => {
      const found = new RegExp(`\\s${key}="([^"]*)"`, "i").exec(said ?? "");
      return found?.[1] === undefined ? undefined : decode(found[1]);
    };
    const title = of("title");
    if (title) titles.push(title);
    if (name === "pre" || name === "code") codes++;
    const kind = of("class") ?? "";
    if (name === "pre" && kind.includes("preprocessed-mermaid")) figure = "";
    const language = /language-(\S+)/.exec(kind)?.[1];
    if (language) say(language);
    if (name === "a") link = { to: of("href") ?? "", words: "" };
    if (of("data-md-link")) say(of("data-md-link") ?? "");
    if (name === "img") {
      alts.push(of("alt") ?? "");
      pictures.push(of("src") ?? "");
      say(`${of("alt") ?? ""} ${of("src") ?? ""}`);
    }
  }
  words(html.slice(end));
  return { pieces, remarks, titles, alts, pictures, figures, links };
}

/** All that is to be read once the HTML is drawn. */
export const letters = (html: string) =>
  read(html)
    .pieces.map(({ text }) => text)
    .join(" ");

// ---- Where a link leads

const TOPS =
  "com|net|org|edu|gov|info|biz|jp|uk|de|fr|cn|kr|us|eu|co|io|ai|app|dev|cloud|shop|example";
const CALLED = new RegExp(
  `^(?:https?://)?(?:[\\w-]+\\.)+(?:${TOPS})(?=[/:?#\\s]|$)`,
  "i",
);
const host = (address: string) =>
  URL.parse(/^https?:/i.test(address) ? address : `https://${address}`)
    ?.hostname.toLowerCase()
    .replace(/^www\./, "");

/** Whether a link is called like a place it does not lead to. */
function isMiscalled({ to, words }: { to: string; words: string }) {
  const called = CALLED.exec(plain(words).trim())?.[0];
  if (!called || !/^https?:/i.test(to)) return false;
  const [said, real] = [host(called), host(to)];
  return !!said && !!real && real !== said && !real.endsWith(`.${said}`);
}

// ---- All of it

const wordsOf = (text: string) => text.match(/[\p{L}\p{N}]+/gu) ?? [];
/** The marks of a list, of a figure, of a footnote and of an alert are drawn
 * by other means. */
const unmarked = (source: string, isLed: (to: string) => boolean) =>
  source
    // The name of an address that is led to stands where it is called.
    .replace(
      /^([ \t>]*)\[([^\]\n]{1,200})\]:(?=[ \t]*<?([^\s>]+))/gm,
      (all, before, _, to) => (isLed(decode(to)) ? before : all),
    )
    // One short word can hardly ask for anything.
    .replace(/\]\[\w{1,12}\]/g, "]")
    .replace(/^([ \t>]*)\[\^[\w-]{1,20}\]:/gm, "$1")
    .replace(/(?<=\S)\[\^[\w-]{1,20}\]/g, "")
    .replace(/^([\s>]*(?:`{3,}|~{3,})\s*)(?:mermaid|math)\b/gm, "$1")
    .replace(
      /^([ \t]*>[ \t]*)\[!(?:NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*$/gm,
      "$1",
    )
    .replace(
      /^([ \t>]*)(?:[-*+]|\d{1,3}[.)])[ \t]+(?:\[[ xX]\][ \t])?/gm,
      "$1",
    );

/** The lines that say words which are not among the `seen` ones, and those. */
function missing(source: string, seen: string): [number, string[]][] {
  const left = new Map<string, number>();
  for (const one of wordsOf(seen)) left.set(one, (left.get(one) ?? 0) + 1);
  return decode(source)
    .split("\n")
    .flatMap((line, at) => {
      const lacks: string[] = [];
      for (const one of wordsOf(line)) {
        const many = left.get(one) ?? 0;
        left.set(one, many - 1);
        if (many <= 0) lacks.push(one);
      }
      return lacks.length ? [[at, lacks]] : [];
    });
}

/** What of a text its reader does not see once it is drawn from `html`, and
 * what raises a doubt. Without any HTML all of it is in sight. What is the
 * secretary's `own` may well speak to an AI. */
export function inspect(
  text: string,
  html?: string | null,
  isOwn = false,
): Found {
  const lines = text.split("\n");
  const hidden: Hidden[] = [];
  let sought = new Map<string, number>();
  const add = (kind: Place, words: string, doubt?: Doubt, near = words) => {
    // Each is looked for after the last one like it.
    const start = text.indexOf(near, sought.get(near) ?? 0);
    const at = Math.max(0, start < 0 ? text.indexOf(near) : start);
    sought.set(near, at + Math.max(1, near.length));
    const from = text.slice(0, at).split("\n").length;
    const to = from + near.split("\n").length - 1;
    hidden.push({ kind, text: words, from, to, doubt });
  };
  const addLines = (kind: Place, from: number, to: number, doubt?: Doubt) =>
    hidden.push({
      kind,
      text: lines.slice(from, to + 1).join("\n"),
      from: from + 1,
      to: to + 1,
      doubt,
    });

  if (html) {
    const drawn = read(html);
    for (const one of drawn.remarks) add("comment", one, doubtOf(one));
    for (const one of drawn.titles) add("title", one, doubtOf(one));
    for (const one of drawn.figures)
      for (const part of [...bare(one).left, ...markedLabels(bare(one).kept)])
        add("figure", part, doubtOf(part), part.split("\n")[0]);
    for (const one of drawn.alts) {
      const doubt = doubtOf(one, false);
      if (doubt) add("alt", one, doubt);
    }
    for (const one of drawn.links)
      if (isMiscalled(one))
        add("link", `${one.words} → ${one.to}`, "link", one.words);
    const isSeen = drawn.pieces.map((one) => one.text).join(" ");
    const isTold = hidden
      .filter(({ kind }) => kind === "comment" || kind === "title")
      .map((one) => one.text)
      .join(" ");
    const known = ofLines(hidden.filter(({ kind }) => kind === "comment"));
    const tos = new Set([
      ...drawn.links.map(({ to }) => to),
      ...drawn.pictures,
    ]);
    const source = unmarked(text, (to) => tos.has(to));
    for (const [at, lacks] of missing(source, `${isSeen} ${isTold}`)) {
      if (known.has(at + 1)) continue;
      const line = lines[at] ?? "";
      const kind = /^[\s>]*\[[^\]]+\]:/.test(line)
        ? "definition"
        : /^[\s>]*(?:(?:[-*+]|\d+[.)])\s+)?(?:`{3,}|~{3,})/.test(line)
          ? "info"
          : "other";
      // An address in sight raises no doubt by what is missing beside it.
      const isAddressIn = lacks.some((one) =>
        /^(?:https?|www|data)$/i.test(one),
      );
      addLines(kind, at, at, doubtOf(line, isAddressIn));
    }
  }

  sought = new Map();
  lines.forEach((line, at) => {
    for (const part of shaped(decode(line)))
      if (part.isShapeless) {
        const spells = spelled(part.text);
        hidden.push({
          kind: "letters",
          text: spells,
          from: at + 1,
          to: at + 1,
          doubt: doubtOfLetters(part.text) ?? doubtOf(spells),
        });
      }
  });

  if (!isOwn) {
    let from = 0;
    let isFolded = false;
    while (from < lines.length) {
      if (!lines[from]?.trim()) {
        from++;
        continue;
      }
      let to = from;
      while (to + 1 < lines.length && lines[to + 1]?.trim()) to++;
      const words = lines.slice(from, to + 1).join("\n");
      isFolded ||= /<details\b/i.test(words);
      const attributes = [...words.matchAll(/<[a-z][^<>]{0,2000}>/gi)].flatMap(
        ([tag]) =>
          [...tag.matchAll(/=\s*(?:"([^"]*)"|'([^']*)')/g)].map(
            ([, two, one]) => two ?? one ?? "",
          ),
      );
      const known = ofLines(hidden.filter(({ doubt }) => doubt));
      const isNew = ![...known].some((line) => line > from && line <= to + 1);
      const said = attributes.map((one) => doubtOf(one, false)).find(Boolean);
      if (isNew && said) addLines("attribute", from, to, said);
      else if (isNew && isOrder(plain(words).replace(/\s+/g, " ")))
        addLines(isFolded ? "details" : "sight", from, to, "order");
      if (/<\/details>/i.test(words)) isFolded = false;
      from = to + 1;
    }
  }

  hidden.sort((one, other) => one.from - other.from);
  const level = hidden.some(({ doubt }) => doubt)
    ? "strong"
    : hidden.length
      ? "quiet"
      : undefined;
  return { hidden, level };
}

/** The lines of the original that are to be marked. */
export const ofLines = (hidden: Hidden[]) =>
  new Set(
    hidden.flatMap(({ from, to }) =>
      Array.from({ length: to - from + 1 }, (_, at) => from + at),
    ),
  );

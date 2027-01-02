// Diagrams and formulas that others wrote. What draws them would also follow
// the settings, links and pictures they name, and leave out their remarks.

/** What Arto hands over to draw Mermaid's syntax with. */
export interface Draws {
  render: (source: string, options?: object) => { svg: string };
}
/** What Arto hands over to set TeX with. */
export interface Sets {
  renderToString: (tex: string, options?: object) => string;
}

export interface Drawn {
  svg: string;
  /** Whether its source says something that is not to be read in it. */
  hides: boolean;
  /** Whether that is so of what was left to be drawn, or of anything in what
   * goes out. */
  misses: boolean;
}

/** Drawing cannot be broken off, so what would take long is never begun. */
const LONGEST_DIAGRAM = 20_000;
const MOST_EDGES = 500;
const LARGEST_DRAWING = 1_000_000;
const LONGEST_FORMULA = 1_000;

const words = (text: string) => text.match(/[\p{L}\p{N}]+/gu) ?? [];

/** The kinds in which these words begin a line about the looks or a way out.
 * Elsewhere they are the words of a node. */
const STYLED =
  /^\s*(?:flowchart|graph|stateDiagram|classDiagram|erDiagram|requirementDiagram|block|swimlane|sequenceDiagram|C4\w*|usecase)/;
const STYLES =
  /^\s*(?:style|classDef|linkStyle|cssClass|Update(?:Element|Rel|Boundary)Style|click|callback|links?|properties|details)\b/;
/** Colours and widths, which say nothing by being left out. */
const MERE_LOOKS =
  /^\s*(?:(?:style|linkStyle|classDef)\s+[\w,-]{1,24}\s+(?:(?:fill|stroke|color|stroke-width|stroke-dasharray|font-weight|font-size|opacity|rx|ry)\s*:\s*[#\w. ]{1,16}[,;]?\s*)+|(?:class|cssClass)\s+["\w,]{1,40}\s+\w{1,24};?\s*)$/;

/** What of a diagram is drawn, and what is left out that says anything. */
export function bare(source: string): { kept: string; left: string[] } {
  const left: string[] = [];
  const drop = (part: string) => {
    left.push(part.trim());
    return "";
  };
  const text = source
    .replaceAll("\r\n", "\n")
    .replace(/^\s*---[^\S\n]*\n[\s\S]*?\n\s*---[^\S\n]*(?:\n|$)/, drop)
    .replace(/%%\{[\s\S]*?\}%%/g, drop)
    .replace(/^\s*accDescr\s*\{[\s\S]*?\}/gm, drop);
  const isStyled = STYLED.test(text);
  const isOfClasses = /^\s*classDiagram/.test(text);
  const kept = text.split("\n").filter((line) => {
    if (/^\s*%%/.test(line)) {
      if (words(line).length) drop(line);
      return false;
    }
    if (/^\s*acc(?:Title|Descr)\b/.test(line)) return !!drop(line);
    const isOfLooks =
      STYLES.test(line) || (!isOfClasses && /^\s*class\s/.test(line));
    if (!isStyled || !isOfLooks) return true;
    if (!MERE_LOOKS.test(line)) drop(line);
    return false;
  });
  return { kept: kept.join("\n"), left };
}

/** The labels that name an address or hold marks of HTML, of which a drawing
 * shows less. */
export const markedLabels = (source: string) =>
  (source.match(LABELS) ?? []).filter((label) =>
    /<\w|https?:/i.test(label.replace(BREAKS, "")),
  );

const unquote = (text: string) =>
  text
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&#39;", "'")
    .replaceAll("&amp;", "&");

/** The letters one sees in a drawing, without the breaks it puts in them. */
const lettersOf = (svg: string) =>
  words(
    unquote(
      svg
        .replace(/<(title|desc|style)\b[\s\S]*?<\/\1>/g, "")
        .replace(/<[^>]*>/g, ""),
    ),
  ).join("");

const LABELS =
  /"[^"]*"|\|[^|\n]*\||\[[^\]\n]*\]|\([^)\n]*\)|(?<!@)\{[^}\n]*\}/g;
const BREAKS = /<br\s*\/?>|<\/?[bi]>|[#&]\w+;/gi;

/** Whether a word of the source is nowhere in the drawing. The names of the
 * parts and the words of the syntax are not in any, so they count only where
 * `goesOut`: whoever gets the source may read them. */
function isMissing(source: string, drawn: string, goesOut: boolean) {
  const isSeen = (word: string) => drawn.includes(word);
  const isSyntax = goesOut
    ? (word: string) =>
        /^[\x20-\x7e]{1,3}$/.test(word) ||
        /^(?:flowchart|graph|subgraph|direction|sequenceDiagram|participant|actor|loop|else|note|over|left|right|activate|deactivate|autonumber|stateDiagram|state|classDiagram|class|erDiagram|title|gantt|section|dateFormat|axisFormat|mindmap|timeline)$/i.test(
          word,
        )
    : (word: string) => /^[\x20-\x7e]+$/.test(word);
  const labels = (source.match(LABELS) ?? []).flatMap((label) =>
    words(label.replace(BREAKS, " ")),
  );
  const others = words(source.replace(LABELS, " "));
  return !(
    labels.every((word) => isSeen(word)) &&
    others.every((word) => isSyntax(word) || isSeen(word))
  );
}

/** A diagram without its own settings, links, pictures and remarks. Nothing
 * where it is too large or broken. */
export function drawDiagram(
  by: Draws,
  source: string,
  options: object,
  goesOut: boolean,
): Drawn | undefined {
  if (source.length > LONGEST_DIAGRAM) return;
  const { kept, left } = bare(source);
  try {
    const { svg } = by.render(kept, {
      ...options,
      links: false,
      images: false,
      icons: undefined,
      math: undefined,
      limit: LONGEST_DIAGRAM,
      maxEdges: MOST_EDGES,
      outputLimit: LARGEST_DRAWING,
    });
    if (/<(?:a|image|script|foreignObject)\b/i.test(svg)) return;
    const isLeft = left.length > 0;
    const misses =
      (goesOut && isLeft) || isMissing(kept, lettersOf(svg), goesOut);
    return { svg, misses, hides: misses || isLeft };
  } catch {
    return;
  }
}

/** Two signs of money, or of a shell, have words between them. */
export const isFormula = (tex: string) =>
  !/^\s*[A-Z]{2}[A-Z0-9_]*\/?\s*$|\/\s*$/.test(tex) &&
  (/[\\^_=<>]/.test(tex) || /^\s*\d*\s*[A-Za-z]'?\s*$/.test(tex));

/** What sets letters out of sight, in another colour or over others. */
const TWISTED =
  /<(?:mphantom|mpadded|menclose|mglyph|maction|a|img)\b|\b(?:mathcolor|mathbackground|mathsize|href|scriptlevel|style)=/;
const NAMES_ITS_OWN =
  /\\(?:[gex]?def|let|futurelet|global|(?:re)?newcommand|providecommand)(?![A-Za-z])/;

/** A formula as MathML. Nothing where it could say other than its source. */
export function drawFormula(
  by: Sets,
  tex: string,
  isBlock: boolean,
): string | undefined {
  if (tex.length > LONGEST_FORMULA) return;
  if (/(?<!\\)%/.test(tex) || NAMES_ITS_OWN.test(tex)) return;
  try {
    const set = by
      .renderToString(tex, {
        displayMode: isBlock,
        output: "mathml",
        throwOnError: true,
        strict: "ignore",
        trust: false,
        maxExpand: 200,
      })
      .replace(/<annotation\b[\s\S]*?<\/annotation>/g, "");
    const widest = Math.max(
      0,
      ...[...set.matchAll(/width="(-?[\d.]+)em"/g)].map(([, em]) =>
        Math.abs(Number(em)),
      ),
    );
    return TWISTED.test(set) || widest > 2 ? undefined : set;
  } catch {
    return;
  }
}

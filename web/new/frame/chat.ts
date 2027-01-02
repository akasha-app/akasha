import "./chat.css";
import type { ChatClient, ChatConnection } from "@adroit-app/chat-core";
import { defaultToolRenderer } from "@adroit-app/chat-ui";
import * as libraries from "@arto-app/markdown/libraries";
import { type Look, wear } from "../../src/look.ts";
import type { Entry } from "../../src/records.ts";
import { inspect } from "../hidden.ts";
import { listener, translator } from "./acp.ts";
import { type Draws, drawDiagram, drawFormula, isFormula } from "./figures.ts";
import links from "./links.css?inline";
import { begin, listen, onShade, say, shade } from "./outside.ts";
import type { ChatShows } from "./protocol.ts";
import { unmarked } from "./tools.ts";

/** Whether the words of an entry outlive being drawn, by the HTML the server
 * made of them. What it made none of has no marks to be drawn. The chat names
 * no address where a picture would be. */
const isWhole = ({ html }: Entry, text: string) =>
  !html ||
  !(
    html.includes("<img") ||
    inspect(text, html, true).hidden.some(({ kind }) => kind !== "link")
  );

const asSource = (source: string) => {
  const box = document.createElement("code");
  box.textContent = source;
  return box.outerHTML;
};
// The chat finds what draws for it here, and puts what comes back in itself.
Object.assign(window, {
  ArtoRenderer: {
    ...libraries,
    provideMermaid: (by: Draws) =>
      libraries.provideMermaid({
        render: (source: string, options: object) => ({
          svg: drawDiagram(by, source, options, false)?.svg ?? asSource(source),
        }),
      } as libraries.MermaidLibrary),
    provideKatex: (by: libraries.KatexLibrary) =>
      libraries.provideKatex({
        ...by,
        renderToString: (tex: string, how?: { displayMode?: boolean }) => {
          const isBlock = !!how?.displayMode;
          const sign = isBlock ? "$$" : "$";
          return (
            ((isBlock || isFormula(tex)) && drawFormula(by, tex, isBlock)) ||
            asSource(`${sign}${tex}${sign}`)
          );
        },
      }),
  },
});

type Chat = HTMLElementTagNameMap["adroit-chat"];

const nothing = () => Promise.reject(new Error("This run takes no prompt."));

/** A run that is only looked at. Nothing leads from here to the agent. */
class Telling implements ChatConnection {
  readonly sessionId: string;
  #client: ChatClient | undefined;
  readonly isRaw: boolean;
  #translate: ReturnType<typeof translator>;
  #news = listener();
  #isBegun = false;
  #entries: Entry[] = [];
  /** What the chat calls each entry. A result stands with its tool. */
  readonly ids = new Map<number, string>();

  constructor(run: number, isRaw: boolean) {
    this.sessionId = String(run);
    this.isRaw = isRaw;
    this.#translate = translator(isWhole, isRaw);
  }

  prompt = nothing;
  cancel = nothing;

  connect(client: ChatClient) {
    this.#client = client;
    this.#translate = translator(isWhole, this.isRaw);
    this.#news = listener();
    this.#isBegun = false;
    this.#catchUp();
    return () => {
      this.#client = undefined;
    };
  }

  #update(update: Parameters<ChatClient["sessionUpdate"]>[0]["update"]) {
    this.#client?.sessionUpdate({ sessionId: this.sessionId, update });
  }

  /** The chat connects some time after it is put in the page, so what is told
   * before that is kept for it. */
  tell(entries: Entry[]) {
    this.#entries = entries;
    this.#catchUp();
  }

  #catchUp() {
    if (!this.#client) return;
    const [first] = this.#entries;
    if (first && !this.#isBegun)
      this.#update({
        sessionUpdate: "state_update",
        state: "running",
        _meta: { acpAdapter: { at: Date.parse(first.at) } },
      });
    this.#isBegun ||= !!first;
    for (const entry of this.#news(this.#entries))
      for (const update of this.#translate(entry)) {
        const id =
          "messageId" in update
            ? update.messageId
            : "toolCallId" in update && update.toolCallId;
        if (typeof id === "string") this.ids.set(entry.n, id);
        this.#update(update);
      }
  }
}

/** How tall the chat would be with nothing of it out of sight. The chat scrolls
 * a part of itself, so its own height tells only what it was given. */
function tellHeight(root: ShadowRoot) {
  const scroller = root.querySelector(".parts");
  const inner = root.querySelector(".parts-inner");
  if (!scroller || !inner) return;
  const tell = () => {
    const { paddingTop, paddingBottom } = getComputedStyle(scroller);
    const around = innerHeight - scroller.clientHeight;
    const within =
      inner.getBoundingClientRect().height +
      Number.parseFloat(paddingTop) +
      Number.parseFloat(paddingBottom);
    say({ says: "height", height: Math.ceil(around + within) });
  };
  const sizes = new ResizeObserver(tell);
  sizes.observe(scroller);
  sizes.observe(inner);
}

const SCROLLER = ".parts";
const PARTS = ".parts-inner > *";
/** So close to the end counts as there. */
const AT_END = 8;

/** The part one reads, and how far it reaches above what is seen. Whoever is at
 * the end reads on from there, where the chat leads by itself. */
function partRead(root: Element | ShadowRoot) {
  const scroller = root.querySelector(SCROLLER);
  if (!scroller) return;
  const { scrollTop, clientHeight, scrollHeight } = scroller;
  if (scrollTop + clientHeight >= scrollHeight - AT_END) return;
  const { top } = scroller.getBoundingClientRect();
  const parts = [...root.querySelectorAll(PARTS)];
  const at = parts.findIndex(
    (part) => part.getBoundingClientRect().bottom > top + 8,
  );
  const part = parts[at];
  return part && { at, above: top - part.getBoundingClientRect().top };
}

/** Goes back to the part that was read, once it is there and its height has
 * settled. The same part is higher or lower than it was. */
function readOn(
  root: ShadowRoot,
  { at, above }: { at: number; above: number },
  left = 30,
) {
  const scroller = root.querySelector(SCROLLER);
  const part = root.querySelectorAll(PARTS)[at];
  if (scroller && part) {
    const { top, height } = part.getBoundingClientRect();
    scroller.scrollTop +=
      top - scroller.getBoundingClientRect().top + Math.min(above, height / 2);
  }
  if (left) requestAnimationFrame(() => readOn(root, { at, above }, left - 1));
}

/** Goes to an entry and marks it. The chat draws the last part of a long run
 * alone until it is asked for more. */
async function seek(chat: Chat, id: string, left = 40) {
  const root = chat.renderRoot;
  if (!(root instanceof ShadowRoot)) return;
  if (!(await chat.showEntry(id))) {
    if (left) requestAnimationFrame(() => void seek(chat, id, left - 1));
    return;
  }
  const named = CSS.escape(id);
  const entry = root.querySelector<HTMLElement>(
    `.parts-inner :is([data-entry="${named}"], [data-at="${named}"])`,
  );
  const part = entry?.closest(PARTS);
  if (!entry || !part) return;
  for (const one of root.querySelectorAll("[data-sought]"))
    one.removeAttribute("data-sought");
  // The chat writes the classes anew when it opens one.
  part.setAttribute("data-sought", "");
  // What is over is folded, and has no words then.
  const fold = '[aria-expanded="false"], details:not([open]) > summary';
  (
    entry.querySelector<HTMLElement>(fold) ??
    part.querySelector<HTMLElement>(fold)
  )?.click();
  const at = [...root.querySelectorAll(PARTS)].indexOf(part);
  readOn(root, { at, above: -12 });
}

// It could not copy anything from a frame without an origin.
const ways = new CSSStyleSheet();
ways.replaceSync(
  `${links} .copy-button { display: none !important; } [data-sought] { border-radius: 6px; outline: 2px solid var(--wait); outline-offset: 4px; }`,
);

let chat: Chat | undefined;
let telling: Telling | undefined;
let run: number | undefined;
let seeks = 0;
let look: Look = "";
const foot = document.createElement("p");
foot.slot = "composer";

const paint = () => {
  wear(look);
  if (chat) chat.theme = shade(look);
};

begin();
onShade(paint);
listen<ChatShows>((told) => {
  look = told.look;
  foot.textContent = told.foot;
  if (run !== told.run || telling?.isRaw !== told.isRaw) {
    const read =
      run === told.run && chat?.renderRoot
        ? partRead(chat.renderRoot as ShadowRoot)
        : undefined;
    run = told.run;
    chat?.remove();
    telling = new Telling(told.run, told.isRaw);
    chat = document.createElement("adroit-chat");
    chat.toolRenderer = unmarked(defaultToolRenderer);
    chat.markdown = {
      mermaid: true,
      highlight: "common",
      math: true,
      rawHtml: "escape",
      // It would come with a button of its own.
      svg: false,
    };
    // The address is shown in the page before anything opens.
    chat.openLink = (to) => {
      say({ says: "open", to });
      return true;
    };
    // It would be shown large with buttons that do nothing here.
    chat.openImage = () => true;
    chat.append(foot);
    chat.connection = telling;
    document.body.append(chat);
    const { updateComplete, renderRoot } = chat;
    void updateComplete.then(() => {
      if (!(renderRoot instanceof ShadowRoot)) return;
      renderRoot.adoptedStyleSheets.push(ways);
      tellHeight(renderRoot);
      if (read) readOn(renderRoot, read);
    });
  }
  paint();
  telling?.tell(told.entries);
  if (told.seeks !== seeks) {
    seeks = told.seeks;
    const { sought } = told;
    const [shown, of] = [chat, telling];
    void shown?.updateComplete.then(() => {
      const id = sought === undefined ? undefined : of?.ids.get(sought);
      if (id) void seek(shown, id);
    });
  }
});

import type { JSX } from "@solidjs/web";
import {
  createEffect,
  createMemo,
  createSignal,
  flush,
  onCleanup,
  Show,
} from "solid-js";
import { Modal } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import { look } from "../src/look.ts";
import { type Heading, type Lead, listed, withoutTitle } from "./archive.ts";
import { isMarked } from "./body.ts";
import { Caution, Original } from "./caution.tsx";
import type { ReaderShows } from "./frame/protocol.ts";
import { Frame } from "./frame.tsx";
import { Headings } from "./headings.tsx";
import { isOneOf, pacing, WITHIN } from "./heard.ts";
import { type Found, inspect } from "./hidden.ts";
import { withoutRemarks } from "./remarks.ts";

export const openOut = (to: string) =>
  window.open(to, "_blank", "noopener,noreferrer");

/** Of all texts together, so that two frames cannot take turns. */
const pace = pacing();

const figuresIn = (html: string) =>
  new DOMParser()
    .parseFromString(html, "text/html")
    .querySelectorAll(".preprocessed-mermaid").length;

/** In the order the frame finds them in, which reads the same HTML. */
const headingsIn = (html: string): Heading[] =>
  [
    ...new DOMParser()
      .parseFromString(html, "text/html")
      .querySelectorAll("h1, h2, h3, h4, h5, h6"),
  ].map((one, at) => ({
    level: Number(one.tagName.slice(1)),
    words: withoutRemarks(one.textContent ?? "").trim(),
    at,
  }));

/** Turns between what a text looks like and what was written. */
export const Views = (props: {
  raw: boolean;
  turn: (raw: boolean) => void;
  copy?: string;
}) => {
  const [copied, setCopied] = createSignal("");
  const copy = async () => {
    setCopied(
      (await put(props.copy ?? ""))
        ? t("Copied", "コピーしました")
        : t("Could not be copied", "コピーできませんでした"),
    );
    setTimeout(() => setCopied(""), 2_000);
  };
  return (
    <fieldset class="views" aria-label={t("How it is shown", "見せ方")}>
      <Show when={props.raw && props.copy}>
        <button type="button" onClick={copy}>
          {t("Copy", "コピー")}
        </button>
        <span role="status">{copied()}</span>
      </Show>
      <button
        type="button"
        aria-pressed={props.raw ? "false" : "true"}
        onClick={() => props.turn(false)}
      >
        {t("Drawn", "表示")}
      </button>
      <button
        type="button"
        aria-pressed={props.raw ? "true" : "false"}
        onClick={() => props.turn(true)}
      >
        {t("Original", "原文")}
      </button>
    </fieldset>
  );
};

/** A browser lets a page that came over plain HTTP reach no clipboard, and may
 * refuse it to any other, but it still copies what is selected. Says whether
 * it was copied. */
export async function put(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return copySelected(text);
  }
}

function copySelected(text: string): boolean {
  const copied = (event: ClipboardEvent) => {
    event.preventDefault();
    event.clipboardData?.setData("text/plain", text);
  };
  document.addEventListener("copy", copied);
  const isCopied = document.execCommand("copy");
  document.removeEventListener("copy", copied);
  return isCopied;
}

/** What moves when `of` is moved. */
function scrollerOf(of: Element): Element {
  for (let at = of.parentElement; at; at = at.parentElement)
    if (
      at.scrollHeight > at.clientHeight &&
      /auto|scroll/.test(getComputedStyle(at).overflowY)
    )
      return at;
  return document.documentElement;
}

/** Changes what stands below `head` while `head` stays where it is. */
function holding(head: Element, box: HTMLElement, change: () => void) {
  const before = head.getBoundingClientRect().top;
  box.style.minHeight = "";
  change();
  flush();
  const scroller = scrollerOf(head);
  const moved = () => head.getBoundingClientRect().top - before;
  scroller.scrollTop += moved();
  const short = moved();
  // The page became too short to be scrolled as far as it was.
  if (short > 1) {
    box.style.minHeight = `${box.offsetHeight + short}px`;
    scroller.scrollTop += moved();
  }
}

/** How long a frame may say nothing before the text is shown without it. */
const PATIENCE = 4_000;
/** What is left above a heading that was gone to. */
const ABOVE = 24;

interface Written {
  text: string;
  html?: string | null;
  lead?: boolean;
  own?: boolean;
  /** Whether each line stays one. */
  keepsLines?: boolean;
  /** Whether it is about to leave: nothing of it may go unseen. */
  goesOut?: boolean;
  /** Whether the secretary, the crew or the person wrote it. They may well
   * speak to an AI in plain sight. */
  isOurs?: boolean;
  /** What the page calls it already. */
  titled?: string;
  /** What its words lead to in Archive. */
  leads?: Lead[];
  /** Whether it may be long enough to be gone through by its headings. */
  hasHeadings?: boolean;
}

const Drawn = (props: Written & { found: Found; plain: () => JSX.Element }) => {
  const [isRaw, setRaw] = createSignal(false);
  const [isLate, setLate] = createSignal(false);
  const [isThere, setThere] = createSignal(false);
  const [large, setLarge] = createSignal<number>();
  const [isHeld, setHeld] = createSignal(false);
  let release: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(release));
  const enlarge = (figure: number) => {
    if (!isOneOf(figure, figuresIn(props.html ?? ""))) return;
    if (pace.take(performance.now())) setLarge(figure);
    else if (!isHeld()) {
      setHeld(true);
      release = setTimeout(() => setHeld(false), WITHIN);
    }
  };
  let marked = -1;
  let box: HTMLDivElement | undefined;
  let drawn: HTMLDivElement | undefined;
  let sheet: HTMLDivElement | undefined;
  const body = () => withoutTitle(props.html ?? "", props.titled ?? "");
  const headings = createMemo(() =>
    props.hasHeadings ? listed(headingsIn(body())) : [],
  );
  const [sought, setSought] = createSignal<Heading>();
  const [isLost, setLost] = createSignal(false);
  const toHeading = (top?: number) => {
    setLost(top === undefined);
    if (drawn)
      scrollerOf(drawn).scrollTop +=
        drawn.getBoundingClientRect().top + (top ?? 0) - ABOVE;
  };
  const shows = (only?: number): ReaderShows => ({
    show: "text",
    look: look(),
    text: props.text,
    html: body(),
    leads: props.leads,
    isLead: props.lead,
    isOwn: props.own,
    keepsLines: props.keepsLines,
    goesOut: props.goesOut,
    only,
  });
  createEffect(
    () => isThere() || !props.html,
    (there) => {
      if (there) return;
      // A frame that is out of sight tells no height, and lacks nothing.
      const timer = setInterval(
        () => box?.checkVisibility() && setLate(true),
        PATIENCE,
      );
      return () => clearInterval(timer);
    },
  );
  const turn = (raw: boolean) => {
    const head = box?.querySelector(".views");
    if (box && head) holding(head, box, () => setRaw(raw));
  };
  const toMark = () => {
    if (!isRaw()) {
      turn(true);
      marked = -1;
    }
    const marks = box?.querySelectorAll<HTMLElement>(".typed mark") ?? [];
    marked = (marked + 1) % Math.max(1, marks.length);
    marks[marked]?.scrollIntoView({ block: "center" });
    marks[marked]?.focus({ preventScroll: true });
  };
  return (
    <div class="prose" ref={box}>
      <Show when={!isRaw() && headings().length}>
        <Headings
          of={headings()}
          choose={(one) => {
            setLost(false);
            setSought({ ...one });
          }}
        />
      </Show>
      <Views raw={isRaw()} turn={turn} copy={props.text} />
      <Caution
        of={props.found}
        isRaw={isRaw()}
        look={toMark}
        isWhole={props.goesOut}
      />
      <Show
        when={props.html}
        fallback={<div hidden={isRaw()}>{props.plain()}</div>}
      >
        <div class="drawn" ref={drawn} hidden={isRaw()}>
          <Frame
            name="reader"
            title={t("The text", "本文")}
            shows={shows()}
            height={(height) => {
              // Not an attribute: the policy of the page lets no style be
              // written into it, and the script may still set one.
              drawn?.style.setProperty("height", `${height}px`);
              setThere(true);
            }}
            isLate={isLate() && !isThere()}
            open={openOut}
            leads={props.leads}
            enlarge={enlarge}
            sought={sought()}
            found={toHeading}
          />
        </div>
      </Show>
      <p class="held-off" role="status">
        {isHeld()
          ? t(
              "Many were opened in a row. Please wait about ten seconds.",
              "続けて開いたので、10秒ほど待ってください。",
            )
          : isLost()
            ? t(
                "The heading could not be found, so this is the beginning.",
                "見出しの場所がわからなかったので、本文の先頭へ移りました。",
              )
            : ""}
      </p>
      <Modal
        open={large() !== undefined}
        close={() => setLarge(undefined)}
        title={t("Figure", "図")}
      >
        <Caution
          of={props.found}
          isRaw={false}
          look={() => {
            setLarge(undefined);
            toMark();
          }}
        />
        <div class="enlarged" ref={sheet}>
          <Frame
            name="reader"
            title={t("Figure", "図")}
            shows={shows(large())}
            height={(height) =>
              sheet?.style.setProperty("height", `${height}px`)
            }
            open={openOut}
            close={() => setLarge(undefined)}
          />
        </div>
        <div class="modal-bar">
          <button type="button" onClick={() => setLarge(undefined)}>
            {t("Close", "閉じる")}
          </button>
        </div>
      </Modal>
      <Show when={isRaw() || (!!props.html && isLate() && !isThere())}>
        <Original text={props.text} of={props.found} />
      </Show>
    </div>
  );
};

/** A text of somebody else, or of the AI. */
export const Prose = (
  props: Written & {
    /** What stands for a text without marks. */
    plain?: JSX.Element;
  },
) => {
  const found = createMemo(() =>
    inspect(props.text, props.html, props.isOurs || props.own),
  );
  const plain = () =>
    props.plain ?? (
      <p class={["as-typed", { lead: !!props.lead }]}>{props.text}</p>
    );
  return (
    <Show when={isMarked(props.html) || found().level} fallback={plain()}>
      <Drawn {...props} found={found()} plain={plain} />
    </Show>
  );
};

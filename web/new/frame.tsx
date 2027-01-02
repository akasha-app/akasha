import { createEffect, createSignal } from "solid-js";
import { look } from "../src/look.ts";
import { addressOf, type Heading, type Lead, toDocument } from "./archive.ts";
import type { ChatShows, ReaderSeeks, ReaderShows } from "./frame/protocol.ts";
import { asking, heardAs, SOON } from "./heard.ts";
import { go } from "./route.ts";
import { keepStill } from "./still.ts";

// What others and the AIs wrote is drawn in frames that have no origin: they
// reach neither the Desk nor the network, and no script of theirs is asked to
// do anything. What a frame can say, and what comes of it, is in heard.ts.

/** Taller than any text that is kept. */
const TALLEST = 200_000;

const address = (name: "reader" | "chat") =>
  `/frame/${name}#${[look(), document.documentElement.lang].join()}`;

/** Only an https address that the person just pressed on is heard. */
function toOpen(to: unknown): string | undefined {
  if (typeof to !== "string" || !navigator.userActivation?.isActive) return;
  const url = URL.parse(to);
  return url?.protocol === "https:" ? url.href : undefined;
}

/** Whether the person pressed on this very frame a moment ago. Where a browser
 * does not tell, the press has at least put the focus there. */
const isPressedOn = (frame: Element, event: MessageEvent) =>
  !!navigator.userActivation?.isActive &&
  ((event as { userActivation?: UserActivation }).userActivation?.isActive ??
    document.activeElement === frame);

/** Nothing that asks the person is ever covered, moved or left. */
const isAsked = () =>
  !!document.querySelector("[role=dialog], [role=alertdialog]");

export function Frame(props: {
  name: "reader" | "chat";
  title: string;
  shows: ReaderShows | ChatShows;
  height?: (height: number) => void;
  /** Whether the text was put below the frame, which did not come in time. */
  isLate?: boolean;
  open: (to: string) => void;
  enlarge?: (figure: number) => void;
  /** What of Archive the page found this text to lead to. */
  leads?: Lead[];
  close?: () => void;
  /** The heading the person chose last. Each choice is another object. */
  sought?: Heading;
  /** Goes that far down the text, or to its beginning where the frame did not
   * tell in time. */
  found?: (top?: number) => void;
}) {
  const [isReady, setReady] = createSignal(false);
  let frame: HTMLIFrameElement | undefined;
  const question = asking();
  let settle = () => {};
  let still: ReturnType<typeof keepStill> | undefined;
  createEffect(
    () => !!props.isLate,
    (isLate) => {
      if (isLate) still?.moved();
    },
  );
  createEffect(
    () => props.sought,
    (sought) => {
      if (!sought) return;
      const asked = question.ask(performance.now());
      const seeks: ReaderSeeks = {
        show: "heading",
        heading: sought.at,
        asked,
        until: Date.now() + SOON,
      };
      // Given later, the focus would leave the heading the frame put it on.
      frame?.focus({ preventScroll: true });
      frame?.contentWindow?.postMessage(seeks, "*");
      const late = setTimeout(() => {
        question.drop();
        if (!isAsked()) props.found?.();
      }, SOON);
      settle = () => clearTimeout(late);
      return settle;
    },
  );
  createEffect(
    () => undefined,
    () => {
      // One that has no height to tell, or that a press just opened in a
      // dialog, moves nothing by itself.
      if (frame && props.height && !props.close) still = keepStill(frame);
      const heard = (event: MessageEvent<unknown>) => {
        if (!frame || event.source !== frame.contentWindow) return;
        const said = heardAs(event.data);
        if (said?.says === "ready") setReady(true);
        // One that is out of sight has no height, and comes back as it was.
        if (said?.says === "height" && said.height > 0) {
          const { height } = said;
          const grow = () => props.height?.(Math.min(TALLEST, height));
          if (still) still.change(grow);
          else grow();
        }
        const to = said?.says === "open" && toOpen(said.to);
        if (to) props.open(to);
        const isFree = () => !!frame && isPressedOn(frame, event) && !isAsked();
        const reference =
          said?.says === "open" && toDocument(said.to, props.leads);
        if (reference && isFree()) go(addressOf(reference));
        if (said?.says === "enlarge" && isFree()) props.enlarge?.(said.figure);
        if (said?.says === "close") props.close?.();
        if (
          said?.says === "heading" &&
          question.take(said.asked, performance.now())
        ) {
          settle();
          if (!isAsked())
            props.found?.(Math.min(Math.max(0, said.top), frame.clientHeight));
        }
      };
      addEventListener("message", heard);
      return () => {
        removeEventListener("message", heard);
        still?.end();
      };
    },
  );
  createEffect(
    // A frame is handed a copy, which a store cannot be made into.
    () => isReady() && JSON.stringify(props.shows),
    (shows) => {
      if (shows) frame?.contentWindow?.postMessage(JSON.parse(shows), "*");
    },
  );
  return (
    <iframe
      ref={frame}
      class={["frame", props.name]}
      src={address(props.name)}
      title={props.title}
      sandbox="allow-scripts"
      referrerpolicy="no-referrer"
    />
  );
}

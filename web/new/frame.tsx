import { createEffect, createSignal } from "solid-js";
import { look } from "../src/look.ts";
import type { ChatShows, ReaderShows } from "./frame/protocol.ts";
import { heardAs } from "./heard.ts";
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

export function Frame(props: {
  name: "reader" | "chat";
  title: string;
  shows: ReaderShows | ChatShows;
  height?: (height: number) => void;
  /** Whether the text was put below the frame, which did not come in time. */
  isLate?: boolean;
  open: (to: string) => void;
  enlarge?: (figure: number) => void;
  close?: () => void;
}) {
  const [isReady, setReady] = createSignal(false);
  let frame: HTMLIFrameElement | undefined;
  let still: ReturnType<typeof keepStill> | undefined;
  createEffect(
    () => !!props.isLate,
    (isLate) => {
      if (isLate) still?.moved();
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
        const isFree = () =>
          !!frame &&
          isPressedOn(frame, event) &&
          // Nothing that asks the person is ever covered, or left.
          !document.querySelector("[role=dialog], [role=alertdialog]");
        if (said?.says === "enlarge" && isFree()) props.enlarge?.(said.figure);
        if (said?.says === "close") props.close?.();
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

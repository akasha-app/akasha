import { createEffect, createSignal } from "solid-js";
import type { ReaderShows } from "./frame/protocol.ts";
import { heardAs } from "./heard.ts";

/** Taller than any text that is kept. */
const TALLEST = 200_000;

/** What others and the AIs wrote is drawn in a document that has no origin: it
 * reaches neither the page nor the network. */
export function Frame(props: { title: string; shows: ReaderShows }) {
  const [isReady, setReady] = createSignal(false);
  let frame: HTMLIFrameElement | undefined;
  createEffect(
    () => undefined,
    () => {
      const heard = (event: MessageEvent<unknown>) => {
        if (!frame || event.source !== frame.contentWindow) return;
        const said = heardAs(event.data);
        if (said?.says === "ready") setReady(true);
        // Not an attribute: the policy of the page lets no style be written
        // into it, and the script may still set one.
        if (said?.says === "height" && said.height > 0)
          frame.style.height = `${Math.min(TALLEST, said.height)}px`;
      };
      addEventListener("message", heard);
      return () => removeEventListener("message", heard);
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
      class="frame"
      src={`/frame/reader#${document.documentElement.lang}`}
      title={props.title}
      sandbox="allow-scripts"
      referrerpolicy="no-referrer"
    />
  );
}

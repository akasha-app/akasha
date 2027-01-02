import type { FrameSays } from "./protocol.ts";

// A frame without an origin cannot name the page it stands in. What it says
// holds nothing that is not on the screen.
export const say = (what: FrameSays) => parent.postMessage(what, "*");

/** The language stands in the address, so that the frame has it before the
 * first word. */
export function begin() {
  document.documentElement.lang = location.hash.slice(1) || "en";
}

export const listen = <T>(heard: (told: T) => void) => {
  addEventListener("message", (event: MessageEvent<T>) => {
    if (event.source === parent) heard(event.data);
  });
  say({ says: "ready" });
};

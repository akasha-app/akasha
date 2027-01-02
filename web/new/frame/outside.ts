import { type Look, wear } from "../../src/look.ts";
import type { FrameSays } from "./protocol.ts";

// A frame without an origin cannot name the page it stands in. What it says
// holds nothing that is not on the screen.
export const say = (what: FrameSays) =>
  parent.postMessage(what, {
    targetOrigin: "*",
    // So that the page can tell a press in here from one of its own.
    includeUserActivation: true,
  } as WindowPostMessageOptions);

/** The look and the language stand in the address, so that the frame has them
 * before the first word. */
export function begin() {
  const [look, language] = location.hash.slice(1).split(",");
  document.documentElement.lang = language || "en";
  wear(look === "light" || look === "dark" ? look : "");
}

export const listen = <T>(heard: (told: T) => void) => {
  addEventListener("message", (event: MessageEvent<T>) => {
    if (event.source === parent) heard(event.data);
  });
  say({ says: "ready" });
};

const night = matchMedia("(prefers-color-scheme: dark)");

/** Which of the two is worn, where the look leaves it to the computer. */
export const shade = (look: Look): "light" | "dark" =>
  look || (night.matches ? "dark" : "light");

export const onShade = (changed: () => void) =>
  night.addEventListener("change", changed);

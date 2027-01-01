import { createSignal } from "solid-js";

export type Look = "" | "light" | "dark";

const KEY = "akasha-look";

/** A browser that keeps nothing for this page shows it as the computer does. */
function kept(): Look {
  try {
    const look = localStorage.getItem(KEY);
    return look === "light" || look === "dark" ? look : "";
  } catch {
    return "";
  }
}

const [look, set] = createSignal<Look>(kept());

export { look };

export function wear(look: Look) {
  if (look) document.documentElement.dataset.look = look;
  else delete document.documentElement.dataset.look;
}

export function setLook(look: Look) {
  set(look);
  wear(look);
  try {
    if (look) localStorage.setItem(KEY, look);
    else localStorage.removeItem(KEY);
  } catch {
    // It holds until the page is closed.
  }
}

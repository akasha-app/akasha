import { Show } from "solid-js";
import { t } from "../src/language.ts";
import { left } from "./today.tsx";

/** How many accounts stand still until the person signs in again. */
export const Mending = () => (
  <Show when={left().signedOut}>
    {(many) => (
      <mark>
        <span class="hush"> {t("to sign in to", "ログインが要るもの")} </span>
        {many()}
      </mark>
    )}
  </Show>
);

import type { JSX } from "@solidjs/web";
import { createEffect, For, Show } from "solid-js";
import { t } from "../src/language.ts";
import { setOpened } from "./index.tsx";
import { Mending } from "./mending.tsx";
import { partAt, settings } from "./places.ts";
import { one, page } from "./route.ts";

const Sections = () => (
  <nav class="sections" aria-label={t("Parts of the settings", "設定の中")}>
    <For each={settings}>
      {({ to, name, short }) => (
        <a
          href={to}
          aria-current={partAt(page(), one()) === to ? "page" : undefined}
        >
          {short ?? name}
          <Show when={to === "/accounts"}>
            <Mending />
          </Show>
        </a>
      )}
    </For>
  </nav>
);

/** What each part of the settings stands within. */
export const inSettings = {
  title: t("Settings", "設定"),
  sign: "settings",
  to: "/settings",
  Parts: Sections,
};

/** A part of the settings that is no list of things. */
export const Section = (props: { title: string; children: JSX.Element }) => {
  createEffect(
    () => props.title,
    (title) => {
      setOpened(title);
      return () => setOpened("");
    },
  );
  return <div class="single-body">{props.children}</div>;
};

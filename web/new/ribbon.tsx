import { For, Show } from "solid-js";
import { t } from "../src/language.ts";
import type { Now } from "../src/now.ts";
import { atWork } from "./busy.ts";
import { FindButton, pressNext } from "./finder.tsx";
import { Mending } from "./mending.tsx";
import { ledger, partAt, records } from "./places.ts";
import { isToday, isWritten, one, page } from "./route.ts";
import { left, Slips } from "./today.tsx";
import { Icon, Sign } from "./ui.tsx";

/** Whether a link leads to the page one is at, or to the one that is part of. */
const isAt = (to: string) => {
  if (`/${page()}` === ledger.to && to === "/sent") return "true";
  if (`/${page()}` !== to) return;
  return one() === undefined ? "page" : "true";
};

/** The links of the ribbon lead to pages, each of its own. */
const Pages = (props: { running: number }) => (
  <nav class="ribbon-pages" aria-label={t("Pages", "ページ")}>
    <a
      href="/"
      aria-current={isToday() ? "page" : isWritten() ? "true" : undefined}
    >
      <Sign name="report" />
      {t("Report", "報告")}
      <Show when={!isToday() && left().urgent}>
        {(many) => (
          <mark>
            <span class="hush">{t("urgent", "急ぎ")} </span>
            {many()}
          </mark>
        )}
      </Show>
    </a>
    <For each={records.filter(({ to }) => to !== "/now")}>
      {({ to, icon, name }) => (
        <a
          href={to}
          class={{ busy: to === "/journal" && props.running > 0 }}
          aria-current={isAt(to)}
        >
          <Sign name={icon} />
          {name}
        </a>
      )}
    </For>
  </nav>
);

const Gear = () => {
  const isIn = () => page() === "settings" || partAt(page());
  return (
    <a
      href="/settings"
      class="gear"
      title={t("Settings", "設定")}
      aria-current={isIn() ? "true" : undefined}
    >
      <Icon name="settings" />
      <span class="hush">{t("Settings", "設定")}</span>
      <Mending />
    </a>
  );
};

/** To what waits for an answer next, or that nothing does. */
const Next = () => {
  const many = () => left().urgent || left().rest;
  return (
    <Show
      when={many()}
      fallback={
        <p class="next none">
          {t("Nothing to answer", "答えることはありません")}
        </p>
      }
    >
      <button type="button" class="next" onClick={pressNext}>
        {left().urgent
          ? t("Next urgent", "次の急ぎへ")
          : t("Next question", "次の問いへ")}
        <mark>{t(`${many()} left`, `あと ${many()}`)}</mark>
      </button>
    </Show>
  );
};

/** What goes along with the reader: the pages, and what is at work. */
export const Ribbon = (props: { now?: Now }) => {
  const running = () => props.now?.running.length ?? 0;
  const busy = () => running() - left().held;
  return (
    <div class="ribbon">
      <Slips />
      <div class="ribbon-row">
        <Pages running={busy()} />
        <a
          href="/now"
          class={{
            "at-work": true,
            stuck: busy() <= 0 && !!running(),
            idle: !running(),
          }}
          aria-current={isAt("/now")}
        >
          {atWork(running(), left().held) || t("Idle", "待機中")}
        </a>
        <Show when={isToday()}>
          <Next />
        </Show>
        <FindButton />
        <Gear />
      </div>
    </div>
  );
};

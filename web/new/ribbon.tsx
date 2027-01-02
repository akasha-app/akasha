import { For } from "solid-js";
import { t } from "../src/language.ts";
import type { Now } from "../src/now.ts";
import { records, settings } from "./places.ts";
import { isToday, isWritten, one, page } from "./route.ts";
import { Slips } from "./today.tsx";
import { Icon, Sign } from "./ui.tsx";

/** Whether a link leads to the page one is at, or to the one that is part of. */
const isAt = (to: string) => {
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
  const isIn = () => settings.some(({ to }) => to === `/${page()}`);
  return (
    <a
      href="/settings"
      class="gear"
      title={t("Settings", "設定")}
      aria-current={isAt("/settings") ?? (isIn() ? "true" : undefined)}
    >
      <Icon name="settings" />
      <span class="hush">{t("Settings", "設定")}</span>
    </a>
  );
};

/** What goes along with the reader: the pages, and what is at work. */
export const Ribbon = (props: { now?: Now }) => {
  const running = () => props.now?.running.length ?? 0;
  return (
    <div class="ribbon">
      <Slips />
      <div class="ribbon-row">
        <Pages running={running()} />
        <a
          href="/now"
          class={{ "at-work": true, idle: !running() }}
          aria-current={isAt("/now")}
        >
          {running()
            ? t(`${running()} at work`, `動作中 ${running()}`)
            : t("Idle", "待機中")}
        </a>
        <Gear />
      </div>
    </div>
  );
};

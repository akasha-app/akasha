import { render } from "@solidjs/web";
import { createEffect, Match, Switch } from "solid-js";
import "./app.css";
import { spoken, t } from "../src/language.ts";
import { look, wear } from "../src/look.ts";
import type { Now } from "../src/now.ts";
import { createReading, notice } from "../src/server.ts";
import { AccountsPage } from "./accounts.tsx";
import { AisPage, AskPage } from "./ais.tsx";
import { FailedPage, KeysPage, onlyHere } from "./alone.tsx";
import { DiaryPage } from "./diary.tsx";
import type { Thing } from "./finder.ts";
import { Finder } from "./finder.tsx";
import { InboxPage } from "./inbox.tsx";
import { opened } from "./index.tsx";
import { ArchivePage } from "./library.tsx";
import { LoginPage } from "./login.tsx";
import { NowPage } from "./now.tsx";
import { DayPage, ReportPage } from "./past.tsx";
import {
  archive,
  diary,
  files,
  ledger,
  type Place,
  records,
  settings,
} from "./places.ts";
import { Ribbon } from "./ribbon.tsx";
import { follow, isToday, isWritten, one, page } from "./route.ts";
import { RulesPage } from "./rules.tsx";
import { RunsPage } from "./runs.tsx";
import { LedgerPage, SentPage } from "./sent.tsx";
import { SettingsPage } from "./settings.tsx";
import { skyOf } from "./sky.ts";
import { TasksPage } from "./tasks.tsx";
import { TodayPage } from "./today.tsx";
import { Told } from "./ui.tsx";
import { Unable } from "./unable.tsx";

const reading = createReading<Now>({
  // Nobody is let in yet, or something else stands in place of the pages.
  path: () =>
    page() === "login" || onlyHere.failed || onlyHere.keys
      ? undefined
      : "/api/now",
});

/** What the finder can go to beside the things. */
const findable = (): Thing[] =>
  [report, ...records, diary, archive, ledger, ...settings, files].map(
    (place) => ({
      ...place,
      kind: t("Page", "画面"),
    }),
  );

const report: Place = { to: "/", icon: "report", name: t("Report", "報告") };
const here = (): Place =>
  (isToday() || isWritten()
    ? report
    : ([...settings, files].find(({ to }) => to === location.pathname) ??
      [...records, diary, archive, ledger, ...settings].find(
        ({ to }) => to === `/${page()}`,
      ))) ?? { to: location.pathname, icon: "file", name: "Akasha" };

function App() {
  createEffect(
    () => opened() || here().name,
    (name) => {
      document.title = name === "Akasha" ? name : `${name} · Akasha`;
    },
  );
  return (
    <>
      <main>
        <Unable now={reading.told()} lost={reading.lost()} />
        {/* It stays as it is while the person looks something up. */}
        <div hidden={!isToday()}>
          <TodayPage now={reading.told()} />
        </div>
        <Switch>
          <Match when={page() === "day"}>
            <DayPage />
          </Match>
          <Match when={page() === "report"}>
            <ReportPage />
          </Match>
          <Match when={page() === "diary"}>
            <DiaryPage />
          </Match>
          <Match when={page() === "archive"}>
            <ArchivePage />
          </Match>
          <Match when={page() === "tasks"}>
            <TasksPage />
          </Match>
          <Match when={page() === "inbox"}>
            <InboxPage />
          </Match>
          <Match when={page() === "journal"}>
            <RunsPage />
          </Match>
          <Match when={page() === "sent"}>
            <SentPage />
          </Match>
          <Match when={page() === "ledger"}>
            <LedgerPage />
          </Match>
          <Match when={page() === "now"}>
            <Told from={reading}>{(now) => <NowPage now={now()} />}</Told>
          </Match>
          <Match when={page() === "rules"}>
            <RulesPage />
          </Match>
          <Match when={page() === "settings" && one()}>
            <SettingsPage />
          </Match>
          <Match when={page() === "ais"}>
            <AisPage />
          </Match>
          <Match when={page() === "accounts" || page() === "settings"}>
            <AccountsPage />
          </Match>
        </Switch>
      </main>
      <div class={["toast", { bad: !!notice()?.bad }]} role="status">
        {notice()?.words}
      </div>
      <Ribbon now={reading.told()} />
      <Finder pages={findable()} />
    </>
  );
}

const { documentElement } = document;
documentElement.lang = spoken();
wear(look());
documentElement.dataset.sky = skyOf(new Date());
follow();
const place = document.getElementById("app");
if (place)
  render(
    () => (
      <Switch fallback={<App />}>
        <Match when={onlyHere.failed}>
          {(failed) => <FailedPage failed={failed()} />}
        </Match>
        <Match when={onlyHere.keys}>
          {(keys) => <KeysPage keys={keys()} />}
        </Match>
        <Match when={page() === "login"}>
          <LoginPage />
        </Match>
        <Match when={page() === "ais" && one() === "ask"}>
          <AskPage />
        </Match>
      </Switch>
    ),
    place,
  );

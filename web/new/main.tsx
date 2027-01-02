import { render } from "@solidjs/web";
import { createEffect, Match, Show, Switch } from "solid-js";
import "./app.css";
import { spoken, t } from "../src/language.ts";
import { look, wear } from "../src/look.ts";
import type { Now } from "../src/now.ts";
import { createReading, notice } from "../src/server.ts";
import { FailedPage, KeysPage, onlyHere } from "./alone.tsx";
import { EraseView } from "./erase.tsx";
import type { Thing } from "./finder.ts";
import { Finder } from "./finder.tsx";
import { InboxPage } from "./inbox.tsx";
import { Index, opened } from "./index.tsx";
import { LoginPage } from "./login.tsx";
import { DayPage, ReportPage } from "./past.tsx";
import { erasing, ledger, type Place, records, settings } from "./places.ts";
import { Ribbon } from "./ribbon.tsx";
import { follow, isToday, isWritten, one, page } from "./route.ts";
import { RunsPage } from "./runs.tsx";
import { LedgerPage, SentPage } from "./sent.tsx";
import { skyOf } from "./sky.ts";
import { TasksPage } from "./tasks.tsx";
import { TodayPage } from "./today.tsx";
import { Sign } from "./ui.tsx";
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
  [report, ...records, ledger, ...settings, erasing].map((place) => ({
    ...place,
    kind: t("Page", "画面"),
  }));

/** Those that say by themselves where one is. */
const own = () =>
  ["tasks", "inbox", "journal", "sent", "ledger"].includes(page()) ||
  isErasing();
const isErasing = () => `/${page()}/${one()}` === erasing.to;

const report: Place = { to: "/", icon: "report", name: t("Report", "報告") };
const here = () =>
  isToday() || isWritten()
    ? report
    : isErasing()
      ? erasing
      : ([...records, ledger, ...settings].find(
          ({ to }) => to === `/${page()}`,
        ) ?? {
          to: location.pathname,
          icon: "file",
          name: "Akasha",
        });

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
        <Show when={!isToday() && !isWritten() && !own()}>
          <nav class="crumbs" aria-label={t("Where you are", "いまの場所")}>
            <a href="/">{report.name}</a>
            <Show when={one()}>
              <a href={here().to}>{here().name}</a>
            </Show>
          </nav>
        </Show>
        <Switch>
          <Match when={page() === "day"}>
            <DayPage />
          </Match>
          <Match when={page() === "report"}>
            <ReportPage />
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
          <Match when={isErasing()}>
            <Index
              title={erasing.name}
              sign={erasing.icon}
              to={erasing.to}
              isOpen={false}
              list={<EraseView />}
            />
          </Match>
          <Match when={!isToday()}>
            <section class="index" aria-label={here().name}>
              <h1 class="title">
                <Sign name={here().icon} />
                {here().name}
              </h1>
              <p>
                {t(
                  "This page is not there yet.",
                  "このページはまだありません。",
                )}
              </p>
            </section>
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
      </Switch>
    ),
    place,
  );

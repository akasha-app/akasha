import { render } from "@solidjs/web";
import { createEffect, Match, Show, Switch } from "solid-js";
import "./app.css";
import { spoken, t } from "../src/language.ts";
import { look, wear } from "../src/look.ts";
import type { Now } from "../src/now.ts";
import type { OneItem, OneRun, OneTask } from "../src/records.ts";
import { createReading, notice } from "../src/server.ts";
import { FailedPage, KeysPage, onlyHere } from "./alone.tsx";
import { LoginPage } from "./login.tsx";
import { DayPage, ReportPage } from "./past.tsx";
import { type Place, records, settings } from "./places.ts";
import { Prose } from "./prose.tsx";
import { Ribbon } from "./ribbon.tsx";
import { follow, isToday, isWritten, one, page } from "./route.ts";
import { skyOf } from "./sky.ts";
import { TodayPage } from "./today.tsx";
import { Transcript } from "./transcript.tsx";
import { Sign } from "./ui.tsx";
import { Unable } from "./unable.tsx";

/** The one text of the address, where there is a page for none yet. */
function Text() {
  const reading = createReading<OneItem | OneTask>({
    path: () =>
      one() && ["inbox", "tasks"].includes(page())
        ? `/api/${page()}/${encodeURIComponent(one() ?? "")}`
        : undefined,
  });
  const text = () => {
    const told = reading.told();
    if (!told) return;
    return "report" in told ? told.report : "html" in told ? told : undefined;
  };
  return (
    <Show
      when={text()}
      fallback={
        <p>
          {t("This page is not there yet.", "このページはまだありません。")}
        </p>
      }
    >
      {(it) => <Prose text={it().text} html={it().html} />}
    </Show>
  );
}

/** The run of the address, as above. */
function Run() {
  const reading = createReading<OneRun>({
    path: () => `/api/journal/${encodeURIComponent(one() ?? "")}`,
  });
  return (
    <Show when={reading.told()}>
      {(of) => (
        <div ref={(box) => box.style.setProperty("height", "75vh")}>
          <Transcript run={of().run.run} entries={of().entries} foot="" />
        </div>
      )}
    </Show>
  );
}

const reading = createReading<Now>({
  // Nobody is let in yet, or something else stands in place of the pages.
  path: () =>
    page() === "login" || onlyHere.failed || onlyHere.keys
      ? undefined
      : "/api/now",
});

const report: Place = { to: "/", icon: "report", name: t("Report", "報告") };
const here = () =>
  isToday() || isWritten()
    ? report
    : ([...records, ...settings].find(({ to }) => to === `/${page()}`) ?? {
        to: location.pathname,
        icon: "file",
        name: "Akasha",
      });

function App() {
  createEffect(
    () => here().name,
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
        <Show when={!isToday() && !isWritten()}>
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
          <Match when={!isToday()}>
            <section class="index" aria-label={here().name}>
              <h1 class="title">
                <Sign name={here().icon} />
                {here().name}
              </h1>
              <Show when={page() === "journal" && one()} fallback={<Text />}>
                <Run />
              </Show>
            </section>
          </Match>
        </Switch>
      </main>
      <div class={["toast", { bad: !!notice()?.bad }]} role="status">
        {notice()?.words}
      </div>
      <Ribbon now={reading.told()} />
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

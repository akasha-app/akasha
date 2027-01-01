import { render } from "@solidjs/web";
import { createEffect, For, Match, Show, Switch } from "solid-js";
import "./app.css";
import { t, time } from "./language.ts";
import {
  type Now,
  outcomeWords,
  problemWords,
  runTitle,
  waits,
} from "./now.ts";
import { NowPage } from "./now.tsx";
import { follow, page } from "./route.ts";
import { clock, createReading } from "./server.ts";
import { Icon } from "./ui.tsx";

interface Place {
  to: string;
  icon: string;
  name: string;
}
const work: Place[] = [
  { to: "/", icon: "wait", name: t("Desk", "待っている") },
  { to: "/now", icon: "now", name: t("Now", "いま") },
  { to: "/tasks", icon: "tasks", name: t("Tasks", "仕事") },
  { to: "/inbox", icon: "arrived", name: t("Inbox", "届いたもの") },
  { to: "/journal", icon: "runs", name: t("Journal", "実行") },
  { to: "/sent", icon: "sent", name: t("Sent", "送ったもの") },
];
const control: Place[] = [
  { to: "/settings", icon: "settings", name: t("Settings", "設定") },
];
/** What the bar at the foot of a phone has room for. */
const first = work.slice(0, 4);
const others = [...work.slice(4), ...control];

const { told: now, lost } = createReading<Now>("/api/now");

const isOn = (place: Place) => place.to === `/${page()}`;

const Link = (props: { place: Place }) => (
  <a
    href={props.place.to}
    class={{ on: isOn(props.place) }}
    aria-current={isOn(props.place) ? "page" : undefined}
  >
    <Icon name={props.place.icon} />
    <span>{props.place.name}</span>
    <Show when={props.place.to === "/" && waits(now())}>
      {(count) => <b class="count">{count()}</b>}
    </Show>
  </a>
);

const Places = (props: { of: Place[]; big?: boolean }) => (
  <div class={["places", { big: !!props.big }]}>
    <For each={props.of}>{(place) => <Link place={place} />}</For>
  </div>
);

/** What goes on, in one line that stands beside every page. */
function Status() {
  const trouble = () => {
    if (lost()) return t("Akasha does not answer", "Akasha から返事がない");
    const here = now();
    if (here && !here.serving)
      return t("Akasha does not run", "Akasha が動いていない");
    const problem = here?.problems[0];
    return problem && problemWords(problem)[0];
  };
  const running = () => now()?.running[0];
  const words = () => {
    const [here, run] = [now(), running()];
    return here && run
      ? runTitle(here, run)
      : t("Nothing runs", "動いているものはない");
  };
  return (
    <a class={["status", { bad: !!trouble() }]} href="/now">
      <span>
        <Icon name={trouble() ? "alert" : running() ? "play" : "dash"} />
        <span class="clip">{trouble() ?? words()}</span>
      </span>
      <Show when={!trouble() && running()}>
        {(run) => <small>{outcomeWords(run())}</small>}
      </Show>
    </a>
  );
}

const More = () => (
  <article>
    <h1>{t("More", "ほか")}</h1>
    <Places of={others} big />
  </article>
);

function App() {
  createEffect(
    () => [...work, ...control].find(isOn)?.name ?? t("More", "ほか"),
    (name) => {
      document.title = `${name} · Akasha`;
    },
  );
  return (
    <div class="app">
      <nav class="side" aria-label="Akasha">
        <Places of={work} />
        <Places of={control} />
        <Status />
      </nav>
      <main class="detail-scroll">
        <Show when={lost() && now()}>
          <div class="lost" role="alert">
            <Icon name="alert" />
            {t(
              `Akasha does not answer. What you see is from ${time(clock().toISOString())}.`,
              `Akasha から返事がありません。表示は ${time(clock().toISOString())} のものです。`,
            )}
          </div>
        </Show>
        <Switch>
          <Match when={page() === "now"}>
            <Show
              when={now()}
              fallback={
                <article>
                  <p class="lead">
                    {lost()
                      ? t(
                          "Akasha does not answer.",
                          "Akasha から返事がありません。",
                        )
                      : t("Reading…", "読んでいます…")}
                  </p>
                </article>
              }
            >
              {(here) => <NowPage now={here()} />}
            </Show>
          </Match>
          <Match when={page() === "more"}>
            <More />
          </Match>
        </Switch>
      </main>
      <nav class="tabs" aria-label="Akasha">
        <For each={first}>{(place) => <Link place={place} />}</For>
        <a href="/more" class={{ on: page() === "more" }}>
          <Icon name="menu" />
          <span>{t("More", "ほか")}</span>
        </a>
      </nav>
    </div>
  );
}

// The server left it out, since the person named no language.
document.documentElement.lang ||= navigator.language;
follow();
const place = document.getElementById("app");
if (place) render(() => <App />, place);

import { render } from "@solidjs/web";
import { createEffect, For, Match, Show, Switch } from "solid-js";
import "./app.css";
import { AccountsPage } from "./accounts.tsx";
import { AisPage, AskPage } from "./ais.tsx";
import { FailedPage, KeysPage, onlyHere } from "./alone.tsx";
import { FindButton, Finder } from "./finder.tsx";
import { InboxPage } from "./inbox.tsx";
import { t, time } from "./language.ts";
import { LoginPage } from "./login.tsx";
import { look, wear } from "./look.ts";
import {
  type Now,
  outcomeWords,
  problemWords,
  runTitle,
  waits,
  warnings,
} from "./now.ts";
import { NowPage } from "./now.tsx";
import { follow, one, page } from "./route.ts";
import { RulesPage } from "./rules.tsx";
import { RunsPage } from "./runs.tsx";
import { LedgerPage, SentPage } from "./sent.tsx";
import { clock, createReading, notice } from "./server.ts";
import { SettingsPage } from "./settings.tsx";
import { TasksPage } from "./tasks.tsx";
import { Icon, Told, Words } from "./ui.tsx";
import { WaitPage } from "./wait.tsx";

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
  { to: "/accounts", icon: "services", name: t("Accounts", "サービス") },
  { to: "/rules", icon: "rules", name: t("Rules", "決めごと") },
  { to: "/ais", icon: "ais", name: t("Other AIs", "ほかの AI") },
  { to: "/settings", icon: "settings", name: t("Settings", "設定") },
];
/** What the bar at the foot of a phone has room for. */
const first = work.slice(0, 4);
const others = [...work.slice(4), ...control];
/** What the finder can go to beside the things. */
const pages = [
  ...work,
  ...control,
  { to: "/settings/look", icon: "settings", name: t("Look", "見た目") },
  {
    to: "/settings/devices",
    icon: "key",
    name: t("Devices and passkeys", "端末とパスキー"),
  },
  {
    to: "/settings/models",
    icon: "ais",
    name: t("Models and limits", "AI と上限"),
  },
  { to: "/settings/files", icon: "file", name: t("Files", "設定ファイル") },
  {
    to: "/settings/erase",
    icon: "trash",
    name: t("Erase", "残った言葉を消す"),
  },
  { to: "/ledger", icon: "sent", name: t("What Gate did", "Gate の記録") },
].map((place) => ({ ...place, kind: t("Page", "画面") }));

const reading = createReading<Now>({
  // Nobody is let in yet, or something else stands in place of the pages.
  path: () =>
    page() === "login" || onlyHere.failed || onlyHere.keys
      ? undefined
      : "/api/now",
});
const { told: now, lost } = reading;

const warningsNow = () => {
  const here = now();
  return here?.serving && !lost() ? warnings(here) : [];
};

const isOn = (place: Place) =>
  place.to ===
  `/${({ ledger: "sent", wait: "" } as Record<string, string>)[page()] ?? page()}`;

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
    const warning = here && warnings(here)[0];
    if (warning) return warning.title;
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

/** What keeps Akasha from its work until the person acts, above every page. */
const Unable = () => (
  <div class="warnings" role="alert">
    <For each={warningsNow()} keyed={(one) => one.title}>
      {(one) => (
        <div class="unable">
          <Icon name="alert" />
          <p>
            <strong>{one().title}</strong>
            <Words of={one().why + t(" ", "") + one().what} />
          </p>
        </div>
      )}
    </For>
  </div>
);

const More = () => (
  <article>
    <h1>{t("More", "ほか")}</h1>
    <Places of={others} big />
    <FindButton big />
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
        <FindButton />
        <Places of={work} />
        <Places of={control} />
        <Status />
      </nav>
      <main>
        <Show when={lost() && now()}>
          <div class="lost" role="alert">
            <Icon name="alert" />
            {t(
              `Akasha does not answer. What you see is from ${time(clock().toISOString())}.`,
              `Akasha から返事がありません。表示は ${time(clock().toISOString())} のものです。`,
            )}
          </div>
        </Show>
        <Unable />
        <Switch>
          <Match when={page() === "" || page() === "wait"}>
            <WaitPage />
          </Match>
          <Match when={page() === "now"}>
            <div class="detail-scroll">
              <Told from={reading}>{(here) => <NowPage now={here()} />}</Told>
            </div>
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
          <Match when={page() === "settings"}>
            <SettingsPage />
          </Match>
          <Match when={page() === "rules"}>
            <RulesPage />
          </Match>
          <Match when={page() === "accounts"}>
            <AccountsPage />
          </Match>
          <Match when={page() === "ais"}>
            <AisPage />
          </Match>
          <Match when={page() === "more"}>
            <div class="detail-scroll">
              <More />
            </div>
          </Match>
        </Switch>
        <div class={["toast", { bad: !!notice()?.bad }]} role="status">
          {notice()?.words}
        </div>
      </main>
      <nav class="tabs" aria-label="Akasha">
        <For each={first}>{(place) => <Link place={place} />}</For>
        <a href="/more" class={{ on: page() === "more" }}>
          <Icon name="menu" />
          <span>{t("More", "ほか")}</span>
        </a>
      </nav>
      <Finder pages={pages} />
    </div>
  );
}

// The server left it out, since the person named no language.
document.documentElement.lang ||= navigator.language;
wear(look());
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

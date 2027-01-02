import type { JSX } from "@solidjs/web";
import { For, Match, Show, Switch } from "solid-js";
import { t } from "../src/language.ts";
import { type Look, look, setLook } from "../src/look.ts";
import { roles } from "../src/now.ts";
import { createReading } from "../src/server.ts";
import { DevicesView } from "./devices.tsx";
import { EraseView } from "./erase.tsx";
import { isMac } from "./finder.tsx";
import { Filter, Index, Part } from "./index.tsx";
import { files } from "./places.ts";
import { one } from "./route.ts";
import { inSettings, Section } from "./sections.tsx";
import type { KeptTimes } from "./times.ts";
import { TimesView } from "./times.tsx";
import { Empty, Told } from "./ui.tsx";

interface Model {
  role: string;
  /** Where it stands among several of the role, in the order they are tried. */
  place?: number | null;
  /** Nothing where the person set none. */
  kind: string | null;
  model: string | null;
  per_day: number | null;
  /** How many errands are carried out at once. */
  parallel?: number | null;
}

interface Settings {
  times: KeptTimes;
  models: Model[];
  files: { name: string; path: string; text: string | null }[];
}

const agents: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  pi: "Pi",
};

const limits = (model: Model) =>
  [
    model.parallel &&
      t(`${model.parallel} at once`, `同時に${model.parallel}つまで`),
    model.per_day !== null &&
      t(`Up to ${model.per_day} a day`, `1日${model.per_day}回まで`),
  ]
    .filter(Boolean)
    .join(t(", ", "、"));

const without: Record<string, () => string> = {
  triage: () =>
    t(
      "Not set. What arrives waits for the next run, and what others write is not checked for words meant to mislead the secretary.",
      "決めていない。届いたものは次の実行まで待つ。ほかの人の文に、秘書をだまそうとするものがないかは確かめない",
    ),
  gate: () =>
    t("Not set. You are asked each time.", "決めていない。毎回あなたに聞く"),
  crew: () =>
    t(
      "Not set. The secretary hands no work on.",
      "決めていない。秘書は作業を任せない",
    ),
};

const ModelsView = (props: { models: Model[] }) => (
  <Section title={t("Models", "AI の設定")}>
    <table class="grid wide">
      <thead>
        <tr>
          <th>{t("Role", "役")}</th>
          <td>{t("Model", "使う AI")}</td>
          <td>{t("How it runs", "動かし方")}</td>
        </tr>
      </thead>
      <tbody>
        <For each={props.models}>
          {(model) => (
            <tr>
              <th>
                {roles[model.role]?.() ?? model.role}
                {model.place ? ` ${model.place}` : ""}
              </th>
              <Show
                when={model.kind}
                fallback={
                  <td colspan="2" class="read">
                    {without[model.role]?.()}
                  </td>
                }
              >
                {(kind) => (
                  <>
                    <td>
                      {agents[kind()] ?? kind()}{" "}
                      {model.model ??
                        t("(its usual model)", "（いつものモデル）")}
                    </td>
                    <td>{limits(model)}</td>
                  </>
                )}
              </Show>
            </tr>
          )}
        </For>
      </tbody>
    </table>
    <Show when={props.models.some((one) => one.role === "crew" && one.kind)}>
      <p class="hint">
        {t(
          "The crew works as your own agent and is not confined.",
          "作業係は、あなた自身の AI として動きます。秘書と違い、触れるものを制限していません。",
        )}
      </p>
    </Show>
    <Show when={props.models.some((one) => one.place)}>
      <p class="hint">
        {t(
          "Where a role has several, the first is asked. While it cannot answer, what it would read goes to the next one.",
          "1つの役に複数あるときは、上から順に使います。上が答えられない間は、読ませる文が次の AI へ渡ります。",
        )}
      </p>
    </Show>
    <p class="hint">
      {t(
        "They are changed in config.toml on the computer, so that nothing that reaches this page can loosen them.",
        "変えるには、パソコンで config.toml を書き直します。この画面に届くものが、勝手にゆるめられないようにするためです。",
      )}
    </p>
    <p>
      <a class="goes" href={files.to}>
        {t("What is written in the files", "設定ファイルの中身を見る")}
      </a>
    </p>
  </Section>
);

const FilesView = (props: { files: Settings["files"] }) => (
  <Section title={files.name}>
    <p class="lead">
      {t(
        "They are changed on the computer, not here.",
        "ここでは見るだけです。変えるには、パソコンでファイルを書き直します。",
      )}
    </p>
    <For each={props.files}>
      {(file) => (
        <Part name={file.name}>
          <p class="hint">
            <code>{file.path}</code>
          </p>
          <Show
            when={file.text !== null}
            fallback={<p>{t("Not there.", "まだありません。")}</p>}
          >
            <pre>{file.text}</pre>
          </Show>
        </Part>
      )}
    </For>
  </Section>
);

const keys = (): [string[], string][] => [
  [["N"], t("The next question, urgent ones first", "次の問いへ（急ぎが先）")],
  [["J", "K"], t("The next and the previous thing", "次の件へ、前の件へ")],
  [
    [isMac ? "⌘" : "Ctrl", "↵"],
    t(
      "Send what is chosen where one is",
      "いまいる問いを進める。急ぎの束では、選んだ返事を送る",
    ),
  ],
  [["[", "]"], t("The report before and after", "前の報告へ、次の報告へ")],
  [[isMac ? "⌘" : "Ctrl", "K"], t("Find", "探す")],
];

const LookView = () => (
  <Section title={t("Look and keys", "見た目とキー")}>
    <Part name={t("Brightness", "明るさ")}>
      <Filter
        label={t("Brightness", "明るさ")}
        value={look()}
        set={(to) => setLook(to as Look)}
        options={[
          ["", t("As the computer", "パソコンに合わせる")],
          ["light", t("Light", "明るい")],
          ["dark", t("Dark", "暗い")],
        ]}
      />
      <p class="hint">
        {t("It holds in this browser only.", "このブラウザーだけに効きます。")}
      </p>
    </Part>
    <Part name={t("Keys", "キーボード")}>
      <dl class="keys">
        <For each={keys()}>
          {([names, what]) => (
            <div>
              <dt>
                <For each={names}>{(name) => <kbd>{name}</kbd>}</For>
              </dt>
              <dd>{what}</dd>
            </div>
          )}
        </For>
      </dl>
    </Part>
  </Section>
);

/** All that is a part of the settings and no list of things. The lists are
 * pages of their own, which stand within the same frame. */
export function SettingsPage() {
  const reading = createReading<Settings>({ path: () => "/api/settings" });
  const Of = (props: { children: (told: () => Settings) => JSX.Element }) => (
    <Told from={reading}>{props.children}</Told>
  );
  return (
    <Index
      title={inSettings.title}
      sign={inSettings.sign}
      to={inSettings.to}
      within={inSettings}
      isOpen={false}
      list={
        <Switch
          fallback={
            <Empty>
              {t("There is no such page.", "このページはありません。")}
            </Empty>
          }
        >
          <Match when={one() === "models"}>
            <Of>{(told) => <ModelsView models={told().models} />}</Of>
          </Match>
          <Match when={one() === "times"}>
            <Of>{(told) => <TimesView times={told().times} />}</Of>
          </Match>
          <Match when={one() === "files"}>
            <Of>{(told) => <FilesView files={told().files} />}</Of>
          </Match>
          <Match when={one() === "devices"}>
            <DevicesView />
          </Match>
          <Match when={one() === "look"}>
            <LookView />
          </Match>
          <Match when={one() === "erase"}>
            <Section title={t("Erase", "残った言葉を消す")}>
              <EraseView />
            </Section>
          </Match>
        </Switch>
      }
    />
  );
}

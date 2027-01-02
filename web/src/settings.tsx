import type { JSX } from "@solidjs/web";
import { For, Match, Show, Switch } from "solid-js";
import { DevicesPage } from "./devices.tsx";
import { EraseView } from "./erase.tsx";
import { t } from "./language.ts";
import { type Look, look, setLook } from "./look.ts";
import { roles } from "./now.ts";
import { one } from "./route.ts";
import { createReading } from "./server.ts";
import {
  Detail,
  Empty,
  Filter,
  Group,
  Icon,
  Part,
  Split,
  Told,
} from "./ui.tsx";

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
    model.per_day === null
      ? t("No number a day", "1日の回数は決めていない")
      : t(`Up to ${model.per_day} a day`, `1日${model.per_day}回まで`),
    model.parallel &&
      t(`${model.parallel} at once`, `同時に${model.parallel}つまで`),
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
  <Detail
    kind={t("Settings", "設定")}
    mark="ok"
    state={t("As config.toml says", "config.toml のとおり")}
    title={t("Models and limits", "AI と上限")}
  >
    <table class="grid wide">
      <thead>
        <tr>
          <th>{t("Role", "役")}</th>
          <td>{t("Model", "使う AI")}</td>
          <td>{t("Limit", "上限")}</td>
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
        "変えるには、パソコンで config.toml を書き直します。画面から上限をゆるめられないようにするためです。",
      )}
    </p>
  </Detail>
);

const FilesView = (props: { files: Settings["files"] }) => (
  <Detail
    kind={t("Settings", "設定")}
    mark="off"
    state={t("Only to read", "見るだけ")}
    title={t("Files", "設定ファイル")}
  >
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
  </Detail>
);

const LookView = () => (
  <Detail
    kind={t("Settings", "設定")}
    mark="ok"
    state={t("This browser only", "このブラウザーだけ")}
    title={t("Look", "見た目")}
  >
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
  </Detail>
);

export function SettingsPage() {
  const reading = createReading<Settings>({ path: () => "/api/settings" });
  const open = () => one() ?? "models";
  const Choice = (props: {
    to: string;
    icon: string;
    name: string;
    line: string;
  }) => (
    <li class={["row", { on: open() === props.to }]}>
      <a
        href={`/settings/${props.to}`}
        aria-current={open() === props.to ? "true" : undefined}
      >
        <span class="state off">
          <Icon name={props.icon} />
        </span>
        <span class="row-title">{props.name}</span>
        <span class="row-line">{props.line}</span>
      </a>
    </li>
  );
  const Of = (props: { children: (told: () => Settings) => JSX.Element }) => (
    <Told from={reading}>{props.children}</Told>
  );
  return (
    <Split
      title={t("Settings", "設定")}
      to="/settings"
      isOpen={!!one()}
      list={
        <>
          <Group name={t("This page", "この画面")}>
            <Choice
              to="look"
              icon="settings"
              name={t("Look", "見た目")}
              line={t("Light or dark", "明るい、暗い")}
            />
            <Choice
              to="devices"
              icon="key"
              name={t("Devices and passkeys", "端末とパスキー")}
              line={t("Registering, logging out", "登録、ログアウト")}
            />
          </Group>
          <Group name="Akasha">
            <Choice
              to="models"
              icon="ais"
              name={t("Models and limits", "AI と上限")}
              line={t("Who does what", "どの AI が何をするか")}
            />
            <Choice
              to="files"
              icon="file"
              name={t("Files", "設定ファイル")}
              line={t("What is written in them", "書いてある中身")}
            />
            <Choice
              to="erase"
              icon="trash"
              name={t("Erase", "残った言葉を消す")}
              line={t("Remove a text for good", "探して、まとめて消す")}
            />
          </Group>
        </>
      }
    >
      <Switch
        fallback={
          <Empty>
            {t("There is no such page.", "このページはありません。")}
          </Empty>
        }
      >
        <Match when={open() === "models"}>
          <Of>{(told) => <ModelsView models={told().models} />}</Of>
        </Match>
        <Match when={open() === "files"}>
          <Of>{(told) => <FilesView files={told().files} />}</Of>
        </Match>
        <Match when={open() === "devices"}>
          <DevicesPage />
        </Match>
        <Match when={open() === "look"}>
          <LookView />
        </Match>
        <Match when={open() === "erase"}>
          <EraseView />
        </Match>
      </Switch>
    </Split>
  );
}

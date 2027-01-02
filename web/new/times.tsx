import { createEffect, createSignal, For, Show, untrack } from "solid-js";
import { t } from "../src/language.ts";
import { send } from "../src/server.ts";
import { Part } from "./index.tsx";
import { Section } from "./sections.tsx";
import { another, isSame, type KeptTimes, type Times, tidy } from "./times.ts";
import { Words } from "./ui.tsx";

interface Row {
  id: string;
  time: string;
}
type Kind = keyof Times;
type Rows = Record<Kind, Row[]>;
const KINDS: Kind[] = ["report", "daily"];

const names: Record<Kind, () => string> = {
  report: () => t("Reports", "報告"),
  daily: () => t("Day reports", "日報"),
};
const about: Record<Kind, () => string> = {
  report: () =>
    t(
      "What happened since the report before it, and what it asks of you that is not urgent.",
      "前の報告からあとにあったことと、急ぎではない確認を伝えます。",
    ),
  daily: () =>
    t(
      "What was done that day until then, what comes tomorrow and what comes after that.",
      "その日のその時刻までにやったことと、明日やること、今後やることをまとめます。",
    ),
};
const without: Record<Kind, () => string> = {
  report: () =>
    t(
      "No report is written. What is not urgent waits on the page of today, and you are told once that something waits.",
      "報告は書きません。急ぎではない確認は今日のページに出しておき、待っているものがあることだけを1通でお知らせします。",
    ),
  daily: () => t("No day report is written.", "日報は書きません。"),
};

const howMany = (times: Times) =>
  t(
    `Reports ${times.report.length} a day, day reports ${times.daily.length}`,
    `1日に 報告 ${times.report.length}回、日報 ${times.daily.length}回`,
  );

const rowsOf = (times: string[], turn: number): Row[] =>
  times.map((time) => ({ id: `${turn} ${time}`, time }));

export const TimesView = (props: { times: KeptTimes }) => {
  /** What the person changed, until the server tells it back, and the version
   * of what they changed it from. */
  const [draft, setDraft] = createSignal<{ rows: Rows; version: string }>();
  const [isSent, setSent] = createSignal(false);
  const [isSending, setSending] = createSignal(false);
  /** What is typed while the times are on their way would be lost. */
  const isHeld = () => isSending() || isSent();
  /** Counts how often what was typed was given up, which needs new fields. */
  const [turn, setTurn] = createSignal(0);
  const giveUp = () => {
    setDraft(undefined);
    setSent(false);
    setTurn(turn() + 1);
    focus("report", ".acts");
  };
  const places: Partial<Record<Kind, HTMLDivElement>> = {};
  let added = 0;
  const rows = (): Rows =>
    draft()?.rows ?? {
      report: rowsOf(props.times.report, turn()),
      daily: rowsOf(props.times.daily, turn()),
    };
  const times = (): Times => ({
    report: rows().report.map(({ time }) => time),
    daily: rows().daily.map(({ time }) => time),
  });
  const isChanged = () => !isSame(props.times, times());
  const isUnfinished = () => KINDS.some((kind) => times()[kind].includes(""));
  const isOld = () => {
    const from = draft()?.version;
    return from !== undefined && from !== props.times.version;
  };
  createEffect(
    () => isSent() && (isOld() || !isChanged()),
    (isKept) => {
      if (isKept) giveUp();
    },
  );
  const change = (kind: Kind, to: Row[]) =>
    setDraft({
      rows: { ...rows(), [kind]: to },
      version: draft()?.version ?? props.times.version,
    });
  const focus = (kind: Kind, what: string) =>
    requestAnimationFrame(() =>
      [...(places[kind]?.querySelectorAll<HTMLElement>(what) ?? [])]
        .at(-1)
        ?.focus(),
    );
  const add = (kind: Kind) => {
    const time = another(times()[kind]);
    change(kind, [...rows()[kind], { id: `+${++added}`, time }]);
    focus(kind, "input");
  };
  const remove = (kind: Kind, id: string) => {
    change(
      kind,
      rows()[kind].filter((row) => row.id !== id),
    );
    focus(kind, ".acts");
  };
  const keep = async () => {
    if (isHeld()) return;
    setSending(true);
    const fields = KINDS.flatMap((kind) =>
      tidy(times()[kind]).map((time): [string, string] => [kind, time]),
    );
    fields.push(["version", draft()?.version ?? props.times.version]);
    const isKept = await send(
      "/settings/times",
      fields,
      t("The times are kept", "時刻を変えました"),
    );
    setSent(isKept);
    setSending(false);
  };
  return (
    <Section title={t("Times of the reports", "報告と日報の時刻")}>
      <p class="lead">
        {t(
          "The secretary writes at these times and tells you once it has. What is urgent does not wait for them.",
          "この時刻に秘書が書き、書けたらお知らせします。急ぎの確認は、時刻を待たずにお知らせします。",
        )}
      </p>
      <Show when={!props.times.writable}>
        <p class="hint">
          <Words
            of={t(
              "The file with the settings cannot be written from here. Change `config.toml` on the computer.",
              "ここからは設定ファイルを書き換えられません。パソコンで `config.toml` を直してください。",
            )}
          />
        </p>
      </Show>
      <For each={KINDS}>
        {(kind) => (
          <Part name={names[kind]()}>
            <p class="hint">{about[kind]()}</p>
            <div
              class="times"
              ref={(place) => {
                places[kind] = place;
              }}
            >
              <Show
                when={rows()[kind].length}
                fallback={<p class="none">{without[kind]()}</p>}
              >
                <ul>
                  <For each={rows()[kind]} keyed={(row) => row.id}>
                    {(row) => (
                      <li>
                        <input
                          type="time"
                          disabled={!props.times.writable || isHeld()}
                          aria-label={names[kind]()}
                          // Not followed: a browser tells a time that is half
                          // typed as none, and would lose it if told so.
                          value={untrack(() => row().time)}
                          onInput={(event) => {
                            const time = event.currentTarget.value;
                            change(
                              kind,
                              rows()[kind].map((one) =>
                                one.id === row().id ? { ...one, time } : one,
                              ),
                            );
                          }}
                        />
                        <Show when={props.times.writable}>
                          <button
                            type="button"
                            class="acts"
                            disabled={isHeld()}
                            aria-label={t(
                              `Remove ${row().time}`,
                              `${row().time} を消す`,
                            )}
                            onClick={() => remove(kind, row().id)}
                          >
                            {t("Remove", "消す")}
                          </button>
                        </Show>
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
              <Show when={props.times.writable}>
                <button
                  type="button"
                  class="acts"
                  disabled={isHeld()}
                  onClick={() => add(kind)}
                >
                  {t("Add a time", "時刻を足す")}
                </button>
              </Show>
            </div>
          </Part>
        )}
      </For>
      <Show when={!isSent() && (isChanged() || isUnfinished())}>
        <div class="to-keep">
          <Show
            when={!isOld()}
            fallback={
              <p role="alert">
                {t(
                  "The times were changed elsewhere meanwhile, so yours cannot be kept. Read them anew, and change them again.",
                  "この間に、別の所で時刻が変わりました。このままでは保存できません。読み直してから、もう一度変えてください。",
                )}
              </p>
            }
          >
            <p>
              {t("Not kept yet: ", "まだ保存していません。")}
              <Show
                when={!isUnfinished()}
                fallback={t(
                  "a time is not filled in. Fill it in or remove it.",
                  "入っていない時刻があります。入れるか、消してください。",
                )}
              >
                <strong>
                  {howMany({
                    report: tidy(times().report),
                    daily: tidy(times().daily),
                  })}
                </strong>
              </Show>
            </p>
          </Show>
          <div class="bar">
            <Show when={!isOld()}>
              <button
                type="button"
                class="go"
                disabled={isUnfinished()}
                onClick={() => void keep()}
              >
                {t("Keep these times", "この時刻にする")}
              </button>
            </Show>
            <button type="button" onClick={() => isHeld() || giveUp()}>
              {isOld()
                ? t("Read them anew", "読み直す")
                : t("As before", "元に戻す")}
            </button>
          </div>
        </div>
      </Show>
      <p class="hint">
        {t(
          "The diary has no time. The secretary writes it when it feels like it.",
          "日記に時刻はありません。秘書が、書きたくなったときに書きます。",
        )}
      </p>
    </Section>
  );
};

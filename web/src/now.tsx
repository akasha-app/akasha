import { For, Show } from "solid-js";
import { span, t, time } from "./language.ts";
import {
  isBelow,
  type Now,
  outcomeWords,
  problemWords,
  type Run,
  resets,
  roles,
  runTitle,
  type Spent,
  summary,
  today,
  waitPlace,
  waits,
  waitTitle,
  wentWell,
  who,
  whyWords,
} from "./now.ts";
import { clock } from "./server.ts";
import { Facts, Group, Part, Problems, Row } from "./ui.tsx";

const Meter = (props: { whose: string; spent: Spent }) => {
  const hold = () => Math.round(props.spent.share * 100);
  return (
    <Part
      name={t(
        `Usage limits: ${roles[props.whose]?.() ?? props.whose}`,
        `${roles[props.whose]?.() ?? props.whose}の利用枠`,
      )}
    >
      <For each={props.spent.limits}>
        {(limit) => (
          <div class={["meter", { full: limit.percent >= hold() }]}>
            <svg
              viewBox="0 0 100 6"
              preserveAspectRatio="none"
              aria-hidden="true"
            >
              <rect width="100" height="6" class="track" />
              <rect
                width={Math.min(100, limit.percent)}
                height="6"
                class="used"
              />
              <rect x={hold()} width=".6" height="6" class="hold" />
            </svg>
            <b>{limit.percent}%</b>
            <small>
              {t(`Held back past ${hold()}%.`, `${hold()}% で止める。`)}{" "}
              {resets(limit.resets)}
            </small>
          </div>
        )}
      </For>
      <small class="read">
        {t(
          `As read at ${time(props.spent.at)}`,
          `${time(props.spent.at)} の時点`,
        )}
      </small>
    </Part>
  );
};

export const runMark = (run: Run) =>
  run.outcome ? (wentWell(run) ? "ok" : "bad") : "run";

const RunRow = (props: { now: Now; run: Run }) => (
  <Row
    to={`/journal/${props.run.run}`}
    mark={runMark(props.run)}
    title={runTitle(props.now, props.run)}
    line={`${who(props.run)} · ${outcomeWords(props.run)}`}
    at={
      props.run.outcome
        ? time(props.run.ended ?? props.run.started)
        : span(props.run.started, clock())
    }
  />
);

export function NowPage(props: { now: Now }) {
  const ended = () => props.now.latest.filter((run) => run.outcome);
  return (
    <article class="now">
      <h1>{t("Now", "いま")}</h1>
      <p class="lead">{summary(props.now)}</p>
      <Problems of={props.now.problems.filter(isBelow).map(problemWords)} />
      <div class="columns">
        <div>
          <Show when={waits(props.now)}>
            <Group
              name={t("Waits for you", "あなたを待っている")}
              count={waits(props.now)}
            >
              <Row
                to="/"
                mark="you"
                title={t("Answer on the Desk", "待っているものを見る")}
                line={t(
                  `Questions: ${props.now.questions ?? 0}, reports: ${props.now.unread_reports}`,
                  `返事がいるもの ${props.now.questions ?? 0}件、報告 ${props.now.unread_reports}件`,
                )}
                at=""
              />
            </Group>
          </Show>
          <Show when={props.now.running.length}>
            <Group
              name={t("Running", "動いている")}
              count={props.now.running.length}
            >
              <For each={props.now.running}>
                {(run) => <RunRow now={props.now} run={run} />}
              </For>
            </Group>
          </Show>
          <Show when={props.now.waiting.length}>
            <Group
              name={t("Waits to start", "始まるのを待っている")}
              count={props.now.waiting.length}
            >
              <For each={props.now.waiting}>
                {(one) => (
                  <Row
                    to={waitPlace(props.now, one)}
                    mark="later"
                    title={waitTitle(props.now, one)}
                    line={`${who(one)} · ${whyWords(one.why)}`}
                    at={
                      one.until
                        ? t(
                            `from ${time(one.until)}`,
                            `${time(one.until)} から`,
                          )
                        : ""
                    }
                  />
                )}
              </For>
            </Group>
          </Show>
          <Show when={ended().length}>
            <Group name={t("Ended lately", "最近終わった")}>
              <For each={ended()}>
                {(run) => <RunRow now={props.now} run={run} />}
              </For>
            </Group>
          </Show>
        </div>
        <div>
          <For each={Object.keys(props.now.usage)}>
            {(whose) => (
              <Show when={props.now.usage[whose]}>
                {(spent) => <Meter whose={whose} spent={spent()} />}
              </Show>
            )}
          </For>
          <Part name={t("Used today", "今日の回数")}>
            <ul>
              <For each={today(props.now)}>{(line) => <li>{line}</li>}</For>
            </ul>
          </Part>
          <Part name="Akasha">
            <Facts
              of={[
                [
                  t("Runs since", "動き始め"),
                  props.now.serving
                    ? time(props.now.serving)
                    : t("Does not run", "動いていない"),
                ],
                [
                  t("At login", "ログイン時"),
                  props.now.at_login?.works
                    ? t("Starts by itself", "自動で始まる")
                    : t(
                        "Does not start by itself. `akasha install service` has it do so.",
                        "自動では始まらない。`akasha install service` で始まるようになる。",
                      ),
                ],
              ]}
            />
          </Part>
        </div>
      </div>
    </article>
  );
}

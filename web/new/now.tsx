import type { JSX } from "@solidjs/web";
import { createMemo, For, Show } from "solid-js";
import type { CrewQuestion, Desk } from "../src/desk.ts";
import { span, t, time } from "../src/language.ts";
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
  today,
  waitPlace,
  waits,
  waitTitle,
  wentWell,
  who,
  whyWords,
} from "../src/now.ts";
import { clock, createReading } from "../src/server.ts";
import { summary } from "./busy.ts";
import { Facts, Group, Index, Part, Row, State } from "./index.tsx";
import { RunInPlace } from "./telling.tsx";
import { Ref } from "./ui.tsx";
import { Problems } from "./unable.tsx";

/** How much of something is used up. */
const Gauge = (props: {
  name: string;
  percent: number;
  /** Past which the work is held back. */
  hold: number;
  children: JSX.Element;
}) => (
  <div class={["gauge", { full: props.percent >= props.hold }]}>
    <p>
      <span>{props.name}</span>
      <b>{Math.round(props.percent)}%</b>
    </p>
    <svg viewBox="0 0 100 5" preserveAspectRatio="none" aria-hidden="true">
      <rect width="100" height="5" class="track" />
      <rect width={Math.min(100, props.percent)} height="5" class="used" />
      <rect x={props.hold} width=".7" height="5" class="hold" />
    </svg>
    <small>{props.children}</small>
  </div>
);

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
          <Gauge
            name={resets(limit.resets)}
            percent={limit.percent}
            hold={hold()}
          >
            {t(`Held back past ${hold()}%`, `${hold()}% で止める`)}
          </Gauge>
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

const runMark = (run: Run) =>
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

const ended = (run: Run) => (run.ended ? new Date(run.ended) : clock());

/** A run as it goes. One that ends while it is watched stays, and says how. */
const Watched = (props: { now: Now; run: Run; waits?: CrewQuestion }) => {
  const held = () => !props.run.outcome && props.waits;
  return (
    <article class={["watched", { stands: !!held() }]}>
      <RunInPlace
        run={props.run.run}
        head={() => (
          <>
            <h3>
              <a class="goes" href={`/journal/${props.run.run}`}>
                {runTitle(props.now, props.run)}
              </a>
            </h3>
            <p class="watched-state">
              <State
                mark={held() ? "you" : runMark(props.run)}
                words={
                  held()
                    ? t("Waits for your answer", "あなたの返事を待っている")
                    : outcomeWords(props.run)
                }
              />
              <span>{span(props.run.started, ended(props.run))}</span>
              <span class="of-whom">{who(props.run)}</span>
              <Ref kind="journal" of={props.run.run} />
            </p>
            <Show when={held()}>
              {(question) => (
                <p class="watched-ask">
                  <span>
                    {t("It asks whether it may run ", "次を実行してよいか：")}
                    <code>{question().what.replace(/\s*\\\n\s*/g, " ")}</code>
                  </span>
                  <a class="button go" href={`/wait/crew:${question().id}`}>
                    {t("Answer", "答える")}
                  </a>
                </p>
              )}
            </Show>
          </>
        )}
      />
    </article>
  );
};

export function NowPage(props: { now: Now }) {
  const desk = createReading<Desk>({ path: () => "/api/desk" });
  const asked = () => desk.told()?.crew ?? [];
  const held = () =>
    props.now.running.filter(({ run }) =>
      asked().some((question) => question.run === run),
    ).length;
  const ofAll = () => [...props.now.running, ...props.now.latest];
  const watched = createMemo((had: number[] = []) => [
    ...new Set([...had, ...props.now.running.map(({ run }) => run)]),
  ]);
  const isWatched = (run: number) => watched().includes(run);
  const over = () =>
    props.now.latest.filter((one) => one.outcome && !isWatched(one.run));
  return (
    <Index
      title={t("Now", "いま")}
      sign="now"
      to="/now"
      isOpen={false}
      list={
        <div class="now">
          <div class="now-band">
            <p>{summary(props.now, held())}</p>
            <Show when={waits(props.now)}>
              {(many) => (
                <a class="goes" href="/">
                  {t(
                    `Waits for you: ${many()}`,
                    `あなたを待っているもの ${many()}件`,
                  )}
                </a>
              )}
            </Show>
          </div>
          <Problems of={props.now.problems.filter(isBelow).map(problemWords)} />
          <Show when={watched().length}>
            <section class="now-runs">
              <h2 class="hush">{t("At work", "動いている実行")}</h2>
              <For each={watched()}>
                {(run) => (
                  <Show when={ofAll().find((one) => one.run === run)}>
                    {(run) => (
                      <Watched
                        now={props.now}
                        run={run()}
                        waits={asked().find((one) => one.run === run().run)}
                      />
                    )}
                  </Show>
                )}
              </For>
            </section>
          </Show>
          <div class="now-rest">
            <div>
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
              <Show when={over().length}>
                <Group name={t("Ended lately", "最近終わった")}>
                  <For each={over()}>
                    {(run) => <RunRow now={props.now} run={run} />}
                  </For>
                </Group>
              </Show>
            </div>
            <aside class="beside" aria-label={t("Details", "詳細")}>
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
            </aside>
          </div>
        </div>
      }
    />
  );
}

import { For, Show } from "solid-js";
import { byDay, span, t, time } from "../src/language.ts";
import type { Run } from "../src/now.ts";
import { isCrews, outcomeWords, runTitle, wentWell, who } from "../src/now.ts";
import type { OneRun, Runs } from "../src/records.ts";
import { clock, createReading, send } from "../src/server.ts";
import { Facts, Filter, Group, Index, More, Row, Single } from "./index.tsx";
import { createLimit } from "./list.ts";
import { asked, one, show } from "./route.ts";
import { OfTask } from "./tasks.tsx";
import { Transcript } from "./transcript.tsx";
import { Empty, Fold, Ref, Told, Warn } from "./ui.tsx";

const runMark = (run: Run) =>
  run.outcome ? (wentWell(run) ? "ok" : "bad") : "run";

const word = (value: unknown) => (typeof value === "string" ? value : "");

/** What it used up. */
const Spent = (props: { of: OneRun }) => {
  const spent = () =>
    props.of.entries.findLast(({ kind }) => kind === "usage")?.body;
  const cost = () => {
    const spend = spent()?.cost;
    return Array.isArray(spend) ? spend.join(" ") : undefined;
  };
  const context = () => {
    const [used, size] = [Number(spent()?.used), Number(spent()?.size)];
    if (!size) return undefined;
    const share = Math.round((used / size) * 100);
    return t(
      `${share}% (${used.toLocaleString()} of ${size.toLocaleString()} tokens)`,
      `${share}%（${used.toLocaleString()} / ${size.toLocaleString()} トークン）`,
    );
  };
  return (
    <Show when={cost() || context()}>
      <Fold name={t("Full record", "くわしい記録")}>
        <Facts
          of={[
            [t("Cost", "費用"), cost()],
            [t("Context", "文脈の量"), context()],
          ]}
        />
      </Fold>
    </Show>
  );
};

const RunView = (props: { of: OneRun }) => {
  const run = () => props.of.run;
  const isLive = () => !run().outcome;
  /** How long it took, or takes so far. */
  const took = () => {
    const { started, ended } = run();
    if (!ended) return span(started, clock());
    return Date.parse(ended) - Date.parse(started) < 60_000
      ? t("under a minute", "1分未満")
      : span(started, new Date(ended));
  };
  /** Those that how it stands does not name already. */
  const hosts = () =>
    props.of.entries
      .filter(({ kind }) => kind === "host")
      .map(({ body }) => word(body.host))
      .filter((host) => !run().hosts?.includes(host));
  const stop = () =>
    void send(
      "/crew",
      { do: "stop", errand: String(run().errand), run: String(run().run) },
      t("Stopping it", "止めています"),
    );
  return (
    <Single
      kind={`${t("Run", "実行")} ${run().run}`}
      sign="runs"
      mark={runMark(run())}
      state={outcomeWords(run())}
      title={runTitle(props.of, run())}
      under={
        <>
          <span>{who(run())}</span>
          <time>{time(run().started)}</time>
          <span>{took()}</span>
        </>
      }
      record={<Spent of={props.of} />}
      bar={
        <Show when={isLive() && isCrews(run())}>
          <button type="button" class="stop" onClick={stop}>
            {t("Stop it", "止める")}
          </button>
        </Show>
      }
    >
      <Show when={hosts().length}>
        <Warn>
          {t(
            `It was not let through to ${hosts().join(", ")}.`,
            `${hosts().join("、")} への通信を止めました。`,
          )}
        </Warn>
      </Show>
      <Show
        when={isLive() || props.of.entries.length}
        fallback={
          <Empty>
            {t(
              "Nothing is kept of this run.",
              "この実行の記録は残っていません。",
            )}
          </Empty>
        }
      >
        <Transcript
          run={run().run}
          entries={props.of.entries}
          foot={
            isLive()
              ? t(
                  "What comes next is added here. This is only to look at.",
                  "続きが出ると、ここに足されます。ここは見るだけです。",
                )
              : t("The run is over.", "この実行は終わりました。")
          }
        />
      </Show>
      <Show when={props.of.task || props.of.items.length}>
        <p class="refs">
          <Show when={props.of.task}>{(task) => <OfTask task={task()} />}</Show>
          <For each={props.of.items}>{(n) => <Ref kind="inbox" of={n} />}</For>
        </p>
      </Show>
    </Single>
  );
};

const OneRunView = (props: { id: string }) => {
  const reading = createReading<OneRun>({
    path: () => `/api/journal/${encodeURIComponent(props.id)}`,
  });
  return <Told from={reading}>{(of) => <RunView of={of()} />}</Told>;
};

export function RunsPage() {
  const part = () => {
    const whose = asked("whose");
    return whose === "secretary" || whose === "crew" ? whose : "all";
  };
  const asks = (part: string) => (part === "all" ? "" : `?whose=${part}`);
  const { limit, raise } = createLimit(part);
  const reading = createReading<Runs>({
    path: () => (one() ? undefined : `/api/journal?limit=${limit()}`),
  });
  const runs = () =>
    (reading.told()?.runs ?? []).filter(
      (run) => part() === "all" || isCrews(run) === (part() === "crew"),
    );
  return (
    <Index
      title={t("Journal", "実行")}
      sign="runs"
      to={`/journal${asks(part())}`}
      isOpen={!!one()}
      tools={
        <Filter
          label={t("Whose runs", "だれの実行")}
          value={part()}
          set={(part) => show(asks(part))}
          options={[
            ["all", t("All", "すべて")],
            ["secretary", t("Secretary", "秘書")],
            ["crew", t("Crew", "作業係")],
          ]}
        />
      }
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <p>
                <a class="goes" href="/now">
                  {t("What runs now", "いま動いているもの")}
                </a>
              </p>
              <For
                each={byDay(runs(), (run) => run.started, clock())}
                keyed={(day) => day.name}
                fallback={
                  <Empty>
                    {t("Nothing ran yet.", "実行はまだありません。")}
                  </Empty>
                }
              >
                {(day) => (
                  <Group name={day().name}>
                    <For each={day().of} keyed={(run) => run.run}>
                      {(run) => (
                        <Row
                          to={`/journal/${run().run}${asks(part())}`}
                          mark={runMark(run())}
                          title={runTitle(told(), run())}
                          line={`${who(run())} · ${outcomeWords(run())}`}
                          at={time(run().started)}
                        />
                      )}
                    </For>
                  </Group>
                )}
              </For>
              <More when={told().more} more={raise} />
              <p class="hint">
                {t(
                  "What a run did is kept for 30 days.",
                  "実行の中身は30日残ります。",
                )}
              </p>
            </>
          )}
        </Told>
      }
    >
      <Show when={one()} keyed>
        {(id) => <OneRunView id={id} />}
      </Show>
    </Index>
  );
}

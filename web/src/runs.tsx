import { createSignal, For, Show } from "solid-js";
import { byDay, span, t, time } from "./language.ts";
import { createLimit, createOpen } from "./list.ts";
import { isCrews, outcomeWords, runTitle, who } from "./now.ts";
import { runMark } from "./now.tsx";
import { type Entry, type OneRun, type Runs, showEntry } from "./records.ts";
import { asked, one, show } from "./route.ts";
import { clock, createReading, send } from "./server.ts";
import {
  Detail,
  Empty,
  Filter,
  Fold,
  Group,
  Icon,
  More,
  Prose,
  Ref,
  Row,
  Split,
  Told,
} from "./ui.tsx";

const EntryView = (props: { entry: Entry }) => {
  const shown = () => showEntry(props.entry);
  return (
    <li class={{ bad: !!shown().bad, think: props.entry.kind === "thought" }}>
      <Icon name={shown().icon} />
      <div>
        <p class="entry-head">
          <span>{shown().name}</span>
          <time>{time(props.entry.at)}</time>
        </p>
        <Prose text={shown().words} html={props.entry.html} />
        <Show when={shown().more}>
          <Fold name={t("All of it", "すべて見る")}>
            <pre>{shown().more}</pre>
          </Fold>
        </Show>
      </div>
    </li>
  );
};

/** Whether the person wants to see what the AI thought, from run to run. */
const [thoughts, setThoughts] = createSignal(true);

const RunView = (props: { of: OneRun }) => {
  const run = () => props.of.run;
  const isLive = () => !run().outcome;
  const entries = () =>
    props.of.entries.filter((entry) => thoughts() || entry.kind !== "thought");
  const stop = () =>
    send(
      "/crew",
      { do: "stop", errand: String(run().errand), run: String(run().run) },
      t("Stopping it", "止めています"),
    );
  return (
    <Detail
      kind={`${t("Run", "実行")} ${run().run} · ${who(run())}`}
      mark={runMark(run())}
      state={outcomeWords(run())}
      title={runTitle(props.of, run())}
      grows={isLive()}
      bar={
        isLive() &&
        isCrews(run()) && (
          <button type="button" class="stop" onClick={stop}>
            {t("Stop it", "止める")}
          </button>
        )
      }
    >
      <div class="run-head">
        <p class="refs">
          <Show when={props.of.task}>
            {(task) => <Ref kind="tasks" of={task()} />}
          </Show>
          <For each={props.of.items}>{(n) => <Ref kind="inbox" of={n} />}</For>
          <span class="hint">
            {t(
              `${time(run().started)}, ${span(run().started, run().ended ? new Date(run().ended as string) : clock())}`,
              `${time(run().started)} から ${span(run().started, run().ended ? new Date(run().ended as string) : clock())}`,
            )}
          </span>
        </p>
        <button
          type="button"
          class="plain"
          onClick={() => setThoughts((shown) => !shown)}
        >
          {thoughts()
            ? t("Hide the thoughts", "考えを隠す")
            : t("Show the thoughts", "考えも出す")}
        </button>
      </div>
      <ol class="journal">
        <For
          each={entries()}
          fallback={
            <Show when={!isLive()}>
              <li>
                <Icon name="dash" />
                <p class="hint">
                  {t(
                    "Nothing is kept of this run.",
                    "この実行の記録は残っていません。",
                  )}
                </p>
              </li>
            </Show>
          }
        >
          {(entry) => <EntryView entry={entry} />}
        </For>
        <Show when={isLive()}>
          <li class="live">
            <Icon name="play" />
            <p class="hint">
              {t(
                "What comes next is added here.",
                "続きが出ると、ここに足されます。",
              )}
            </p>
          </li>
        </Show>
      </ol>
    </Detail>
  );
};

const OneRunView = (props: { id: string }) => {
  const reading = createReading<OneRun>({
    path: () => `/api/journal/${props.id}`,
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
    path: () => `/api/journal?limit=${limit()}`,
  });
  const runs = () =>
    (reading.told()?.runs ?? []).filter(
      (run) => part() === "all" || isCrews(run) === (part() === "crew"),
    );
  const open = createOpen(part, () => runs().map((run) => run.run));
  return (
    <Split
      title={t("Journal", "実行")}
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
                    <For each={day().of}>
                      {(run) => (
                        <Row
                          to={`/journal/${run.run}${asks(part())}`}
                          on={open() === String(run.run)}
                          mark={runMark(run)}
                          title={runTitle(told(), run)}
                          line={`${who(run)} · ${outcomeWords(run)}`}
                          at={time(run.started)}
                        />
                      )}
                    </For>
                  </Group>
                )}
              </For>
              <More when={told().more} more={raise} />
              <p class="foot">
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
      <Show when={open()} keyed>
        {(id) => <OneRunView id={id} />}
      </Show>
    </Split>
  );
}

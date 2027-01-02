import { createMemo, For, Show } from "solid-js";
import type { Desk, Wait } from "../src/desk.ts";
import { t, time } from "../src/language.ts";
import {
  byWords,
  type Errand,
  errandState,
  eventWords,
  isClosed,
  isUnanswered,
  type Noted,
  type OneTask,
  type Task,
  taskLine,
} from "../src/records.ts";
import { createReading, send } from "../src/server.ts";
import { Ask } from "./asked.tsx";
import {
  Facts,
  Filter,
  Group,
  Index,
  More,
  Part,
  Row,
  Single,
  State,
} from "./index.tsx";
import { createLimit } from "./list.ts";
import { askKey, asksOf, taskOf } from "./matters.ts";
import { Prose } from "./prose.tsx";
import { asked, one, show } from "./route.ts";
import { groupsOf, markOfTask } from "./things.ts";
import { Empty, Fold, Out, Ref, Told } from "./ui.tsx";

/** All that is asked about one task, answered as in the report. What was
 * answered stays told of. */
const Asked = (props: { desk: Desk; waits: Wait[] }) => {
  const asks = createMemo((had: string[] = []) => [
    ...new Set([...had, ...props.waits.map(askKey)]),
  ]);
  const wait = (ask: string) =>
    props.waits.find((wait) => askKey(wait) === ask);
  return (
    <For each={asks()}>
      {(ask) => (
        <div class="form" data-asks>
          <Ask isApart ask={ask} desk={props.desk} wait={wait(ask)} />
        </div>
      )}
    </For>
  );
};

/** The way to a task, by its name. */
export const OfTask = (props: { task: number }) => {
  const reading = createReading<OneTask>({
    path: () => `/api/tasks/${props.task}`,
  });
  return <Ref kind="tasks" of={props.task} name={reading.told()?.task.title} />;
};

const ErrandView = (props: { errand: Errand }) => {
  const state = () => errandState(props.errand);
  const end = (what: "stop" | "drop", done: string) =>
    void send("/crew", { do: what, errand: String(props.errand.errand) }, done);
  const Told = () => <Prose text={props.errand.text} isOurs keepsLines />;
  return (
    <div class="errand">
      <p>
        <State mark={state()[0]} words={state()[1]} />
        <span class="hint">{time(props.errand.updated)}</span>
        <Show when={props.errand.run}>
          {(run) => <Ref kind="journal" of={run()} />}
        </Show>
        <Show when={props.errand.state === "running" && !props.errand.stopped}>
          <button
            type="button"
            onClick={() => end("stop", t("Stopping it", "止めています"))}
          >
            {t("Stop", "止める")}
          </button>
        </Show>
        <Show when={props.errand.state === "waiting"}>
          <button
            type="button"
            onClick={() => end("drop", t("Called off", "取りやめました"))}
          >
            {t("Call off", "取りやめる")}
          </button>
        </Show>
      </p>
      <Show when={props.errand.about} fallback={<Told />}>
        {(about) => (
          <>
            <p class="as-typed">{about()}</p>
            <Fold name={t("What it was told", "頼んだこと")}>
              <Told />
            </Fold>
          </>
        )}
      </Show>
      <p>
        <code>{props.errand.folder}</code>
      </p>
    </div>
  );
};

/** What happened to a task, the latest first. */
const Timeline = (props: { of: Noted[]; isCut: boolean }) => (
  <>
    <ol class="timeline">
      <For each={props.of} keyed={false}>
        {(noted) => (
          <li>
            <p class="timeline-head">
              <strong>{eventWords(noted())}</strong>
              <span>{byWords(noted().by)}</span>
              <time>{time(noted().at)}</time>
            </p>
            <For each={[noted().text, noted().note]} keyed={false}>
              {(words) => (
                <Show when={words()}>
                  {(text) => <Prose text={text()} keepsLines />}
                </Show>
              )}
            </For>
            <Show when={Object.keys(noted().before ?? {}).length}>
              <Fold name={t("As it was before", "前の内容")}>
                <pre>{JSON.stringify(noted().before, null, 2)}</pre>
              </Fold>
            </Show>
          </li>
        )}
      </For>
    </ol>
    <Show when={props.isCut}>
      <p class="hint">
        {t(
          "What was before this is not shown.",
          "これより前は出していません。",
        )}
      </p>
    </Show>
  </>
);

const TaskView = (props: { of: OneTask; desk?: Desk }) => {
  const task = () => props.of.task;
  const act = (what: "now" | "drop", done: string) =>
    void send("/tasks", { do: what, task: task().ref }, done);
  // How it ended is read here, whether or not that can wait.
  const waits = () => {
    const { desk } = props;
    if (!desk) return [];
    const ended = desk.reports.map(({ id }) => ({ wait: `report:${id}` }));
    return asksOf(desk, ended).filter((wait) => taskOf(wait) === task().id);
  };
  const isBeingRead = () =>
    waits().some(
      (wait) =>
        wait.kind === "report" && wait.report.at === props.of.report?.at,
    );
  const isAsked = () => isUnanswered(task());
  /** What was answered already, while the rest still is asked. */
  const answered = () =>
    (isAsked() ? task().parts : []).flatMap(
      ({ ask, answer }): [string, string][] => (answer ? [[ask, answer]] : []),
    );
  return (
    <Single
      kind={t(`Task ${task().id}`, `仕事 ${task().id}`)}
      sign="tasks"
      mark={markOfTask(task())[0]}
      state={markOfTask(task())[1]}
      title={task().title}
      under={
        <>
          <Show when={!isClosed(task()) && task().at}>
            {(at) => (
              <span>
                {t(`Comes up ${time(at())}`, `${time(at())} に始める`)}
              </span>
            )}
          </Show>
          <Show when={task().every}>
            {(every) => (
              <span>
                {t(`Repeats: ${every().rule}`, `くり返し：${every().rule}`)}
              </span>
            )}
          </Show>
          <Show when={task().hold?.by}>
            {(by) => (
              <span>
                {t(`Held by ${byWords(by())}`, `${byWords(by())} が進めている`)}
              </span>
            )}
          </Show>
        </>
      }
      bar={
        // A question has the way to drop its task beside it.
        <Show when={!isClosed(task()) && !isAsked()}>
          <button
            type="button"
            onClick={() =>
              act(
                "now",
                t("It goes on with the next run", "次の実行で進めます"),
              )
            }
          >
            {t("Work on it now", "いま進める")}
          </button>
          <button
            type="button"
            class="stop"
            onClick={() => act("drop", t("Dropped", "仕事をやめました"))}
          >
            {t("Drop it", "やめる")}
          </button>
        </Show>
      }
      record={
        <Fold name={t("Full record", "くわしい記録")}>
          <Timeline of={props.of.log} isCut={props.of.log_more} />
          <Facts
            of={[
              [t("Last changed", "変わった時刻"), time(task().updated)],
              [
                t("Last run", "最後の実行"),
                props.of.run && <Ref kind="journal" of={props.of.run} />,
              ],
            ]}
          />
        </Fold>
      }
    >
      <Show when={props.desk}>
        {(desk) => <Asked desk={desk()} waits={waits()} />}
      </Show>
      <Show when={isAsked() && task().state === "due"}>
        <p class="hint">
          {t(
            "Its time is over, and the secretary goes on with the next run. You can still answer.",
            "決めた時刻を過ぎたので、次の実行で秘書が進めます。返事はまだできます。",
          )}
        </p>
      </Show>
      <Facts
        of={[
          ...answered(),
          [t("Why", "理由"), task().why],
          [t("Next", "次にすること"), task().next],
          [t("Waits for", "待っているもの"), task().waits_for],
          [
            t("Wanted by", "返事の期限"),
            !isAsked() && task().until && time(task().until as string),
          ],
          [t("Because", "期限の理由"), !isAsked() && task().because],
          [t("Question", "聞いたこと"), !isAsked() && task().question],
          [t("Answer", "返事"), task().answer],
        ]}
      />
      <Show when={props.of.link}>
        {(link) => (
          <p>
            <Out link={link()} />
          </p>
        )}
      </Show>
      <Show when={!isBeingRead() && props.of.report}>
        {(report) => (
          <Part name={t("Report", "報告")}>
            <Prose isOurs text={report().text} html={report().html} />
          </Part>
        )}
      </Show>
      <Show when={props.of.errands.length}>
        <Part name={t("Handed to the crew", "作業係に頼んだこと")}>
          <For each={props.of.errands} keyed={(errand) => errand.errand}>
            {(errand) => <ErrandView errand={errand()} />}
          </For>
        </Part>
      </Show>
    </Single>
  );
};

const OneTaskView = (props: { id: string }) => {
  const reading = createReading<OneTask>({
    path: () => `/api/tasks/${encodeURIComponent(props.id)}`,
  });
  const desk = createReading<Desk>({ path: () => "/api/desk" });
  return (
    <Told from={reading}>
      {(of) => <TaskView of={of()} desk={desk.told()} />}
    </Told>
  );
};

export function TasksPage() {
  const part = () => (asked("closed") === undefined ? "open" : "closed");
  const asks = (part: string) => (part === "closed" ? "?closed" : "");
  const { limit, raise } = createLimit(part);
  const reading = createReading<{ tasks: Task[]; more: boolean }>({
    path: () =>
      one()
        ? undefined
        : `/api/tasks?${part() === "closed" ? "closed&" : ""}limit=${limit()}`,
  });
  const groups = () => groupsOf(reading.told()?.tasks ?? []);
  return (
    <Index
      title={t("Tasks", "仕事")}
      sign="tasks"
      to={`/tasks${asks(part())}`}
      isOpen={!!one()}
      tools={
        <Filter
          label={t("Which tasks", "見る仕事")}
          value={part()}
          set={(part) => show(asks(part))}
          options={[
            ["open", t("Open", "進行中")],
            ["closed", t("Done", "終わった")],
          ]}
        />
      }
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <div class="pairs">
                <For
                  each={groups()}
                  keyed={(group) => group.name}
                  fallback={
                    <Empty>
                      {part() === "open"
                        ? t("Nothing is open.", "進行中の仕事はありません。")
                        : t(
                            "Nothing ended yet.",
                            "終わった仕事はまだありません。",
                          )}
                    </Empty>
                  }
                >
                  {(group) => (
                    <Group name={group().name} count={group().of.length}>
                      <For each={group().of} keyed={(task) => task.id}>
                        {(task) => (
                          <Row
                            to={`/tasks/${task().id}${asks(part())}`}
                            mark={markOfTask(task())[0]}
                            title={task().title}
                            line={taskLine(task())}
                            at={time(task().at ?? task().updated)}
                          />
                        )}
                      </For>
                    </Group>
                  )}
                </For>
              </div>
              <More when={told().more} more={raise} />
            </>
          )}
        </Told>
      }
    >
      <Show when={one()} keyed>
        {(id) => <OneTaskView id={id} />}
      </Show>
    </Index>
  );
}

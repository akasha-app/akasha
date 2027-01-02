import type { JSX } from "@solidjs/web";
import { createSignal, For, Show } from "solid-js";
import type { Step } from "../src/desk.ts";
import { t, time } from "../src/language.ts";
import type { Names } from "../src/now.ts";
import { clock, lookAgain, submit, why } from "../src/server.ts";
import { dayName, dayOf, dayWords, weekday } from "./days.ts";
import { Prose } from "./prose.tsx";
import {
  type Brief,
  type Briefs,
  briefName,
  briefPlace,
  failedIn,
  hourWords,
  inOrder,
  type Stretch,
  sourcesOf,
  whyNoWords,
  wordsOf,
} from "./reports.ts";
import { skyOf } from "./sky.ts";
import { onDay } from "./story.ts";
import {
  CallLine,
  Chapter,
  ItemLine,
  Matter,
  RunLine,
  Story,
} from "./telling.tsx";
import { Figures, Fold, Line, Opens, Ref, Said, Sign } from "./ui.tsx";

// What a report and a day report are made of. The secretary writes what stands
// first. All below it is put together from the records.

export const isOfToday = (day: Date) => dayName(day) === dayName(clock());

export const DayHead = (props: {
  day: Date;
  /** When the report that lies open was due. */
  at?: string;
  children: JSX.Element;
}) => (
  <header
    class="day-head"
    data-sky={props.at ? skyOf(new Date(props.at)) : undefined}
  >
    <h1>
      <Figures of={dayWords(props.day)} />
      <small>{weekday(props.day)}</small>
    </h1>
    {props.children}
  </header>
);

const Written = (props: {
  kind: Brief["kind"];
  name: string;
  day: Date;
  of: Pick<Briefs, "briefs" | "next">;
  open?: number;
}) => {
  const isThen = (one: Pick<Brief, "kind" | "planned">) =>
    one.kind === props.kind && onDay(one.planned, props.day);
  const all = () => inOrder(props.of.briefs.filter(isThen));
  const next = () => (isOfToday(props.day) ? props.of.next.filter(isThen) : []);
  const ofHours = () => props.kind === "report";
  /** Day reports have one name, whatever their hour. */
  const Name = (one: { planned: string }) => (
    <Show
      when={ofHours()}
      fallback={
        <>
          <Sign name={props.kind} />
          <span>{t("Day report", "日報")}</span>
        </>
      }
    >
      <span>{hourWords(one.planned)}</span>
    </Show>
  );
  return (
    <Show when={all().length + next().length}>
      <div class="sheets-of">
        <Show when={ofHours()}>
          <span aria-hidden="true">{props.name}</span>
        </Show>
        <ol aria-label={props.name}>
          <For each={all()} keyed={(one) => one.id}>
            {(brief) => (
              <li>
                <a
                  href={briefPlace(brief())}
                  aria-current={brief().id === props.open ? "page" : undefined}
                >
                  <Name planned={brief().planned} />
                  <time>{time(brief().at, props.day)}</time>
                </a>
              </li>
            )}
          </For>
          <For each={next()} keyed={false}>
            {(next) => (
              <li class="to-come">
                <Name planned={next().planned} />
                <time>
                  {t("about ", "")}
                  {time(next().planned, clock())}
                  {t("", " ごろ")}
                </time>
              </li>
            )}
          </For>
        </ol>
      </div>
    </Show>
  );
};

/** It is written in the night. So on the day itself the latest is at hand. */
const diaryOn = (day: Date, days: string[]) => {
  if (days.includes(dayName(day))) return `/diary/${dayName(day)}`;
  return isOfToday(day) && days.length ? "/diary" : undefined;
};

/** What was written on a day and what is still to come, in their order, and
 * beside it what the secretary wrote for itself. */
export const Sheets = (props: {
  day: Date;
  of: Pick<Briefs, "briefs" | "next" | "diary">;
  open?: number;
}) => (
  <nav
    class="sheets"
    aria-label={t("What was written that day", "この日に書かれたもの")}
  >
    <div>
      <Written
        kind="report"
        name={t("Reports", "報告")}
        day={props.day}
        of={props.of}
        open={props.open}
      />
      <Written
        kind="daily"
        name={t("Day reports", "日報")}
        day={props.day}
        of={props.of}
        open={props.open}
      />
    </div>
    <div>
      <Show when={diaryOn(props.day, props.of.diary)}>
        {(to) => (
          <a class="booklet" href={to()}>
            <Sign name="diary" />
            {t("Diary", "日記")}
          </a>
        )}
      </Show>
      <a class="booklet" href="/archive">
        <Sign name="archive" />
        {t("Documents", "文書")}
      </a>
    </div>
  </nav>
);

/** The page a record is shown on, by the kind a passage names it with. */
export const pages: Record<string, string> = {
  task: "tasks",
  item: "inbox",
  run: "journal",
  report: "report",
};

/** What the secretary says rests on records, which are there to be looked at. */
const Sources = (props: { brief: Brief; names: Names }) => (
  <Show when={sourcesOf(props.brief).length}>
    <Fold name={t("The records this rests on", "もとにした記録")}>
      <ul class="sources">
        <For each={sourcesOf(props.brief)} keyed={false}>
          {(one) => (
            <li>
              <Ref kind={pages[one().kind] ?? one().kind} of={one().id} />
              <Show when={one().kind === "task" && props.names.tasks[one().id]}>
                {(title) => <Said>{title()}</Said>}
              </Show>
            </li>
          )}
        </For>
      </ul>
    </Fold>
  </Show>
);

export const Lead = (props: {
  /** What it is gone to by, where there is but one. */
  id?: string;
  brief: Brief;
  names: Names;
}) => (
  <header class="edition">
    <h2 id={props.id} tabindex="-1">
      <Sign name={props.brief.kind} />
      {briefName(props.brief)}
    </h2>
    <Show
      when={props.brief.passages.length}
      fallback={<p class="quiet">{whyNoWords(props.brief)}</p>}
    >
      <Line voice="secretary" at={props.brief.at}>
        <Prose
          lead
          isOurs
          text={wordsOf(props.brief).text}
          html={wordsOf(props.brief).html}
        />
        <Sources brief={props.brief} names={props.names} />
      </Line>
    </Show>
  </header>
);

/** That the person read it is for them to say: that it lies open is no sign. */
export const ReadIt = (props: { brief: Brief }) => {
  const [isBusy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal("");
  const read = async () => {
    setBusy(true);
    setFailed("");
    try {
      await submit("/reports", { do: "read", report: String(props.brief.id) });
    } catch (error) {
      setFailed(why(error));
    } finally {
      setBusy(false);
      lookAgain();
    }
  };
  return (
    <Show when={!props.brief.read}>
      <p class="bar read-it">
        <button type="button" disabled={isBusy()} onClick={read}>
          {t("I have read it", "読んだ")}
        </button>
        <span role="alert">{failed()}</span>
      </p>
    </Show>
  );
};

/** A step is told of until its day was over, or the report was written. */
const endOf = ({ at }: Step, until: Date) => {
  const end = dayOf(dayName(new Date(at)));
  return end && end < until ? end : until;
};

const StepLines = (props: {
  steps: Step[];
  /** When the report was written, where a step opens what was recorded. */
  until?: Date;
  records: Stretch;
}) => (
  <For each={props.steps} keyed={false}>
    {(step) => (
      <Line at={step().at ?? undefined}>
        <Said>{step().words}</Said>
        <div class="step-task">
          <Show when={props.until}>
            {(until) => (
              <Opens sign="history" name={t("How it went", "経緯")}>
                {() => (
                  <Story
                    open
                    report
                    task={step().task}
                    until={endOf(step(), until())}
                    records={props.records}
                  />
                )}
              </Opens>
            )}
          </Show>
          <Ref kind="tasks" of={step().task} />
        </div>
      </Line>
    )}
  </For>
);

const Steps = (props: {
  kind: string;
  name: string;
  steps: Step[];
  records: Stretch;
}) => (
  <Show when={props.steps.length}>
    <Chapter kind={props.kind} name={props.name}>
      <StepLines steps={props.steps} records={props.records} />
    </Chapter>
  </Show>
);

/** What is new since the day report before stands open. */
const DoneThen = (props: {
  done: Step[];
  day: Date;
  until: Date;
  records: Stretch;
}) => {
  const fresh = () => props.done.filter(({ seen }) => !seen);
  const told = () => props.done.filter(({ seen }) => seen);
  return (
    <Show when={props.done.length}>
      <Chapter
        kind="did"
        name={
          isOfToday(props.day)
            ? t("Done today", "今日やったこと")
            : t("Done that day", "この日やったこと")
        }
      >
        <Show
          when={fresh().length}
          fallback={
            <p class="quiet">
              {t(
                "Nothing since the day report before.",
                "前の日報のあとに終えたことはありません。",
              )}
            </p>
          }
        >
          <StepLines
            steps={fresh()}
            until={props.until}
            records={props.records}
          />
        </Show>
        <Show when={told().length}>
          <Opens
            name={t("Told in the day report before", "前の日報でお伝えした分")}
            count={t(`${told().length}`, `${told().length}件`)}
          >
            {() => (
              <StepLines
                steps={told()}
                until={props.until}
                records={props.records}
              />
            )}
          </Opens>
        </Show>
      </Chapter>
    </Show>
  );
};

/** What was done, what comes tomorrow and what comes after that. */
export const Plan = (props: {
  plan: NonNullable<Brief["plan"]>;
  day: Date;
  until: Date;
  records: Stretch;
}) => (
  <>
    <DoneThen
      done={props.plan.done}
      day={props.day}
      until={props.until}
      records={props.records}
    />
    <Steps
      kind="tomorrow"
      name={
        isOfToday(props.day)
          ? t("Tomorrow", "明日やること")
          : t("For the day after", "次の日にやること")
      }
      steps={props.plan.tomorrow}
      records={props.records}
    />
    <Steps
      kind="ahead"
      name={t("Ahead", "今後やること")}
      steps={props.plan.ahead}
      records={props.records}
    />
  </>
);

/** What was recorded in a stretch of time. */
export const Recorded = (props: {
  of: Stretch;
  /** Up to when it tells. */
  until: Date;
  /** Since when, where that is not a whole day. Then only the runs that went
   * wrong are told of. */
  since?: Date;
  /** All tasks that are open, in place of those that something happened to. */
  open?: { tasks: number[]; Shown: () => JSX.Element };
}) => {
  /** What was erased has no title any more. */
  const titleOf = (task: number) => props.of.tasks[task];
  const closed = () => [
    ...new Set(
      props.of.done.map(({ task }) => task).filter((task) => titleOf(task)),
    ),
  ];
  const touched = () => {
    const { runs, arrived, sent, errands } = props.of;
    const all = [
      ...runs.map(
        ({ task, errand }) => task ?? errands[errand ?? Number.NaN]?.task,
      ),
      ...[...arrived, ...sent].map(({ task }) => task),
    ];
    return [...new Set(all)].filter(
      (task): task is number =>
        typeof task === "number" && !!titleOf(task) && !closed().includes(task),
    );
  };
  const runs = () =>
    props.since ? failedIn(props.of.runs, props.until) : props.of.runs;
  const isNothing = () => {
    const { done, runs, arrived, sent } = props.of;
    return !(done.length + runs.length + arrived.length + sent.length);
  };
  /** What no task above tells of. */
  const isBeside = ({ task }: { task: number | null }) =>
    task === null ||
    !(
      closed().includes(task) || (props.open?.tasks ?? touched()).includes(task)
    );
  return (
    <>
      <Show when={isNothing()}>
        <p class="quiet">
          {t("Nothing was recorded.", "この間の記録はありません。")}
        </p>
      </Show>
      <Show when={closed().length}>
        <Chapter kind="done" name={t("Finished", "終えたこと")}>
          <For each={closed()}>
            {(task) => (
              <Matter sign="done" task={task} title={titleOf(task) ?? ""}>
                <Story
                  report
                  task={task}
                  until={props.until}
                  since={props.since}
                  records={props.of}
                />
              </Matter>
            )}
          </For>
        </Chapter>
      </Show>
      <Show
        when={props.open}
        fallback={
          <Show when={touched().length}>
            <Chapter kind="going" name={t("Went on", "進めたこと")}>
              <For each={touched()}>
                {(task) => (
                  <Matter sign="going" task={task} title={titleOf(task) ?? ""}>
                    <Story
                      task={task}
                      until={props.until}
                      since={props.since}
                      records={props.of}
                    />
                  </Matter>
                )}
              </For>
            </Chapter>
          </Show>
        }
      >
        {(open) => open().Shown()}
      </Show>
      <Show when={runs().length}>
        <Chapter
          kind="runs"
          name={
            !props.since
              ? t("The runs", "この日の実行")
              : t("Went wrong", "うまくいかなかったこと")
          }
        >
          <For each={runs()} keyed={(one) => one.run}>
            {(run) => <RunLine run={run()} names={props.of} />}
          </For>
        </Chapter>
      </Show>
      <Besides
        items={props.of.arrived.filter(isBeside)}
        calls={props.of.sent.filter(isBeside)}
      />
    </>
  );
};

/** What belongs to no task. Only how much of it there is stands open. */
const Besides = (props: {
  items: Stretch["arrived"];
  calls: Stretch["sent"];
}) => (
  <Show when={props.items.length + props.calls.length}>
    <section class="chapter besides">
      <Opens
        name={t("All else that was recorded", "そのほかの記録")}
        note={t(
          `arrived ${props.items.length}, outside ${props.calls.length}`,
          `届いたもの ${props.items.length}件、外とのやりとり ${props.calls.length}件`,
        )}
      >
        {() => (
          <>
            <Show when={props.items.length}>
              <Chapter
                kind="arrived"
                name={t(
                  "Seen, and not made a task",
                  "気づいたが、仕事にしなかったこと",
                )}
              >
                <For each={props.items} keyed={(one) => one.n}>
                  {(item) => <ItemLine why item={item()} />}
                </For>
              </Chapter>
            </Show>
            <Show when={props.calls.length}>
              <Chapter
                kind="out"
                name={t("Other traffic", "ほかに外とやりとりしたこと")}
              >
                <For each={props.calls} keyed={(one) => one.call}>
                  {(call) => <CallLine call={call()} />}
                </For>
              </Chapter>
            </Show>
          </>
        )}
      </Opens>
    </section>
  </Show>
);

export interface Turn {
  to: string;
  name: string;
}

/** To the sheet before and after this one. */
export const Turns = (props: {
  before?: Turn;
  after?: Turn;
  /** The day before, where the sheet before this one is not of it. */
  day?: Turn;
}) => (
  <nav class="turns" aria-label={t("Before and after", "前と次")}>
    <Show when={props.before} fallback={<span />}>
      {(one) => (
        <a class="goes earlier-day" href={one().to}>
          {one().name}
        </a>
      )}
    </Show>
    <Show when={props.day}>
      {(one) => (
        <a class="goes earlier-day" href={one().to}>
          {one().name}
        </a>
      )}
    </Show>
    <Show when={props.after}>
      {(one) => (
        <a class="goes later-day" href={one().to}>
          {one().name}
        </a>
      )}
    </Show>
  </nav>
);

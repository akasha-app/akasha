import type { JSX } from "@solidjs/web";
import {
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  Match,
  Show,
  Switch,
} from "solid-js";
import { span, t } from "../src/language.ts";
import { type Names, outcomeWords, runTitle, who } from "../src/now.ts";
import {
  type Call,
  checkWords,
  decidedWords,
  type Errand,
  errandState,
  type Item,
  itemPlace,
  itemTitle,
  judgeWords,
  type Noted,
  type OneItem,
  type OneRun,
  type OneTask,
  remarkWords,
  type Prose as Text,
} from "../src/records.ts";
import { clock, createReading } from "../src/server.ts";
import { callSentence } from "./calls.ts";
import { isSuspect, Suspect } from "./caution.tsx";
import { Prose } from "./prose.tsx";
import type { Stretch } from "./reports.ts";
import { story, type Line as Told1 } from "./story.ts";
import { Transcript } from "./transcript.tsx";
import {
  Line,
  Opens,
  Out,
  Ref,
  Sheet,
  Sign,
  signOf,
  Told,
  voiceOf,
} from "./ui.tsx";

// What was recorded, told in lines. They say nothing the records do not, and
// words of the secretary only ever stand as its own.

/** What the lines rest on. */
export type Records = Pick<Stretch, "arrived" | "sent" | "runs">;
type Run = Stretch["runs"][number];

const quoted = (words: string) => t(`“${words}”`, `「${words}」`);

// ---- What can be opened in its place

const ItemInPlace = (props: { item: Item }) => {
  const reading = createReading<OneItem>({
    path: () => `/api/inbox/${props.item.n}`,
  });
  return (
    <Told from={reading}>
      {(of) => (
        <>
          <Sheet
            name={t(
              `Written by ${of().who ?? of().source}, at ${itemPlace(of())}`,
              `${of().who ?? of().source} が書いた文（${itemPlace(of())}）`,
            )}
          >
            <Prose text={of().text} html={of().html} keepsLines />
            <Show when={of().material}>
              {(material) => (
                <blockquote>
                  <Prose text={material()} keepsLines />
                </blockquote>
              )}
            </Show>
          </Sheet>
          <Show when={checkWords(of())}>
            {(words) => <p class="quiet">{words()}</p>}
          </Show>
          <p class="whereto">
            <Show when={of().why}>
              {judgeWords(of())}
              {t(": ", "の見立て：")}
              {of().why}
            </Show>
            <Show when={of().said}>
              {(said) =>
                t(
                  ` You said: ${remarkWords(said())}`,
                  `　あなたの言葉：${remarkWords(said())}`,
                )
              }
            </Show>
          </p>
          <p class="refs">
            <Ref kind="inbox" of={of().n} />
            <Show when={of().link}>{(link) => <Out link={link()} />}</Show>
          </p>
        </>
      )}
    </Told>
  );
};

const CallInPlace = (props: { call: Call }) => (
  <>
    <Show when={props.call.text}>
      {(text) => (
        <Sheet
          name={
            props.call.state === "done"
              ? t("What went out", "送った文")
              : t("What was asked for", "頼まれた文")
          }
        >
          <Prose text={text()} keepsLines />
        </Sheet>
      )}
    </Show>
    <Show when={props.call.summary}>
      <p>{props.call.summary}</p>
    </Show>
    <p class="refs">
      <span>{props.call.account}</span>
      <Ref kind="sent" of={props.call.call} />
    </p>
  </>
);

/** The whole of a run, which goes on while it is looked at. */
export const RunInPlace = (props: {
  run: number;
  /** What stands above it in place of its number. It is then only glanced at,
   * and that says itself how the run stands. */
  head?: () => JSX.Element;
}) => {
  const reading = createReading<OneRun>({
    path: () => `/api/journal/${props.run}`,
  });
  let box: HTMLDivElement | undefined;
  return (
    <div class="run-in-place" ref={box}>
      <header>{props.head?.() ?? <Ref kind="journal" of={props.run} />}</header>
      <Told from={reading}>
        {(of) => (
          <Transcript
            run={props.run}
            entries={of().entries}
            isGlance={!!props.head}
            foot={
              props.head
                ? ""
                : of().run.outcome
                  ? t("The run is over.", "この実行は終わりました。")
                  : t(
                      "What comes next is added here.",
                      "続きが出ると、ここに足されます。",
                    )
            }
            height={(height) =>
              box?.style.setProperty("--told-height", `${height}px`)
            }
          />
        )}
      </Told>
    </div>
  );
};

// ---- Lines

const whys: Partial<Record<Item["state"], () => string>> = {
  skipped: () => t("Skipped: ", "見送った。"),
  later: () => t("For later: ", "あとでまとめて読む。"),
  now: () => t("Up next: ", "次の実行で秘書が見る。"),
  done: () => t("Read: ", "秘書が読んだ。"),
};

export const ItemLine = (props: { item: Item; why?: boolean }) => (
  <Line
    at={props.item.at}
    who={t("Arrived", "届いた")}
    sign={signOf(props.item.service)}
  >
    <p>
      {props.item.direct
        ? t("For you: ", "あなた宛て：")
        : `${itemPlace(props.item)}${t(": ", "：")}`}
      {itemTitle(props.item)}
      <Suspect when={isSuspect(props.item.text)} />
      <Show when={props.why && props.item.why}>
        {(why) => (
          <span class="aside-words">
            {t(" ", "　")}
            {whys[props.item.state]?.()}
            {why()}
            {t(` (${judgeWords(props.item)})`, `（${judgeWords(props.item)}）`)}
          </span>
        )}
      </Show>
    </p>
    <Opens name={t("Read it", "文を読む")}>
      {() => <ItemInPlace item={props.item} />}
    </Opens>
  </Line>
);

export const CallLine = (props: { call: Call }) => (
  <Line
    at={props.call.at}
    sign={signOf(props.call.service)}
    who={
      props.call.state === "done" || props.call.state === "unknown"
        ? t("Outside", "外へ")
        : t("Held back", "出ていない")
    }
  >
    <p>
      {callSentence(props.call)}
      <Suspect when={isSuspect(props.call.text)} />
      <Show when={decidedWords(props.call.decided)}>
        {(words) => (
          <span class="aside-words">
            {words()}
            {t(".", "。")}
          </span>
        )}
      </Show>
    </p>
    <Opens
      name={
        props.call.text
          ? t("Read the text", "文を読む")
          : t("See more", "くわしく")
      }
    >
      {() => <CallInPlace call={props.call} />}
    </Opens>
  </Line>
);

export const RunLine = (props: { run: Run; names: Names }) => (
  <Line at={props.run.ended ?? props.run.started} who={who(props.run)}>
    <p>
      {quoted(runTitle(props.names, props.run))}
      {t(": ", "：")}
      {outcomeWords(props.run)}
      {t(".", "。")}
    </p>
    <Opens name={t("See what it did", "したことを見る")}>
      {() => <RunInPlace run={props.run.run} />}
    </Opens>
  </Line>
);

const happenings: Record<string, () => string> = {
  add: () => t("Made it a task.", "仕事にした。"),
  answer: () => t("Answered.", "返事をした。"),
  done: () => t("Finished it.", "終えた。"),
  drop: () => t("Dropped it.", "やめた。"),
  reopen: () => t("Took it up again.", "もう一度始めた。"),
};

const NotedLine = (props: {
  noted: Noted;
  /** What the task ended with, which is shown by itself. */
  report?: string;
}) => {
  const voice = () => voiceOf(props.noted.by);
  return (
    <Line
      at={props.noted.at}
      voice={voice()}
      who={voice() === "others" ? (props.noted.by ?? undefined) : undefined}
    >
      <Show when={happenings[props.noted.event]}>
        {(words) => <p>{words()()}</p>}
      </Show>
      <Show when={props.noted.text !== props.report && props.noted.text}>
        {(text) => <Prose text={text()} keepsLines />}
      </Show>
    </Line>
  );
};

const ErrandLine = (props: { errand: Errand; runs: Run[] }) => {
  const run = () => props.runs.find((one) => one.run === props.errand.run);
  const name = () => quoted(props.errand.about ?? props.errand.text);
  const isRunning = () => props.errand.state === "running";
  const since = () => span(run()?.started ?? props.errand.updated, clock());
  return (
    <Line
      at={isRunning() ? undefined : props.errand.updated}
      who={isRunning() ? t("Now", "いま") : t("Crew", "作業係")}
      now={isRunning()}
    >
      <p>
        {isRunning()
          ? t(
              `The crew is at ${name()}, for ${since()} now.`,
              `作業係が${name()}を進めている。始めてから ${since()}。`,
            )
          : t(
              `${name()}: ${errandState(props.errand)[1]}.`,
              `${name()}は、${errandState(props.errand)[1]}。`,
            )}
      </p>
      <Show when={props.errand.run}>
        {(run) => (
          <Opens
            name={
              isRunning()
                ? t("Watch it work", "いまの作業を見る")
                : t("See what it did", "したことを見る")
            }
          >
            {() => <RunInPlace run={run()} />}
          </Opens>
        )}
      </Show>
    </Line>
  );
};

const StoryLine = (props: { of: Told1; runs: Run[]; report?: string }) => {
  const as = <K extends Told1["kind"]>(kind: K) =>
    props.of.kind === kind
      ? (props.of as Extract<Told1, { kind: K }>)
      : undefined;
  return (
    <Switch>
      <Match when={as("arrived")}>{(l) => <ItemLine item={l().item} />}</Match>
      <Match when={as("noted")}>
        {(l) => <NotedLine noted={l().noted} report={props.report} />}
      </Match>
      <Match when={as("call")}>{(l) => <CallLine call={l().call} />}</Match>
      <Match when={as("errand")}>
        {(l) => <ErrandLine errand={l().errand} runs={props.runs} />}
      </Match>
    </Switch>
  );
};

// ---- One task, and the chapters

const nameOf = (line: Told1) => {
  switch (line.kind) {
    case "arrived":
      return `item ${line.item.n}`;
    case "call":
      return `call ${line.call.call}`;
    case "errand":
      return `errand ${line.errand.errand}`;
    case "noted":
      return `${line.at} ${line.noted.event} ${line.noted.text}`;
  }
};

const Lines = (props: {
  of: ReturnType<typeof story>;
  task: number;
  runs: Run[];
  report?: string;
}) => (
  <>
    <Show when={props.of.earlier}>
      {(many) => (
        <p class="earlier">
          <a class="goes" href={`/tasks/${props.task}`}>
            {t(`${many()} more from before`, `これより前のこと（${many()}件）`)}
          </a>
        </p>
      )}
    </Show>
    <For each={props.of.lines} keyed={nameOf}>
      {(line) => (
        <StoryLine of={line()} runs={props.runs} report={props.report} />
      )}
    </For>
  </>
);

/** What happened to one task, folded below it. */
export const Story = (props: {
  task: number;
  /** Up to when it is told, and since when where that is not the day alone. */
  until: Date;
  since?: Date;
  records: Records;
  /** What the task is for is told first. */
  why?: boolean;
  /** When the person said what is quoted beside a question. */
  quoted?: string[];
  /** What happened lies open at once. */
  open?: boolean;
  /** Whether what it ended with is shown as well. */
  report?: boolean;
}) => {
  const reading = createReading<OneTask>({
    path: () =>
      `/api/tasks/${props.task}?until=${encodeURIComponent(props.until.toISOString())}`,
  });
  return (
    <Show when={reading.told()}>
      {(of) => {
        const told = createMemo(() =>
          story(of(), props.records.arrived, props.records.sent, props.until, {
            since: props.since,
            quoted: props.quoted,
          }),
        );
        const many = () => told().lines.length + told().earlier;
        const All = () => (
          <Lines
            of={told()}
            task={props.task}
            runs={props.records.runs}
            report={props.report ? of().report?.text : undefined}
          />
        );
        return (
          <>
            <Show when={props.why && of().task.why}>
              {(why) => <p class="why">{why()}</p>}
            </Show>
            <Show
              when={props.open}
              fallback={
                <Show when={many()}>
                  <Opens
                    sign="history"
                    name={t("What happened", "経緯")}
                    count={t(`${many()}`, `${many()}件`)}
                  >
                    {() => <All />}
                  </Opens>
                </Show>
              }
            >
              <All />
            </Show>
            <Show when={props.report && of().report}>
              {(report) => (
                <Line voice="secretary" at={report().at}>
                  <ReportText report={report()} />
                </Line>
              )}
            </Show>
          </>
        );
      }}
    </Show>
  );
};

/** A report that is long is shown by its beginning. */
const ReportText = (props: { report: Text }) => {
  const [isWhole, setWhole] = createSignal(false);
  const [isLong, setLong] = createSignal(false);
  let box: HTMLDivElement | undefined;
  createEffect(
    () => undefined,
    () => {
      const text = box?.firstElementChild;
      if (!box || !text) return;
      const whole = Number.parseFloat(getComputedStyle(box).maxHeight);
      const watch = new ResizeObserver(() =>
        setLong(text.getBoundingClientRect().height > whole),
      );
      watch.observe(text);
      return () => watch.disconnect();
    },
  );
  const isCut = () => isLong() && !isWhole();
  return (
    <>
      <div
        class={["cut", { long: isCut(), whole: isWhole() }]}
        inert={isCut()}
        ref={box}
      >
        <Prose text={props.report.text} html={props.report.html} isOurs />
      </div>
      <Show when={isCut()}>
        <button type="button" class="acts" onClick={() => setWhole(true)}>
          {t("Read all of it", "報告の続きを読む")}
        </button>
      </Show>
    </>
  );
};

export const Matter = (props: {
  sign: string;
  task: number;
  title: string;
  children: JSX.Element;
}) => (
  <article class="matter">
    <h3 data-step tabindex="-1">
      <Sign name={props.sign} />
      <span>{props.title}</span>
      <Ref kind="tasks" of={props.task} />
    </h3>
    {props.children}
  </article>
);

const chapterSigns: Record<string, string> = {
  done: "done",
  did: "done",
  going: "going",
  tomorrow: "calendar",
  ahead: "going",
  runs: "runs",
  arrived: "arrived",
  out: "sent",
};

export const Chapter = (props: {
  kind: string;
  name: string;
  children: JSX.Element;
}) => {
  // The report of today stays in the page while another is read.
  const id = createUniqueId();
  return (
    <section class="chapter" aria-labelledby={id}>
      <h2 id={id}>
        <Sign name={chapterSigns[props.kind]} />
        {props.name}
      </h2>
      {props.children}
    </section>
  );
};

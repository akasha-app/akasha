import { createSignal, For, Show, untrack } from "solid-js";
import { t, time } from "./language.ts";
import { createLimit, createOpen } from "./list.ts";
import {
  askedFor,
  begunFor,
  byWords,
  deadline,
  type Errand,
  errandState,
  eventWords,
  groupTasks,
  isClosed,
  isUnanswered,
  type Noted,
  type OneTask,
  type QuestionPart,
  type Task,
  taskLine,
  taskState,
} from "./records.ts";
import { asked, one, show } from "./route.ts";
import { createReading, send } from "./server.ts";
import {
  Detail,
  Empty,
  Facts,
  Filter,
  Fold,
  Group,
  More,
  Out,
  Part,
  Prose,
  Ref,
  Row,
  Split,
  State,
  Told,
} from "./ui.tsx";

/** What is being written, and what was asked when the person last wrote, so
 * that an answer never goes to a question that came in place of the one that
 * was read. */
interface Draft {
  text: string;
  asked: string | null;
}

export function Answer(props: { task: Task; done?: () => void }) {
  // Held here, as something can be asked beside the question meanwhile, which
  // gives it parts, and another question without any can follow.
  const [draft, setDraft] = createSignal<Draft>({ text: "", asked: null });
  return (
    <Show
      when={props.task.parts.length}
      fallback={
        <AnswerWhole
          task={props.task}
          done={props.done}
          draft={draft()}
          write={setDraft}
        />
      }
    >
      <AnswerParts task={props.task} done={props.done} begun={draft().text} />
    </Show>
  );
}

/** Any of the parts can be answered now, and the others later. */
function AnswerParts(props: { task: Task; done?: () => void; begun: string }) {
  // What was written for each part, with what it asked then. As with a question
  // without parts, no answer goes to one that came in its place.
  const [written, setWritten] = createSignal<
    Record<string, { text: string; asked: string }>
  >(untrack(() => begunFor(props.begun, props.task.parts)));
  const asks = (part: QuestionPart) => askedFor(props.task.question, part);
  const said = (part: QuestionPart) => written()[part.id]?.text.trim() ?? "";
  const open = () => props.task.parts.filter((part) => part.answer === null);
  const given = () => open().filter(said);
  const isSame = () =>
    given().every((part) => written()[part.id]?.asked === asks(part));
  const answer = async (event: SubmitEvent) => {
    event.preventDefault();
    const some = given();
    if (!some.length || !isSame()) return;
    const isAll = some.length === open().length;
    const fields: [string, string][] = [
      ["do", "answer"],
      ["task", props.task.ref],
    ];
    for (const part of some)
      fields.push(["part", part.id], ["answer", said(part)]);
    if (
      (await send("/tasks", fields, t("Answered", "返事をしました"))) &&
      isAll
    )
      props.done?.();
  };
  return (
    <form class="answer" onSubmit={answer}>
      <p class="question as-typed">{props.task.question}</p>
      <Show when={deadline(props.task)}>{(words) => <p>{words()}</p>}</Show>
      <For each={props.task.parts} keyed={(part) => part.id}>
        {(part) => {
          const choices = () => `choices-${props.task.id}-${part().id}`;
          return (
            <Show
              when={part().answer === null}
              fallback={
                <p>
                  {part().ask}: {part().answer}
                </p>
              }
            >
              <label class="field">
                {part().ask}
                <input
                  name={part().id}
                  list={choices()}
                  autocomplete="off"
                  value={written()[part().id]?.text ?? ""}
                  onInput={(event) => {
                    const text = event.currentTarget.value;
                    const asked = asks(part());
                    setWritten((all) => ({
                      ...all,
                      [part().id]: { text, asked },
                    }));
                  }}
                />
                <datalist id={choices()}>
                  <For each={part().choices}>
                    {(choice) => <option value={choice} />}
                  </For>
                </datalist>
                <Show when={part().choices.length}>
                  <span class="hint">{part().choices.join(" / ")}</span>
                </Show>
                <Show when={part().advised}>
                  {(advised) => (
                    <span class="hint">
                      {t(`Advised: ${advised()}`, `おすすめ：${advised()}`)}
                    </span>
                  )}
                </Show>
              </label>
            </Show>
          );
        }}
      </For>
      <Show when={!isSame()}>
        <QuestionChanged />
      </Show>
      <button type="submit" class="go" disabled={!isSame()}>
        {t("Answer what is filled in", "書いた分だけ返事をする")}
      </button>
    </form>
  );
}

const QuestionChanged = () => (
  <p class="hides" role="alert">
    {t(
      "The question changed while you wrote. Change your answer to fit it.",
      "書いている間に質問が変わりました。返事を直すと送れます。",
    )}
  </p>
);

function AnswerWhole(props: {
  task: Task;
  done?: () => void;
  draft: Draft;
  write: (draft: Draft) => void;
}) {
  const text = () => props.draft.text;
  const isSame = () => !text() || props.draft.asked === props.task.question;
  const answer = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!isSame()) return;
    const fields = { do: "answer", task: props.task.ref, answer: text() };
    if (await send("/tasks", fields, t("Answered", "返事をしました")))
      props.done?.();
  };
  return (
    <form class="answer" onSubmit={answer}>
      <p class="question as-typed">{props.task.question}</p>
      <Show when={deadline(props.task)}>{(words) => <p>{words()}</p>}</Show>
      <textarea
        rows="3"
        required
        aria-label={t("Your answer", "あなたの返事")}
        placeholder={t("Your answer", "あなたの返事")}
        value={text()}
        onInput={(event) =>
          props.write({
            text: event.currentTarget.value,
            asked: props.task.question,
          })
        }
      />
      <Show when={!isSame()}>
        <QuestionChanged />
      </Show>
      <button type="submit" class="go" disabled={!isSame()}>
        {t("Answer", "返事をする")}
      </button>
    </form>
  );
}

const ErrandView = (props: { errand: Errand }) => {
  const state = () => errandState(props.errand);
  const end = (what: "stop" | "drop", done: string) =>
    send("/crew", { do: what, errand: String(props.errand.errand) }, done);
  return (
    <div class="errand">
      <p>
        <State mark={state()[0]} words={state()[1]} />
        <span class="hint">{time(props.errand.updated)}</span>
      </p>
      <p class="as-typed">{props.errand.about || props.errand.text}</p>
      <Show when={props.errand.about}>
        <Fold name={t("What it was told", "頼んだこと")}>
          <p class="as-typed">{props.errand.text}</p>
        </Fold>
      </Show>
      <p>
        <code>{props.errand.folder}</code>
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
    </div>
  );
};

const NotedLine = (props: { noted: Noted }) => (
  <li>
    <time>{time(props.noted.at)}</time>
    <div>
      {eventWords(props.noted)}{" "}
      <small class="hint">{byWords(props.noted.by)}</small>
      <For each={[props.noted.text, props.noted.note]}>
        {(words) => (
          <Show when={words}>
            <p class="as-typed">{words}</p>
          </Show>
        )}
      </For>
      <Show when={Object.keys(props.noted.before ?? {}).length}>
        <Fold name={t("As it was before", "前の内容")}>
          <pre>{JSON.stringify(props.noted.before, null, 2)}</pre>
        </Fold>
      </Show>
    </div>
  </li>
);

const TaskView = (props: { of: OneTask }) => {
  const task = () => props.of.task;
  const act = (what: "now" | "drop", done: string) =>
    send("/tasks", { do: what, task: task().ref }, done);
  return (
    <Detail
      kind={t(`Task ${task().id}`, `仕事 ${task().id}`)}
      mark={taskState(task())[0]}
      state={taskState(task())[1]}
      title={task().title}
      bar={
        !isClosed(task()) && (
          <>
            <Show when={!isUnanswered(task())}>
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
            </Show>
            <button
              type="button"
              class="stop"
              onClick={() => act("drop", t("Dropped", "仕事をやめました"))}
            >
              {t("Drop it", "やめる")}
            </button>
          </>
        )
      }
    >
      <Show when={isUnanswered(task())}>
        <Answer task={task()} />
      </Show>
      <Facts
        of={[
          [t("Why", "理由"), task().why],
          [t("Next", "次にすること"), task().next],
          [t("Waits for", "待っているもの"), task().waits_for],
          [
            t("Wanted by", "返事の期限"),
            !isUnanswered(task()) &&
              task().until &&
              time(task().until as string),
          ],
          [t("Because", "期限の理由"), !isUnanswered(task()) && task().because],
          [t("Comes up", "始める時"), task().at && time(task().at as string)],
          [t("Repeats", "くり返し"), task().every?.rule],
          [t("Held by", "進めている人"), task().hold?.by],
          [
            t("Question", "聞いたこと"),
            !isUnanswered(task()) && task().question,
          ],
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
      <Show when={props.of.report}>
        {(report) => (
          <Part name={t("Report", "報告")}>
            <Prose text={report().text} html={report().html} />
          </Part>
        )}
      </Show>
      <Show when={props.of.errands.length}>
        <Part name={t("Handed to the crew", "作業係に頼んだこと")}>
          <For each={props.of.errands}>
            {(errand) => <ErrandView errand={errand} />}
          </For>
        </Part>
      </Show>
      <Show when={props.of.run}>
        {(run) => (
          <Part name={t("Last worked on in", "最後に進めた実行")}>
            <p class="refs">
              <Ref kind="journal" of={run()} />
            </p>
          </Part>
        )}
      </Show>
      <Part name={t("History", "これまで")}>
        <ol class="log short">
          <For each={props.of.log} keyed={false}>
            {(noted) => <NotedLine noted={noted()} />}
          </For>
        </ol>
        <Show when={props.of.log_more}>
          <p class="hint">
            {t(
              "What was before this is not shown.",
              "これより前は出していません。",
            )}
          </p>
        </Show>
      </Part>
    </Detail>
  );
};

const OneTaskView = (props: { id: string }) => {
  const reading = createReading<OneTask>({
    path: () => `/api/tasks/${props.id}`,
  });
  return <Told from={reading}>{(of) => <TaskView of={of()} />}</Told>;
};

export function TasksPage() {
  const part = () => (asked("closed") === undefined ? "open" : "closed");
  const asks = (part: string) => (part === "closed" ? "?closed" : "");
  const { limit, raise } = createLimit(part);
  const reading = createReading<{ tasks: Task[]; more: boolean }>({
    path: () =>
      `/api/tasks?${part() === "closed" ? "closed&" : ""}limit=${limit()}`,
  });
  const groups = () => groupTasks(reading.told()?.tasks ?? []);
  const open = createOpen(part, () =>
    reading.isCurrent()
      ? groups().flatMap((group) => group.of.map((task) => task.id))
      : undefined,
  );
  return (
    <Split
      title={t("Tasks", "仕事")}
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
                    <For each={group().of}>
                      {(task) => (
                        <Row
                          to={`/tasks/${task.id}${asks(part())}`}
                          on={open() === String(task.id)}
                          mark={taskState(task)[0]}
                          title={task.title}
                          line={taskLine(task)}
                          at={time(task.at ?? task.updated)}
                        />
                      )}
                    </For>
                  </Group>
                )}
              </For>
              <More when={told().more} more={raise} />
            </>
          )}
        </Told>
      }
    >
      <Show when={open()} keyed>
        {(id) => <OneTaskView id={id} />}
      </Show>
    </Split>
  );
}

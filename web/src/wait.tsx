import {
  createEffect,
  createMemo,
  createSignal,
  createStore,
  For,
  Match,
  onCleanup,
  Show,
  Switch,
} from "solid-js";
import {
  type Action,
  actionTitle,
  askedWhy,
  type Brief,
  type Briefs,
  type CrewQuestion,
  type Desk,
  heldWords,
  isFinal,
  isNamed,
  likes,
  lostWords,
  type News,
  outcomes,
  type Report,
  reachWords,
  type SignedOut,
  type Step,
  stillAsked,
  stillWaits,
  targets,
  unknownWords,
  type Wait,
  waiting,
  waitLine,
  waitTitle,
} from "./desk.ts";
import { Confirm } from "./dialog.tsx";
import { t, time } from "./language.ts";
import { isBelow, problemWords } from "./now.ts";
import { signed } from "./passkey.ts";
import { deadline, type Task } from "./records.ts";
import { go, one } from "./route.ts";
import { createReading, send } from "./server.ts";
import { Answer } from "./tasks.tsx";
import {
  Check,
  Detail,
  Empty,
  Facts,
  Fold,
  Group,
  Part,
  Problems,
  Prose,
  Ref,
  Row,
  Split,
  Told,
  Unseen,
  Warn,
} from "./ui.tsx";

/** What a view of one thing is given to say that it is settled. */
interface Settles {
  done: () => void;
}

// ---- Actions

function ActText(props: {
  action: Action;
  own?: string;
  write: (text: string) => void;
}) {
  const [isEdited, setEdited] = createSignal(false);
  // What the person wrote, here or when they agreed to it before.
  const own = () =>
    props.own ??
    (props.action.changed ? (props.action.text ?? undefined) : undefined);
  const isWhole = () =>
    !props.action.changed && props.action.shows === props.action.text;
  return (
    <div class="text">
      <Show when={!isWhole() || (own() === undefined && !isEdited())}>
        <p class="as-typed">{props.action.shows}</p>
      </Show>
      <Show when={own() !== undefined || isEdited()}>
        <div class="text-own">
          <p class="hint">
            {isWhole()
              ? t("Your own text goes out:", "あなたが直した文を送ります：")
              : t(
                  "Your own text goes out in the place of the one above:",
                  "上の文の代わりに、あなたが直した文を送ります：",
                )}
          </p>
          <Show when={isEdited()} fallback={<p class="as-typed">{own()}</p>}>
            <textarea
              rows="6"
              aria-label={t("The text as it will be sent", "送る文")}
              value={own() ?? props.action.text ?? ""}
              onInput={(event) => props.write(event.currentTarget.value)}
            />
          </Show>
        </div>
      </Show>
      <Show when={props.action.text !== null}>
        <button
          type="button"
          class="plain"
          onClick={() => setEdited(!isEdited())}
        >
          {isEdited()
            ? t("Done writing", "直し終える")
            : t("Change the text", "文を直す")}
        </button>
      </Show>
    </div>
  );
}

const ActBody = (props: {
  action: Action;
  own?: string;
  write: (text: string) => void;
}) => (
  <div class="act-body">
    <Show when={props.action.summary}>
      <p>{props.action.summary}</p>
    </Show>
    <Show when={isFinal(props.action)}>
      <Warn bad>{t("This cannot be undone.", "元に戻せません。")}</Warn>
    </Show>
    <Unseen of={props.action.unseen} />
    <Show when={props.action.unknown.length}>
      <Warn>
        {t(
          `Nobody could find out ${unknownWords(props.action)}.`,
          `わからなかったこと：${unknownWords(props.action)}`,
        )}
      </Warn>
    </Show>
    <Show when={props.action.claims_to_read}>
      <Warn>
        {t(
          "The service says that it only reads. Nobody checked that.",
          "サービスは「読むだけ」と言っていますが、だれも確かめていません。",
        )}{" "}
        <a href="/accounts">
          {t("Set whether you go by it", "信じるかどうかを決める")}
        </a>
      </Warn>
    </Show>
    <Facts
      of={[
        [
          t("Where", "場所"),
          targets(props.action)
            .map((one) => one.name || one.id)
            .join(t(", ", "、")),
        ],
        [t("Who sees it", "見える人"), reachWords(props.action.reach)],
        [
          t("In whose name", "だれの名前で"),
          props.action.as === "person" &&
            t(
              "Yours. Others take it for what you did yourself.",
              "あなた。ほかの人には、あなたがしたように見える",
            ),
        ],
        [
          t("It also reaches", "ほかに届く人"),
          props.action.notifies?.join(t(", ", "、")),
        ],
        [
          t("Account", "アカウント"),
          `${props.action.account} · ${props.action.service}`,
        ],
      ]}
    />
    <ActText
      action={props.action}
      own={props.own}
      write={(text) => props.write(text)}
    />
    <For
      each={props.action.words}
      keyed={false}
      fallback={
        <p class="hint">
          {t(
            "It rests on none of your words.",
            "これを頼むあなたの言葉は見つかっていません。",
          )}
        </p>
      }
    >
      {(words) => (
        <blockquote>
          <span class="hint">
            {t(
              `Your words, ${time(words().at)}`,
              `あなたの言葉（${time(words().at)}）`,
            )}
          </span>
          <p class="as-typed">{words().text}</p>
        </blockquote>
      )}
    </For>
    <Facts
      of={[
        [
          t("Why you are asked", "聞いた理由"),
          [askedWhy(props.action), props.action.doubt]
            .filter(Boolean)
            .join(" "),
        ],
        [t("Its reason", "頼んだ側の考え"), props.action.reason],
      ]}
    />
    <Show
      when={props.action.handed !== props.action.shows && props.action.handed}
    >
      {(handed) => (
        <Fold
          name={t(
            "All that is handed to the service",
            "サービスに渡す中身のすべて",
          )}
        >
          <pre>{handed()}</pre>
        </Fold>
      )}
    </Show>
  </div>
);

/** Tells what is let pass from now on, and has the person confirm it. */
function LetPass(props: {
  desk: Desk;
  actions: Action[];
  open: boolean;
  close: () => void;
  pass: (until: "task" | "1", signal: AbortSignal) => Promise<void>;
}) {
  const task = () => {
    const [first] = props.actions;
    const every = props.actions.every((one) => one.until_done !== null);
    return every ? first?.until_done : undefined;
  };
  const [chosen, setChosen] = createSignal<"task" | "1">();
  const until = () => (task() ? (chosen() ?? "task") : "1");
  return (
    <Confirm
      open={props.open}
      close={props.close}
      title={t("Do not ask again", "次から聞かない")}
      passkey={props.desk.passkey}
      holds={props.desk.holds}
      go={t("Let them pass", "決めて、進める")}
      hint={t(
        "You can take it back in the Settings.",
        "設定でいつでも取り消せます。",
      )}
      act={(signal) => props.pass(until(), signal)}
    >
      <p>
        {t(
          "What you chose goes out now. After that, these pass without a question, whatever they say:",
          "選んだものをいま進めます。次からは、中身が違っても、次のことを聞かずに通します。",
        )}
      </p>
      <ul class="made">
        <For each={likes(props.actions)}>
          {(like) => (
            <li>
              <strong>{actionTitle(like)}</strong>
              <span>
                {t(
                  `${like.account}, up to ${props.desk.per_day} a day`,
                  `${like.account}、1日${props.desk.per_day}回まで`,
                )}
              </span>
              <Show when={like.target === null}>
                <span class="care">
                  {t(
                    "Nobody knows what it is done to, so this cannot be narrowed to one place.",
                    "何に対して行うかわからないので、場所では絞れません。どこに対しても通します。",
                  )}
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Show when={task()}>
        <fieldset class="choices">
          <legend class="hush">{t("For how long", "いつまで")}</legend>
          <For
            each={
              [
                ["task", t("Until this work is over", "この仕事が終わるまで")],
                ["1", t("From now on", "これからずっと")],
              ] as const
            }
          >
            {([id, words]) => (
              <label>
                <input
                  type="radio"
                  name="until"
                  checked={until() === id}
                  onChange={() => setChosen(id)}
                />
                {words}
              </label>
            )}
          </For>
        </fieldset>
        <Show when={until() === "task"}>
          <p>{stillAsked()}</p>
        </Show>
      </Show>
    </Confirm>
  );
}

function ActsView(
  props: Settles & { desk: Desk; actions: Action[]; title: string },
) {
  // What came or changed since the person opened it is not sent along before
  // they chose it.
  const atFirst = new Set(props.actions.map((action) => action.ref));
  const [chosen, setChosen] = createStore<Record<string, boolean>>({});
  const [texts, setTexts] = createStore<Record<string, string>>({});
  const [isOpen, setOpen] = createSignal(false);
  const isChosen = ({ ref }: Action) => chosen[ref] ?? atFirst.has(ref);
  const isOneOfMany = (action: Action) =>
    props.actions.length > 1 || !atFirst.has(action.ref);
  const marked = () => props.actions.filter(isChosen);
  const settle = async (what: "send" | "drop", more: [string, string][]) => {
    const those = marked();
    const own = those.flatMap(({ id, ref }): [string, string][] => {
      const text = texts[id];
      return text === undefined ? [] : [[`text:${ref}`, text]];
    });
    const fields: [string, string][] = [
      ["do", what],
      ...those.map(({ ref }): [string, string] => ["ref", ref]),
      ...(what === "send" ? own : []),
      ...more,
    ];
    const isDone = await send(
      "/actions",
      fields,
      what === "drop"
        ? t("Dropped", "やめました")
        : t("It goes out", "進めました"),
    );
    if (isDone && those.length === props.actions.length) props.done();
    return isDone;
  };
  const letPass = async (until: "task" | "1", signal: AbortSignal) => {
    const refs = marked().map(({ ref }) => ref);
    const answer = await signed(["/actions", ...refs].join(" "), signal);
    await settle("send", [["again", until], ...answer]);
    setOpen(false);
  };
  const first = () => props.actions[0];
  const isAll = () => marked().length === props.actions.length;
  return (
    <Detail
      kind={t("Before it goes out", "送る前の確認")}
      mark="you"
      state={t("Waits for you", "あなたを待っている")}
      title={props.title}
      bar={
        <>
          <button
            type="button"
            class="go"
            disabled={!marked().length}
            onClick={() => void settle("send", [])}
          >
            {props.actions.length === 1
              ? t("Go ahead", "進める")
              : isAll()
                ? t("Go ahead with all", `${marked().length}つとも進める`)
                : t(
                    `Go ahead with ${marked().length}`,
                    `選んだ${marked().length}つを進める`,
                  )}
          </button>
          <button
            type="button"
            disabled={!marked().length || !!props.desk.gate}
            onClick={() => setOpen(true)}
          >
            {t("Do not ask again…", "次から聞かない…")}
          </button>
          <button
            type="button"
            class="stop"
            disabled={!marked().length}
            onClick={() => void settle("drop", [])}
          >
            {props.actions.length === 1
              ? t("Drop it", "やめる")
              : isAll()
                ? t("Drop all", "すべてやめる")
                : t(
                    `Drop ${marked().length}`,
                    `選んだ${marked().length}つをやめる`,
                  )}
          </button>
        </>
      }
    >
      <Show when={first()?.caller.is === "ai"}>
        <Warn>
          {t(
            `Another AI asks for this, not your secretary. It calls itself “${first()?.caller.name}”.`,
            `秘書ではなく、ほかの AI が頼んでいます。自分では「${first()?.caller.name}」と名乗っています。`,
          )}
        </Warn>
      </Show>
      <Show when={props.desk.gate}>
        <Warn bad>
          {t(
            "Gate does not run. What you let pass goes out once it runs again.",
            "Gate が動いていません。進めたものは、また動きだしてから送られます。",
          )}
        </Warn>
      </Show>
      <Show when={first()?.task}>
        {(task) => (
          <p class="refs">
            <Ref kind="tasks" of={task()} />
            {props.desk.tasks[task()]}
          </p>
        )}
      </Show>
      <For each={props.actions} keyed={(action) => action.id}>
        {(action) => (
          <section
            class={[
              "act",
              { "left-out": isOneOfMany(action()) && !isChosen(action()) },
            ]}
          >
            <Show when={isOneOfMany(action())}>
              <Check
                on={isChosen(action())}
                set={(on) =>
                  setChosen((all) => {
                    all[action().ref] = on;
                  })
                }
              >
                {actionTitle(action())}
              </Check>
              <Show when={!atFirst.has(action().ref)}>
                <p class="hides">
                  {t(
                    "It came or changed while you looked. Mark it once you have read it.",
                    "見ている間に届いたか、中身が変わりました。読んでから印を付けてください。",
                  )}
                </p>
              </Show>
            </Show>
            <ActBody
              action={action()}
              own={texts[action().id]}
              write={(text) =>
                setTexts((all) => {
                  all[action().id] = text;
                })
              }
            />
          </section>
        )}
      </For>
      <LetPass
        desk={props.desk}
        actions={marked()}
        open={isOpen()}
        close={() => setOpen(false)}
        pass={letPass}
      />
    </Detail>
  );
}

// ---- The other things

const QuestionView = (props: Settles & { task: Task }) => (
  <Detail
    kind={t("A question of the secretary", "秘書からの質問")}
    mark="you"
    state={t("Waits for you", "あなたを待っている")}
    title={props.task.title}
    bar={
      <button
        type="button"
        class="stop"
        onClick={async () => {
          const fields = { do: "drop", task: props.task.ref };
          if (await send("/tasks", fields, t("Dropped", "仕事をやめました")))
            props.done();
        }}
      >
        {t("Drop the task", "この仕事をやめる")}
      </button>
    }
  >
    <p class="refs">
      <Ref kind="tasks" of={props.task.id} />
    </p>
    <Answer task={props.task} done={() => props.done()} />
  </Detail>
);

const CrewView = (
  props: Settles & { question: CrewQuestion; about?: string },
) => {
  const act = async (fields: Record<string, string>, done: string) => {
    if (await send("/crew", fields, done)) props.done();
  };
  const first = () => props.question.options.find((one) => one.allows)?.id;
  return (
    <Detail
      kind={t("A question of the crew", "作業係からの質問")}
      mark="you"
      state={t("Waits for you", "あなたを待っている")}
      title={t(
        "May the crew do this?",
        "作業係が、これをしてよいか聞いています",
      )}
      bar={
        <>
          <For each={props.question.options}>
            {(option) => (
              <button
                type="button"
                class={{ go: option.id === first() }}
                onClick={() =>
                  act(
                    {
                      do: "answer",
                      question: String(props.question.id),
                      choice: option.id,
                    },
                    t(
                      `Answered: ${option.name}`,
                      `「${option.name}」と答えました`,
                    ),
                  )
                }
              >
                {option.name}
              </button>
            )}
          </For>
          <button
            type="button"
            class="stop"
            onClick={() =>
              act(
                { do: "stop", errand: String(props.question.errand) },
                t("Stopping it", "止めています"),
              )
            }
          >
            {t("Stop the errand", "作業を止める")}
          </button>
        </>
      }
    >
      <pre>{props.question.what}</pre>
      <Unseen of={props.question.unseen} />
      <Facts
        of={[
          [t("Errand", "頼んだこと"), props.about],
          [t("Folder", "フォルダ"), <code>{props.question.folder}</code>],
          [
            t("For", "つながり"),
            <span class="refs">
              <Ref kind="tasks" of={props.question.task} />
              <Show when={props.question.run}>
                {(run) => <Ref kind="journal" of={run()} />}
              </Show>
            </span>,
          ],
          [t("Asked at", "聞いた時刻"), time(props.question.at)],
        ]}
      />
      <Show when={props.question.detail.trim()}>
        <Fold name={t("All it said", "作業係が言ったこと")}>
          <pre>{props.question.detail}</pre>
        </Fold>
      </Show>
    </Detail>
  );
};

const ReportView = (props: Settles & { report: Report }) => (
  <Detail
    kind={t("Report", "報告")}
    mark="news"
    state={time(props.report.at)}
    title={props.report.title}
    bar={
      <button
        type="button"
        class="go"
        onClick={async () => {
          const fields = { do: "read", report: props.report.id };
          const done = t(
            "Read. The task keeps it",
            "読みました。仕事に残ります",
          );
          if (await send("/tasks", fields, done)) props.done();
        }}
      >
        {t("I have read it", "読んだ")}
      </button>
    }
  >
    <p class="refs">
      <Ref kind="tasks" of={props.report.task} />
    </p>
    <Show when={deadline(props.report)}>{(words) => <p>{words()}</p>}</Show>
    <Prose text={props.report.text} html={props.report.html} />
  </Detail>
);

const Waits = (props: { desk: Desk; name: string; of: string[] }) => (
  <Show when={stillWaits(props.desk, props.of).length}>
    <Part name={props.name}>
      <ul>
        <For each={stillWaits(props.desk, props.of)}>
          {(wait) => (
            <li>
              <a class="link" href={`/wait/${wait.id}`}>
                {waitTitle(props.desk, wait)}
              </a>
            </li>
          )}
        </For>
      </ul>
    </Part>
  </Show>
);

const Steps = (props: { name: string; of: Step[] }) => (
  <Show when={props.of.length}>
    <Part name={props.name}>
      <ul>
        <For each={props.of}>
          {(step) => (
            <li>
              {time(step.at)}{" "}
              <a class="link" href={`/tasks/${step.task}`}>
                {step.words}
              </a>
            </li>
          )}
        </For>
      </ul>
    </Part>
  </Show>
);

const BriefView = (
  props: Settles & { desk: Desk; brief: Brief; titles: Briefs["tasks"] },
) => (
  <Detail
    kind={
      props.brief.kind === "daily"
        ? t("Daily report", "日報")
        : t("Report", "報告")
    }
    mark="news"
    state={t("To read", "まだ読んでいない")}
    title={time(props.brief.planned)}
    bar={
      <button
        type="button"
        class="go"
        onClick={async () => {
          const fields = { do: "read", report: String(props.brief.id) };
          if (await send("/reports", fields, t("Read", "読みました")))
            props.done();
        }}
      >
        {t("I have read it", "読んだ")}
      </button>
    }
  >
    <For each={props.brief.passages}>
      {(passage) => (
        <>
          <Prose text={passage.text} html={passage.html} />
          <p class="hint">
            {t("From", "元の記録")}:{" "}
            <For each={passage.from}>
              {(record) => (
                <>
                  <a class="link" href={`/tasks/${record.id}`}>
                    {props.titles[record.id] ?? record.id}
                  </a>{" "}
                </>
              )}
            </For>
          </p>
        </>
      )}
    </For>
    <Waits
      desk={props.desk}
      name={t("Needs your answer", "返事がいる")}
      of={props.brief.waits}
    />
    <Waits
      desk={props.desk}
      name={t("Still needs your answer", "前から返事がいる")}
      of={props.brief.carried}
    />
    <Show
      when={props.brief.plan}
      fallback={
        <Show when={props.brief.ended.some((task) => props.titles[task])}>
          <Part name={t("Done", "終わった仕事")}>
            <ul>
              <For
                each={props.brief.ended.filter((task) => props.titles[task])}
              >
                {(task) => (
                  <li>
                    <a class="link" href={`/tasks/${task}`}>
                      {props.titles[task]}
                    </a>
                  </li>
                )}
              </For>
            </ul>
          </Part>
        </Show>
      }
    >
      {(plan) => (
        <>
          <Steps
            name={t("Done", "終わった仕事")}
            of={plan().done.filter((step) => !step.seen)}
          />
          <Steps
            name={t("Done, as told before", "前の日報で伝えた仕事")}
            of={plan().done.filter((step) => step.seen)}
          />
          <Steps name={t("Tomorrow", "明日")} of={plan().tomorrow} />
          <Steps name={t("Later on", "その先")} of={plan().ahead} />
        </>
      )}
    </Show>
    {/* Reading this reads them as well. */}
    <For each={outcomes(props.desk, props.brief)}>
      {(report) => (
        <Part name={report.title}>
          <Prose text={report.text} html={report.html} />
        </Part>
      )}
    </For>
  </Detail>
);

const SignInView = (props: { account: SignedOut }) => (
  <Detail
    kind={t("Account", "アカウント")}
    mark="you"
    state={t("Waits for you", "あなたを待っている")}
    title={t(
      `Sign in to ${props.account.name} again`,
      `${props.account.name} にもう一度ログインする`,
    )}
    bar={
      <a class="button go" href={`/accounts/${props.account.id}`}>
        {t("Sign in again", "ログインに進む")}
      </a>
    }
  >
    <p class="lead">
      {props.account.tells_news
        ? t(
            "The sign-in to this account has ended, so nothing goes there and nothing arrives. It stays the same account, with its history and your rules, and Gate then looks for what happened meanwhile.",
            "ログインの期限が切れたので、何も送れず、何も届きません。アカウントも、これまでの記録も、決めごともそのままです。止まっていた分は、ログインのあとで Gate が探しに行きます。",
          )
        : t(
            "The sign-in to this account has ended, so nothing goes there. It stays the same account, with its history and your rules.",
            "ログインの期限が切れたので、何も送れません。アカウントも、これまでの記録も、決めごともそのままです。",
          )}
    </p>
    <Facts of={[[t("Service", "サービス"), props.account.service]]} />
  </Detail>
);

const NewsView = (props: Settles & { news: News }) => (
  <Detail
    kind={t("News", "お知らせ")}
    mark="news"
    state={t("To read", "まだ読んでいない")}
    title={
      props.news.forgotten
        ? t("All passkeys were removed", "パスキーがすべて消されました")
        : t("Your limits changed", "決めごとが変わりました")
    }
    bar={
      <>
        <button
          type="button"
          class="go"
          onClick={async () => {
            const marks = Object.entries(props.news).flatMap(
              ([name, one]): [string, string][] =>
                one ? [[name, one.mark]] : [],
            );
            if (await send("/news", marks, t("Read", "確かめました")))
              props.done();
          }}
        >
          {t("Read", "確かめた")}
        </button>
        <a class="button" href="/rules">
          {t("See the rules", "決めごとを見る")}
        </a>
      </>
    }
  >
    <Show when={props.news.forgotten}>
      {(forgotten) => (
        <>
          <Warn bad>
            {t(
              "Every login ended too. It was done on the computer Akasha runs on. If that was not you, somebody or some program there did it.",
              "ログインもすべて終わりました。Akasha が動いているパソコンで行われたものです。あなたでなければ、そこにいるだれかか、何かのプログラムがしました。",
            )}
          </Warn>
          <ul>
            <For each={forgotten().at}>{(at) => <li>{time(at)}</li>}</For>
          </ul>
        </>
      )}
    </Show>
    <Show when={props.news.rules}>
      {(rules) => (
        <>
          <p>
            {t(
              "Your rules changed. These hold now:",
              "決めごとが変わりました。いまは次のとおりです。",
            )}
          </p>
          <ul class="made">
            <For
              each={rules().rules}
              fallback={<li>{t("No rules.", "決めごとはありません。")}</li>}
            >
              {(rule) => <li class="as-typed">{rule}</li>}
            </For>
          </ul>
        </>
      )}
    </Show>
    <Show when={props.news.policy}>
      <p>
        {t(
          "What you wrote for the model in your policy changed.",
          "確認役の AI に伝えておく文（policy）が変わりました。",
        )}
      </p>
    </Show>
  </Detail>
);

// ---- The page

const marks = {
  act: "you",
  question: "you",
  crew: "you",
  signin: "you",
  report: "news",
  brief: "news",
  news: "news",
} as const;

/** A moment in which a click meant for what was there before is not taken for
 * what came in its place. */
const PAUSE = 500;

function WaitView(
  props: Settles & { desk: Desk; wait: Wait; titles: Briefs["tasks"] },
) {
  const [isFresh, setFresh] = createSignal(true);
  const timer = setTimeout(() => setFresh(false), PAUSE);
  onCleanup(() => clearTimeout(timer));
  const as = <K extends Wait["kind"]>(kind: K) =>
    props.wait.kind === kind
      ? (props.wait as Extract<Wait, { kind: K }>)
      : undefined;
  return (
    <div class="detail-body" inert={isFresh()}>
      <Switch>
        <Match when={as("act")}>
          {(wait) => (
            <ActsView
              desk={props.desk}
              actions={wait().actions}
              title={waitTitle(props.desk, wait())}
              done={props.done}
            />
          )}
        </Match>
        <Match when={as("question")}>
          {(wait) => <QuestionView task={wait().task} done={props.done} />}
        </Match>
        <Match when={as("crew")}>
          {(wait) => (
            <CrewView
              question={wait().question}
              about={props.desk.errands[wait().question.errand]?.about}
              done={props.done}
            />
          )}
        </Match>
        <Match when={as("signin")}>
          {(wait) => <SignInView account={wait().account} />}
        </Match>
        <Match when={as("report")}>
          {(wait) => <ReportView report={wait().report} done={props.done} />}
        </Match>
        <Match when={as("brief")}>
          {(wait) => (
            <BriefView
              desk={props.desk}
              brief={wait().brief}
              titles={props.titles}
              done={props.done}
            />
          )}
        </Match>
        <Match when={as("news")}>
          {(wait) => <NewsView news={wait().news} done={props.done} />}
        </Match>
      </Switch>
    </div>
  );
}

const Trouble = (props: { desk: Desk }) => (
  <>
    <Problems
      of={[
        ...(props.desk.gate && isBelow(props.desk.gate)
          ? [problemWords(props.desk.gate)]
          : []),
        ...(props.desk.stops
          ? [
              [
                t("Nothing goes out", "何も送れません"),
                t(
                  `Until the rules are mended: ${props.desk.stops}`,
                  `決めごとのファイルを直すまで止まります：${props.desk.stops}`,
                ),
              ] as [string, string],
            ]
          : []),
        ...props.desk.lost.map(lostWords),
      ]}
    />
    <Show when={props.desk.stops || props.desk.lost.length}>
      <p class="foot">
        <a class="link" href="/rules">
          {t("See the rules", "決めごとを見る")}
        </a>
      </p>
    </Show>
  </>
);

export function WaitPage() {
  const reading = createReading<Desk>({ path: () => "/api/desk" });
  const written = createReading<Briefs>({ path: () => "/api/briefs" });
  const all = createMemo(() => {
    const desk = reading.told();
    return desk
      ? waiting(desk, written.told()?.briefs)
      : { asks: [], reads: [] };
  });
  const list = () => [...all().asks, ...all().reads];
  // Without an address the first is open, and stays so when more comes. What
  // was settled elsewhere does not make room for another under the person.
  const [turn, setTurn] = createSignal(0);
  const first = createMemo((had?: { turn: number; id?: string }) => {
    if (had?.id && had.turn === turn()) return had;
    return { turn: turn(), id: list()[0]?.id };
  });
  const open = () => one() ?? first().id;
  const shown = () => list().find((wait) => isNamed(wait, open()));
  const done = () => {
    const at = list().findIndex((wait) => isNamed(wait, open()));
    const next = list()[at + 1] ?? list()[at - 1];
    const isWide = matchMedia("(min-width: 761px)").matches;
    go(next && isWide ? `/wait/${next.id}` : "/");
    setTurn(turn() + 1);
  };
  createEffect(
    () => undefined,
    () => {
      const press = (event: KeyboardEvent) => {
        if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
        if (document.querySelector("[role=dialog]")) return;
        const button = document.querySelector<HTMLElement>(
          ".detail-body:not([inert]) .go:not(:disabled)",
        );
        // On a phone the list hides what stands first in it.
        if (button?.checkVisibility()) button.click();
      };
      document.addEventListener("keydown", press);
      return () => document.removeEventListener("keydown", press);
    },
  );
  const Rows = (props: { desk: Desk; of: Wait[] }) => (
    <For each={props.of} keyed={(wait) => wait.id}>
      {(wait) => (
        <Row
          to={`/wait/${wait().id}`}
          on={isNamed(wait(), open())}
          mark={marks[wait().kind]}
          title={waitTitle(props.desk, wait())}
          line={waitLine(props.desk, wait())}
          at={wait().at && time(wait().at)}
        />
      )}
    </For>
  );
  return (
    <Split
      title={t("Desk", "待っている")}
      to="/"
      isOpen={!!one()}
      list={
        <Told from={reading}>
          {(desk) => (
            <>
              <Trouble desk={desk()} />
              <Show when={all().asks.length}>
                <Group
                  name={t("Needs your answer", "返事がいる")}
                  count={all().asks.length}
                >
                  <Rows desk={desk()} of={all().asks} />
                </Group>
              </Show>
              <Show when={all().reads.length}>
                <Group
                  name={t("To read", "読むもの")}
                  count={all().reads.length}
                >
                  <Rows desk={desk()} of={all().reads} />
                </Group>
              </Show>
              <Show when={!list().length}>
                <Empty>
                  <p>
                    {t(
                      "Nothing waits for you.",
                      "待っているものはありません。",
                    )}
                  </p>
                  <a class="link" href="/now">
                    {t("See what goes on", "いまの様子を見る")}
                  </a>
                </Empty>
              </Show>
              <For each={desk().held} keyed={false}>
                {(held) => (
                  <Group name={t("The crew has to wait", "作業係が待っている")}>
                    <For each={held().errands}>
                      {(errand) => (
                        <Row
                          to={`/tasks/${desk().errands[errand]?.task}`}
                          mark="later"
                          title={
                            desk().errands[errand]?.about ??
                            t(`Errand ${errand}`, `作業 ${errand}`)
                          }
                          line={heldWords(held())}
                          at={
                            held().until
                              ? t(
                                  `from ${time(held().until as string)}`,
                                  `${time(held().until as string)} から`,
                                )
                              : ""
                          }
                        />
                      )}
                    </For>
                  </Group>
                )}
              </For>
            </>
          )}
        </Told>
      }
    >
      <Show when={reading.told()}>
        {(desk) => (
          <Show
            when={shown()?.id && open()}
            keyed
            fallback={
              <Show when={open()}>
                <Empty>
                  <p>{t("This is settled.", "これはもう済んでいます。")}</p>
                  <Show when={list()[0]}>
                    {(next) => (
                      <a class="link" href={`/wait/${next().id}`}>
                        {t("See what waits", "待っているものを見る")}
                      </a>
                    )}
                  </Show>
                </Empty>
              </Show>
            }
          >
            {(_id) => (
              <Show when={shown()}>
                {(wait) => (
                  <WaitView
                    desk={desk()}
                    wait={wait()}
                    titles={written.told()?.tasks ?? {}}
                    done={done}
                  />
                )}
              </Show>
            )}
          </Show>
        )}
      </Show>
    </Split>
  );
}

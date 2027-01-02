import {
  createEffect,
  createSignal,
  createStore,
  For,
  Show,
  snapshot,
} from "solid-js";
import {
  type Action,
  actionTitle,
  askedWhy,
  type Desk,
  likes,
  reachWords,
  stillAsked,
  unknownWords,
  type Wait,
} from "../src/desk.ts";
import { Confirm } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import { signed } from "../src/passkey.ts";
import { isHeavy, verbOf } from "./calls.ts";
import { isSuspect, Suspect } from "./caution.tsx";
import { answer, OnePart, ownOf, reply, replyOf, write } from "./choices.tsx";
import { actStep, partOf } from "./picks.ts";
import { Prose } from "./prose.tsx";
import { returnTo } from "./settled.ts";
import { pause } from "./still.ts";
import {
  Icon,
  Line,
  Opens,
  Said,
  Sheet,
  Sign,
  signOf,
  Unseen,
  Warn,
} from "./ui.tsx";

// What is to go out is asked about in the report itself. What one decides by is
// told beside the question, and nothing has to be opened before it is answered.

// ---- What goes out

/** A text as it goes out. */
const Outgoing = (props: { sign: string; name: string; text: string }) => (
  <Sheet sign={props.sign} name={props.name}>
    <Prose text={props.text} keepsLines goesOut />
  </Sheet>
);

const [edited, setEdited] = createStore<Record<string, boolean>>({});

const Rewrite = (props: { action: Action }) => {
  const isEdited = () => !!edited[props.action.id];
  return (
    <Show when={props.action.text !== null}>
      <button
        type="button"
        class="acts"
        onClick={() =>
          setEdited((all) => {
            all[props.action.id] = !isEdited();
          })
        }
      >
        <Sign name={isEdited() ? "ok" : "pencil"} />
        {isEdited()
          ? t("Done writing", "直し終える")
          : t("Change the text", "文を直す")}
      </button>
    </Show>
  );
};

const ActText = (props: { action: Action }) => {
  const isEdited = () => !!edited[props.action.id];
  // What the person wrote, here or when they agreed to it before.
  const own = () =>
    ownOf(props.action) ??
    (props.action.changed ? (props.action.text ?? undefined) : undefined);
  const isWhole = () =>
    !props.action.changed && props.action.shows === props.action.text;
  const ownName = () =>
    isWhole()
      ? t("Your own text goes out", "あなたが直した文を送ります")
      : t(
          "Your own text goes out in the place of the one above",
          "上の文の代わりに、あなたが直した文を送ります",
        );
  return (
    <>
      <Show when={!isWhole() || (own() === undefined && !isEdited())}>
        <Outgoing
          sign="sent"
          name={
            own() === undefined
              ? props.action.text === null
                ? t("What is done", "すること")
                : t("Goes out", "送る文")
              : t("What was asked for", "頼まれた文")
          }
          text={props.action.shows}
        />
      </Show>
      <Show
        when={isEdited()}
        fallback={
          <Show when={own() !== undefined}>
            <Outgoing sign="pencil" name={ownName()} text={own() ?? ""} />
          </Show>
        }
      >
        <Sheet sign="pencil" name={ownName()}>
          <textarea
            rows="6"
            aria-label={t("The text as it will be sent", "送る文")}
            value={own() ?? props.action.text ?? ""}
            onInput={(event) => write(props.action, event.currentTarget.value)}
          />
        </Sheet>
      </Show>
    </>
  );
};

// ---- What one decides by

/** What weighs on whether something may go out. It has a shape of its own, so
 * that it is not taken for what waits for an answer. */
const Cares = (props: { action: Action }) => (
  <>
    <Show when={props.action.reach?.public}>
      <span class="care-of">
        <Icon name="world" />
        {t("Anybody can see it", "だれでも見られます")}
      </span>{" "}
    </Show>
    <Show when={props.action.can_be_undone !== true}>
      {/* True of almost all that goes out, it would hide what is lost for good. */}
      <span class={isHeavy(props.action) ? "care-of bad" : "fact"}>
        <Icon name="alert" />
        {props.action.can_be_undone === false
          ? t("This cannot be undone", "元に戻せません")
          : t(
              "Nobody knows whether this can be undone",
              "元に戻せるかわかりません",
            )}
      </span>
    </Show>
  </>
);

/** Who sees it, without what is told beside it in a shape of its own. */
const seenBy = ({ reach }: Action) =>
  reachWords(reach && { ...reach, public: false });

/** What nobody could find out, but for what `Cares` tells of. */
const unknownOf = (action: Action) => ({
  ...action,
  unknown: action.unknown.filter((name) => name !== "can_be_undone"),
});

/** All that one needs to answer: whom it reaches, what weighs on it, what goes
 * out and why it is asked. */
const ActFacts = (props: { action: Action }) => (
  <>
    <Show when={props.action.summary}>
      <p>{props.action.summary}</p>
    </Show>
    <p class="whereto">
      <Show when={seenBy(props.action) || !props.action.notifies?.length}>
        <span class="fact">
          <Sign name="eye" />
          {t("Seen by: ", "見える人 ")}
          <strong>
            {seenBy(props.action) ||
              t("nobody could find out", "わかりませんでした")}
          </strong>
        </span>{" "}
      </Show>
      <Show when={props.action.notifies?.length}>
        <span class="fact">
          <Sign name="bell" />
          {t("Reaches: ", "届く人 ")}
          <strong>{props.action.notifies?.join(t(", ", "、"))}</strong>
        </span>{" "}
      </Show>
      <span class="fact">
        <Sign name={signOf(props.action.service)} />
        <span>
          {props.action.account}
          {t(", ", "、")}
          <Show
            when={props.action.as === "person"}
            fallback={
              props.action.as === "app"
                ? t("in the name of the app", "アプリの名前")
                : t(
                    "nobody could find out in whose name",
                    "だれの名前かわかりません",
                  )
            }
          >
            <strong>{t("in your name", "あなたの名前")}</strong>
          </Show>
        </span>
      </span>{" "}
      <Cares action={props.action} />
    </p>
    <Unseen of={props.action.unseen} />
    <Show when={unknownOf(props.action).unknown.length}>
      <Warn>
        {t(
          `Nobody could find out ${unknownWords(unknownOf(props.action))}.`,
          `わからなかったこと：${unknownWords(unknownOf(props.action))}`,
        )}
      </Warn>
    </Show>
    <Show when={props.action.claims_to_read}>
      <Warn>
        {t(
          "The service says that it only reads. Nobody checked that.",
          "サービスは「読むだけ」と言っていますが、だれも確かめていません。",
        )}{" "}
        <a class="goes" href="/accounts">
          {t("Set whether you go by it", "信じるかどうかを決める")}
        </a>
      </Warn>
    </Show>
    <Line who={t("Why asked", "聞いた理由")}>
      <p>
        {[askedWhy(props.action), props.action.doubt].filter(Boolean).join(" ")}
      </p>
    </Line>
    <ActText action={props.action} />
  </>
);

/** What an action rests on, for who wants to look further. */
const Rests = (props: { on: Action }) => {
  const isAi = () => props.on.caller.is === "ai";
  return (
    <Opens sign="history" name={t("What it rests on", "頼んだいきさつ")}>
      {() => (
        <>
          <For
            each={props.on.words}
            keyed={false}
            fallback={
              <Line>
                {t(
                  "It rests on none of your words.",
                  "これを頼むあなたの言葉は見つかっていません。",
                )}
              </Line>
            }
          >
            {(words) => (
              <Line voice="person" at={words().at}>
                <p class="as-typed">{words().text}</p>
              </Line>
            )}
          </For>
          <Show when={props.on.reason}>
            <Line
              voice={isAi() ? "others" : "secretary"}
              who={
                isAi()
                  ? t("That AI says", "頼んだ AI の考え")
                  : t("Secretary says", "秘書の考え")
              }
            >
              <Said>{props.on.reason}</Said>
            </Line>
          </Show>
          <Show when={props.on.as === "person"}>
            <p class="hint">
              {t(
                "Others take it for what you did yourself.",
                "ほかの人には、あなたがしたように見えます。",
              )}
            </p>
          </Show>
          <Show when={props.on.handed !== props.on.shows && props.on.handed}>
            {(handed) => (
              <Opens
                name={t(
                  "See all that is handed to the service",
                  "サービスに渡す中身をすべて見る",
                )}
              >
                {() => <pre>{handed()}</pre>}
              </Opens>
            )}
          </Show>
        </>
      )}
    </Opens>
  );
};

// ---- Letting the like of it pass

/** Tells what is let pass from now on, and has the person confirm it. */
const LetPass = (props: {
  desk: Desk;
  action: Action;
  open: boolean;
  close: () => void;
  pass: (until: "task" | "1", signal: AbortSignal) => Promise<void>;
}) => {
  const ofTask = () => props.action.until_done !== null;
  const [chosen, setChosen] = createSignal<"task" | "1">();
  // Where there is but one way, the person is told of it and chooses nothing.
  const until = () => (ofTask() ? chosen() : "1");
  return (
    <Confirm
      open={props.open}
      close={props.close}
      title={t("Do not ask again", "次から聞かない")}
      passkey={props.desk.passkey}
      holds={props.desk.holds}
      go={t("Let them pass", "決めて、進める")}
      hint={t(
        "You can take it back under Rules.",
        "「決めごと」でいつでも取り消せます。",
      )}
      unchosen={!until()}
      act={async (signal) => {
        const how = until();
        if (how) await props.pass(how, signal);
      }}
    >
      <p>
        {t(
          "What you chose goes out now. After that, these pass without a question, whatever they say:",
          "選んだものをいま進めます。次からは、中身が違っても、次のことを聞かずに通します。",
        )}
      </p>
      <ul class="made">
        <For each={likes([props.action])}>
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
      <Show
        when={ofTask()}
        fallback={
          <p>
            {t(
              "This holds from now on, until you take it back.",
              "これからずっと、あなたが取り消すまで続きます。",
            )}
          </p>
        }
      >
        <fieldset class="picks">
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
                <span>{words}</span>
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
};

/** Lets one go out, and the like of it from now on, which the person confirms. */
const PassOn = (props: { desk: Desk; action: Action; ask: string }) => {
  // What the person confirms is what stood there when they pressed, and what is
  // read anew is changed in its place.
  const [passing, setPassing] = createSignal<Action>();
  const letPass = async (
    action: Action,
    until: "task" | "1",
    signal: AbortSignal,
  ) => {
    const answer = await signed(`/actions ${action.ref}`, signal);
    const { fields, ...step } = actStep("send", [action], ownOf);
    await reply({
      ask: props.ask,
      steps: [{ ...step, fields: [...fields, ["again", until], ...answer] }],
    });
    setPassing(undefined);
    returnTo(props.ask);
  };
  return (
    <>
      <button
        type="button"
        class="acts"
        disabled={!!props.desk.gate}
        onClick={() => setPassing(snapshot(props.action))}
      >
        <Sign name="rules" />
        {t("Go ahead, and do not ask again…", "進めて、次から聞かない…")}
      </button>
      <Show when={passing()}>
        {(action) => (
          <LetPass
            open
            desk={props.desk}
            action={action()}
            close={() => setPassing(undefined)}
            pass={(until, signal) => letPass(action(), until, signal)}
          />
        )}
      </Show>
    </>
  );
};

// ---- The question

const Question = (props: { actions: Action[] }) => {
  const title = () => props.actions[0] && actionTitle(props.actions[0]);
  return (
    <h4 class="asked">
      {props.actions.length === 1
        ? t(
            `May this go out: ${title()}?`,
            `「${title()}」を進めてよいですか？`,
          )
        : t(
            `May these ${props.actions.length} go out?`,
            `次の${props.actions.length}つを進めてよいですか？`,
          )}
    </h4>
  );
};

/** What is to go out, each with its choice below it. One that stands alone is
 * answered by the button itself. */
export const Acts = (props: {
  desk: Desk;
  ask: string;
  wait: Wait & { kind: "act" };
}) => {
  const actions = () => props.wait.actions;
  const atFirst = new Set(actions().map(({ ref }) => ref));
  // A press that was meant for what stood there before answers nothing.
  createEffect(
    () =>
      actions()
        .map(({ ref }) => ref)
        .join(" "),
    (refs) => {
      if (refs !== [...atFirst].join(" ")) pause();
    },
  );
  const first = () => actions()[0];
  const isOne = () => actions().length === 1;
  const settle = (what: "send" | "drop", action: Action) =>
    void answer({ ask: props.ask, steps: [actStep(what, [action], ownOf)] });
  const Further = (of: { action: Action }) => (
    <>
      <Rewrite action={of.action} />
      <PassOn desk={props.desk} action={of.action} ask={props.ask} />
      <Rests on={of.action} />
    </>
  );
  const many = () =>
    replyOf(props.wait)?.steps.flatMap(({ keys }) => keys).length ?? 0;
  return (
    <>
      <Question actions={actions()} />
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
      <For each={actions()} keyed={(action) => action.id}>
        {(action) => (
          <section class={["act", { "one-of": !isOne() }]}>
            <Show when={!isOne()}>
              <h5>
                <Sign name={signOf(action().service)} />
                {actionTitle(action())}
                <Suspect when={isSuspect(action().shows)} />
              </h5>
            </Show>
            <Show when={!atFirst.has(action().ref)}>
              <Warn>
                {t(
                  "It came or changed while you looked. Nothing is chosen for it.",
                  "見ている間に届いたか、中身が変わりました。まだ何も選ばれていません。",
                )}
              </Warn>
            </Show>
            <ActFacts action={action()} />
            <Show
              when={isOne()}
              fallback={
                <OnePart
                  part={partOf(action())}
                  more={<Further action={action()} />}
                />
              }
            >
              <div class="bar">
                <button
                  type="button"
                  class="go"
                  onClick={() => settle("send", action())}
                >
                  {verbOf(action())}
                </button>
                <button
                  type="button"
                  class="stop"
                  onClick={() => settle("drop", action())}
                >
                  {t("Drop it", "やめる")}
                </button>
                <Further action={action()} />
              </div>
            </Show>
          </section>
        )}
      </For>
      <Show when={!isOne()}>
        <div class={["bar for-all", { held: !!many() }]}>
          <button
            type="button"
            class="go"
            disabled={!many()}
            onClick={() => {
              const all = replyOf(props.wait);
              if (all) void answer({ ...all, ask: props.ask });
            }}
          >
            {many()
              ? t(`Answer these ${many()}`, `選んだ${many()}つに返事をする`)
              : t("Nothing is chosen yet", "まだ何も選んでいません")}
          </button>
        </div>
      </Show>
    </>
  );
};

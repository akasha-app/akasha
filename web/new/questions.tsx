import type { JSX } from "@solidjs/web";
import { For, Show } from "solid-js";
import type {
  CrewQuestion,
  Desk,
  News,
  Report,
  SignedOut,
  Wait,
} from "../src/desk.ts";
import { t, time } from "../src/language.ts";
import { deadline } from "../src/records.ts";
import { answer, Choices, replyOf } from "./choices.tsx";
import { crewStep, type Step } from "./picks.ts";
import { Prose } from "./prose.tsx";
import { questionOf } from "./question.ts";
import { RunInPlace } from "./telling.tsx";
import { Line, Opens, Question, Said, Sheet, Unseen, Warn } from "./ui.tsx";

// What is asked, but for what goes out. Each tells what one decides by beside
// the question, and nothing has to be opened before one answers.

interface Asked {
  ask: string;
  /** Why it cannot wait. */
  because?: () => JSX.Element;
  /** It is answered together with others, below all of them. */
  isAmongMore?: boolean;
}

/** What the secretary asks, and below it what it rests on. */
export const OfSecretary = (
  props: Asked & { wait: Wait & { kind: "question" } },
) => {
  const parts = () => questionOf(props.wait.task.question ?? "");
  const drop = (): Step => ({
    path: "/tasks",
    fields: [
      ["do", "drop"],
      ["task", props.wait.task.ref],
    ],
    words: t("You dropped the task", "あなたがこの仕事をやめた"),
    keys: [],
  });
  const Drop = () => (
    <button
      type="button"
      class="acts"
      onClick={() => void answer({ ask: props.ask, steps: [drop()] })}
    >
      {t("Drop the task", "この仕事をやめる")}
    </button>
  );
  return (
    <>
      <Question isSaid>{parts().question}</Question>
      {props.because?.() ?? (
        <Show when={deadline(props.wait.task)}>
          {(words) => <p class="quiet">{words()}</p>}
        </Show>
      )}
      <Show when={parts().grounds}>
        {(grounds) => <Said>{grounds()}</Said>}
      </Show>
      <Choices wait={props.wait} />
      <div class="bar">
        <Show when={!props.isAmongMore}>
          <button
            type="button"
            class="go"
            disabled={!replyOf(props.wait)}
            onClick={() => {
              const one = replyOf(props.wait);
              if (one) void answer(one);
            }}
          >
            {t("Answer", "返事をする")}
          </button>
        </Show>
        <Drop />
      </div>
    </>
  );
};

/** Exactly what the crew wants to do, and why it has to ask. */
export const OfCrew = (
  props: Asked & { desk: Desk; wait: Wait & { kind: "crew" } },
) => {
  const question = (): CrewQuestion => props.wait.question;
  const about = () => props.desk.errands[question().errand]?.about;
  const first = () => question().options.find((one) => one.allows)?.id;
  const say = (step: Step) => void answer({ ask: props.ask, steps: [step] });
  return (
    <>
      <Question>
        {t("May the crew do this?", "作業係が、次のことをしてよいですか？")}
      </Question>
      {props.because?.()}
      <Sheet
        sign="runs"
        name={t("Exactly this", "実行すること（このまま動きます）")}
      >
        <pre>{question().what}</pre>
      </Sheet>
      <Unseen of={question().unseen} />
      <p class="whereto">
        {t("In the folder ", "場所は ")}
        <code>{question().folder}</code>
        <Show when={about()} fallback={t(".", "。")}>
          {(about) =>
            t(`, for “${about()}”.`, `。「${about()}」のために聞いています。`)
          }
        </Show>
      </p>
      <Show when={question().detail.trim()}>
        {(detail) => (
          <Line
            voice="crew"
            at={question().at}
            who={t("Crew says", "作業係の言い分")}
          >
            <Said>{detail()}</Said>
          </Line>
        )}
      </Show>
      <Show when={question().run}>
        {(run) => (
          <Opens
            sign="runs"
            name={t("See what led to it", "ここまでの作業を見る")}
          >
            {() => <RunInPlace run={run()} />}
          </Opens>
        )}
      </Show>
      <Show when={props.isAmongMore}>
        <Choices wait={props.wait} />
      </Show>
      <div class="bar">
        <For
          each={props.isAmongMore ? [] : question().options}
          keyed={(one) => one.id}
        >
          {(option) => (
            <button
              type="button"
              class={{ go: option().id === first() }}
              onClick={() => say(crewStep(question(), option()))}
            >
              {option().name}
            </button>
          )}
        </For>
        <button
          type="button"
          class={props.isAmongMore ? "acts" : "stop"}
          onClick={() =>
            say({
              path: "/crew",
              fields: [
                ["do", "stop"],
                ["errand", String(question().errand)],
              ],
              words: t("You stopped the errand", "あなたが作業を止めた"),
              keys: [],
            })
          }
        >
          {t("Stop the errand", "作業ごと止める")}
        </button>
      </div>
    </>
  );
};

export const OfAccount = (props: Asked & { account: SignedOut }) => (
  <>
    <Question>
      {t("The sign-in has ended.", "ログインの期限が切れています。")}
    </Question>
    {props.because?.()}
    <p>
      {props.account.tells_news
        ? t(
            "Nothing goes there and nothing arrives. It stays the same account, with its history and your rules, and Gate then looks for what happened meanwhile.",
            "いまは何も送れず、何も届きません。これまでの記録も、決めごともそのままです。止まっていた分は、ログインのあとで Gate が探しに行きます。",
          )
        : t(
            "Nothing goes there. It stays the same account, with its history and your rules.",
            "いまは何も送れません。これまでの記録も、決めごともそのままです。",
          )}
    </p>
    <div class="bar">
      <a class="button go" href={`/accounts/${props.account.id}`}>
        {t("Sign in again", "ログインに進む")}
      </a>
    </div>
  </>
);

/** How a task ended, which is of use only for so long. */
export const OfOutcome = (props: Asked & { report: Report }) => (
  <>
    {props.because?.()}
    <Line voice="secretary" at={props.report.at}>
      <Prose isOurs text={props.report.text} html={props.report.html} />
    </Line>
    <div class="bar">
      <button
        type="button"
        class="go"
        onClick={() =>
          void answer({
            ask: props.ask,
            steps: [
              {
                path: "/tasks",
                fields: [
                  ["do", "read"],
                  ["report", props.report.id],
                ],
                words: t("You read it", "あなたが読んだ"),
                keys: [],
              },
            ],
          })
        }
      >
        {t("I have read it", "読んだ")}
      </button>
    </div>
  </>
);

/** That somebody may have changed what the secretary may do. */
export const OfChange = (props: Asked & { news: News }) => (
  <>
    <Question>
      {t(
        "Please make sure that this was you.",
        "覚えがあるか確かめてください。",
      )}
    </Question>
    <Show when={props.news.forgotten}>
      {(forgotten) => (
        <>
          <Warn bad>
            {t(
              "All passkeys were removed, and every login ended too. It was done on the computer Akasha runs on. If that was not you, somebody or some program there did it.",
              "パスキーがすべて消され、ログインもすべて終わりました。Akasha が動いているパソコンで行われたものです。あなたでなければ、そこにいるだれかか、何かのプログラムがしました。",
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
    <div class="bar">
      <button
        type="button"
        class="go"
        onClick={() =>
          void answer({
            ask: props.ask,
            steps: [
              {
                path: "/news",
                fields: Object.entries(props.news).flatMap(
                  ([name, one]): [string, string][] =>
                    one ? [[name, one.mark]] : [],
                ),
                words: t("You made sure of it", "あなたが確かめた"),
                keys: [],
              },
            ],
          })
        }
      >
        {t("I know of it", "確かめた")}
      </button>
      <a class="button" href="/rules">
        {t("See the rules", "決めごとを見る")}
      </a>
    </div>
  </>
);

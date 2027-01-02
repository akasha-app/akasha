import { createSignal, For, Match, Show, Switch } from "solid-js";
import { stillAsked } from "./desk.ts";
import { Confirm } from "./dialog.tsx";
import { t } from "./language.ts";
import { createOpen } from "./list.ts";
import { signed } from "./passkey.ts";
import { go, one } from "./route.ts";
import {
  type Granted,
  grantedTitle,
  groupRules,
  type Rule,
  type Rules,
  ruleTitle,
  ways,
  whereWords,
  whoWords,
  withoutWords,
} from "./rules.ts";
import { createReading, send } from "./server.ts";
import {
  Detail,
  Empty,
  Facts,
  Fold,
  Group,
  Problems,
  Prose,
  Ref,
  Row,
  Split,
  Told,
  Unseen,
  Warn,
} from "./ui.tsx";

const aDay = (many: number) =>
  t(
    `${many} a day. After that you are asked.`,
    `1日${many}回まで。超えると聞きます`,
  );

function RuleView(props: { rule: Rule; passkey: boolean }) {
  const [isOpen, setOpen] = createSignal(false);
  const way = () => ways[props.rule.decision];
  const state = () =>
    props.rule.over
      ? t("Over", "期限が切れた")
      : props.rule.lost
        ? t("Fits nothing", "効いていない")
        : way().name();
  const takeBack = async (signal: AbortSignal) => {
    const { at, line } = props.rule;
    const answer = await signed(`/rules ${line}`, signal);
    const fields: [string, string][] = [
      ["at", String(at)],
      ["rule", line],
      ...answer,
    ];
    const isDone = await send("/rules", fields, t("Taken back", "やめました"));
    setOpen(false);
    if (isDone) go("/rules");
  };
  return (
    <Detail
      kind={t("Rule", "決めごと")}
      mark={props.rule.over ? "off" : props.rule.lost ? "bad" : way().mark}
      state={state()}
      title={ruleTitle(props.rule)}
      bar={
        <button type="button" class="stop" onClick={() => setOpen(true)}>
          {t("Take back…", "やめる…")}
        </button>
      }
    >
      <Show when={props.rule.lost && !props.rule.over}>
        <Warn bad>
          {t(
            "The account has no action of this name any more. It may have got another name.",
            "この名前の操作が、いまのアカウントにありません。名前が変わったのかもしれません。",
          )}{" "}
          {props.rule.decision === "allow"
            ? t("The rule lets nothing pass.", "この決めごとは何も通しません。")
            : props.rule.decision === "ask"
              ? t(
                  "Until then you are asked about everything there.",
                  "直すまで、そこでは何でも聞きます。",
                )
              : t(
                  "Until then nothing passes there.",
                  "直すまで、そこでは何もできません。",
                )}
        </Warn>
      </Show>
      <Unseen of={props.rule.unseen} />
      <Facts
        of={[
          [t("What holds", "決めたこと"), way().name()],
          [
            t("Account", "アカウント"),
            props.rule.account === "*"
              ? t("Any", "すべて")
              : props.rule.account,
          ],
          [t("Action", "操作"), <code>{props.rule.action}</code>],
          [t("Where", "場所"), whereWords(props.rule)],
          [t("Whose", "だれの操作"), whoWords(props.rule)],
          [
            t("At most", "上限"),
            props.rule.per_day !== null && aDay(props.rule.per_day),
          ],
          [t("Until", "期限"), props.rule.until],
        ]}
      />
      <Fold name={t("All of it in one line", "決めごとの全文")}>
        <pre>{props.rule.line}</pre>
      </Fold>
      <Confirm
        open={isOpen()}
        close={() => setOpen(false)}
        title={t("Take this rule back", "この決めごとをやめる")}
        passkey={props.passkey}
        go={t("Take back", "やめる")}
        act={takeBack}
      >
        <ul class="made">
          <li>
            <strong>{ruleTitle(props.rule)}</strong>
            <span>{way().name()}</span>
          </li>
        </ul>
        <p>{withoutWords(props.rule)}</p>
      </Confirm>
    </Detail>
  );
}

const GrantedView = (props: { one: Granted }) => (
  <Detail
    kind={t("For one task", "この仕事が終わるまで")}
    mark="ok"
    state={ways.allow.name()}
    title={grantedTitle(props.one)}
    bar={
      <button
        type="button"
        class="stop"
        onClick={async () => {
          const fields = { granted: String(props.one.granted) };
          const done = t("You are asked again", "次から、また聞きます");
          if (await send("/rules/granted", fields, done)) go("/rules");
        }}
      >
        {t("Ask me again", "また聞くようにする")}
      </button>
    }
  >
    <p class="lead">
      {t(
        "It passes without a question until the task ends.",
        "この仕事が終わるまで、聞かずに進めます。終わると、また聞きます。",
      )}
    </p>
    <p>{stillAsked()}</p>
    <Facts
      of={[
        [t("Task", "仕事"), <Ref kind="tasks" of={props.one.task} />],
        [t("Account", "アカウント"), props.one.account],
        [t("Action", "操作"), <code>{props.one.action}</code>],
        [
          t("Where", "場所"),
          props.one.to.length
            ? props.one.to.map(({ name }) => name).join(t(", ", "、"))
            : t(
                "Only where nobody knows what it acts on",
                "何に対して行うか、わからないときだけ",
              ),
        ],
        [t("At most", "上限"), aDay(props.one.per_day)],
      ]}
    />
  </Detail>
);

const PolicyView = (props: { policy: Rules["policy"] }) => (
  <Detail
    kind={t("Your policy", "あなたの方針")}
    mark={props.policy ? "ok" : "off"}
    state={
      props.policy
        ? t("Read each time", "毎回読んでいる")
        : t("Not written", "まだ書いていない")
    }
    title="policy.md"
  >
    <p class="lead">
      {t(
        "The model reads this where no rule fits and it has to judge whether something may go out.",
        "どの決めごとにも当たらないとき、送ってよいかを AI がこれを読んで決めます。",
      )}
    </p>
    <Show when={props.policy}>
      {(policy) => <Prose text={policy().text} html={policy().html} />}
    </Show>
    <p class="hint">
      {t(
        "It is changed in the file on the computer, and the Desk tells you when it was.",
        "変えるには、パソコンでこのファイルを書き直します。変わると「待っている」で知らせます。",
      )}
    </p>
  </Detail>
);

const ruleLine = (rule: Rule) =>
  [
    rule.account === "*"
      ? t("any account", "すべてのアカウント")
      : rule.account,
    rule.who && whoWords(rule),
    rule.per_day !== null &&
      t(`${rule.per_day} a day`, `1日${rule.per_day}回まで`),
    rule.until && t(`until ${rule.until}`, `${rule.until} まで`),
  ]
    .filter(Boolean)
    .join(" · ");

export function RulesPage() {
  const reading = createReading<Rules>({ path: () => "/api/rules" });
  const groups = () => groupRules(reading.told()?.rules ?? []);
  const open = createOpen(
    () => "rules",
    () => {
      const told = reading.told();
      return (
        told && [
          ...groups().flatMap(({ of }) => of.map(({ id }) => id)),
          ...told.granted.map(({ id }) => id),
          "policy",
        ]
      );
    },
  );
  return (
    <Split
      title={t("Rules", "決めごと")}
      to="/rules"
      isOpen={!!one()}
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <Problems
                of={
                  told().stops
                    ? [
                        [
                          t("Nothing goes out", "何も送れません"),
                          t(
                            `Until the rules are mended: ${told().stops}`,
                            `決めごとのファイルを直すまで止まります：${told().stops}`,
                          ),
                        ],
                      ]
                    : []
                }
              />
              <Group name={t("Your policy", "あなたの方針")}>
                <Row
                  to="/rules/policy"
                  on={open() === "policy"}
                  mark={told().policy ? "ok" : "off"}
                  title="policy.md"
                  line={t(
                    "What the model reads where no rule fits",
                    "決めごとにないとき、AI が読むもの",
                  )}
                  at=""
                />
              </Group>
              <For each={groups()} keyed={(group) => group.name}>
                {(group) => (
                  <Group name={group().name} count={group().of.length}>
                    <For each={group().of} keyed={(rule) => rule.id}>
                      {(rule) => (
                        <Row
                          to={`/rules/${rule().id}`}
                          on={open() === rule().id}
                          mark={
                            rule().over
                              ? "off"
                              : rule().lost
                                ? "bad"
                                : ways[rule().decision].mark
                          }
                          title={ruleTitle(rule())}
                          line={ruleLine(rule())}
                          at=""
                        />
                      )}
                    </For>
                  </Group>
                )}
              </For>
              <Show when={told().granted.length}>
                <Group
                  name={t("Until a task ends", "仕事が終わるまで聞かない")}
                  count={told().granted.length}
                >
                  <For each={told().granted} keyed={(one) => one.id}>
                    {(one) => (
                      <Row
                        to={`/rules/${one().id}`}
                        on={open() === one().id}
                        mark="ok"
                        title={grantedTitle(one())}
                        line={t(
                          `Task ${one().task} · ${one().account}`,
                          `仕事 ${one().task} · ${one().account}`,
                        )}
                        at=""
                      />
                    )}
                  </For>
                </Group>
              </Show>
              <p class="foot">
                {t(
                  "What no rule fits passes only where you plainly asked for it. You are asked about the rest.",
                  "どれにも当たらない操作は、あなたが頼んだと読み取れるときだけ進めます。ほかは聞きます。",
                )}
              </p>
            </>
          )}
        </Told>
      }
    >
      <Show when={reading.told()}>
        {(told) => (
          <Switch
            fallback={
              <Empty>
                {t(
                  "This rule is not there any more.",
                  "この決めごとは、もうありません。",
                )}
              </Empty>
            }
          >
            <Match when={open() === "policy"}>
              <PolicyView policy={told().policy} />
            </Match>
            <Match when={told().rules.find(({ id }) => id === open())}>
              {(rule) => <RuleView rule={rule()} passkey={told().passkey} />}
            </Match>
            <Match when={told().granted.find(({ id }) => id === open())}>
              {(one) => <GrantedView one={one()} />}
            </Match>
          </Switch>
        )}
      </Show>
    </Split>
  );
}

import { createSignal, For, Show } from "solid-js";
import {
  type Account,
  type Accounts,
  areMany,
  describable,
  findTools,
  groupTools,
  type How,
  howNames,
  hows,
  type Tool,
  toDescribe,
  toolLine,
  toSettle,
} from "../src/accounts.ts";
import { Confirm } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import { signed } from "../src/passkey.ts";
import {
  lookAgain,
  notify,
  Refusal,
  send,
  submit,
  why,
} from "../src/server.ts";
import { Filter } from "./index.tsx";
import { Check, Fold, FoldHead, Warn } from "./ui.tsx";

// What may be done with the tools of an account.

/** How often a day a tool passes at first. */
const PER_DAY = 20;

const FindTool = (props: { words: string; set: (words: string) => void }) => (
  <input
    type="text"
    class="find-in"
    aria-label={t("Find a tool", "道具を探す")}
    placeholder={t("Find a tool by its name", "道具を名前で探す")}
    autocomplete="off"
    spellcheck={false}
    value={props.words}
    onInput={(event) => props.set(event.currentTarget.value)}
  />
);

const NoTool = () => (
  <p class="hint">
    {t("No tool has that name.", "その名前の道具はありません。")}
  </p>
);

/** What the person asked for that takes the passkey. */
interface Wish {
  tool: Tool;
  how: How;
}

export function Tools(props: {
  account: Account;
  tools: Tool[];
  told: Accounts;
}) {
  const [wish, setWish] = createSignal<Wish>();
  const [perDay, setPerDay] = createSignal(PER_DAY);
  const [trusting, setTrusting] = createSignal(false);
  const [words, setWords] = createSignal("");
  const [folds, setFolds] = createSignal<Record<string, boolean>>({});
  const claimed = () => groupTools(props.tools).claimed.length;
  const isSearched = () => words().trim() !== "";
  const found = () => findTools(props.tools, words());
  const groups = () => groupTools(found());
  const isFixed = () => !props.told.rules_read;

  /** Only the server knows whether an answer of the passkey is needed: that
   * hangs on all the rules there are. */
  const choose = async (tool: Tool, how: How) => {
    if (how === (tool.rule ?? "usual")) return;
    setPerDay(PER_DAY);
    if (how === "allow") return setWish({ tool, how });
    const { fields } = toSettle(props.account.id, tool.name, how);
    try {
      await submit("/accounts/tool", fields);
      notify(t("Kept", "決めました"));
    } catch (error) {
      if (error instanceof Refusal && error.status === 403)
        return setWish({ tool, how });
      const reason = why(error);
      notify(
        t(`That was not done. ${reason}`, `できませんでした。${reason}`),
        true,
      );
    }
    lookAgain();
  };
  const settle = async (signal: AbortSignal) => {
    const wished = wish();
    if (!wished) return;
    const { tool, how } = wished;
    const { fields, purpose } = toSettle(
      props.account.id,
      tool.name,
      how,
      perDay(),
    );
    const answer = await signed(purpose, signal);
    await send(
      "/accounts/tool",
      [...fields, ...answer],
      t("Kept", "決めました"),
    );
    setWish(undefined);
  };
  const believe = async (signal: AbortSignal) => {
    const { id } = props.account;
    const answer = await signed(`/accounts/believe ${id} believe`, signal);
    await send(
      "/accounts/believe",
      [["account", id], ["how", "believe"], ...answer],
      t("It is believed now", "申告を信じることにしました"),
    );
    setTrusting(false);
  };
  const doubt = () =>
    void send(
      "/accounts/believe",
      { account: props.account.id, how: "ask" },
      t("You are asked again", "次から、また聞きます"),
    );

  const Line = (line: { tool: Tool }) => (
    <li>
      <div>
        <strong>{line.tool.name}</strong>
        <Show when={line.tool.title}>
          <span>{line.tool.title}</span>
        </Show>
        <span class="hint">{toolLine(props.account, line.tool)}</span>
      </div>
      <Show when={!isFixed()}>
        <Filter
          label={line.tool.name}
          options={hows(line.tool).map((how) => [how, howNames[how]()])}
          value={line.tool.rule ?? "usual"}
          set={(how) => void choose(line.tool, how as How)}
        />
      </Show>
    </li>
  );
  const Lines = (props: { of: Tool[] }) => (
    <ul class="tool-list">
      <For each={props.of} keyed={(tool) => tool.name}>
        {(tool) => <Line tool={tool()} />}
      </For>
    </ul>
  );
  /** A list that folds when it is long. While one searches it is open. */
  const List = (list: { id: string; name: string; of: Tool[] }) => {
    const isShown = () => folds()[list.id] ?? !areMany(list.of);
    const fold = () => setFolds({ ...folds(), [list.id]: !isShown() });
    const count = () => <span class="hint">{list.of.length}</span>;
    return (
      <Show when={list.of.length}>
        <section class={["part folder", { open: !isSearched() && isShown() }]}>
          <h3>
            <Show
              when={!isSearched()}
              fallback={
                <>
                  {list.name}
                  {count()}
                </>
              }
            >
              <FoldHead
                name={list.name}
                count={String(list.of.length)}
                isOpen={isShown()}
                turn={fold}
              />
            </Show>
          </h3>
          <Show when={isSearched() || isShown()}>
            <div class="opened">
              <Lines of={list.of} />
            </div>
          </Show>
        </section>
      </Show>
    );
  };
  const isOpen = (how: "allow" | "other") =>
    !!wish() && (wish()?.how === "allow") === (how === "allow");
  return (
    <>
      <Show when={isFixed()}>
        <Warn bad>
          {t(
            "Your rules are not understood at the moment, so nothing can be settled here. ",
            "決めごとのファイルが読めないので、いまは変えられません。",
          )}
          <a class="goes" href="/rules">
            {t("See the rules", "決めごとを見る")}
          </a>
        </Warn>
      </Show>
      <Show when={claimed() || props.account.trusts_claims}>
        <div>
          <Check
            on={props.account.trusts_claims}
            set={(on) => (on ? setTrusting(true) : doubt())}
          >
            {t(
              "Believe it where it says that a tool only reads, and let it pass without a question",
              "「読むだけ」という申告を信じて、聞かずに通す",
            )}{" "}
            <span class="hint">
              {t(
                `It says so of ${claimed()} of its ${props.tools.length} tools. Nobody checked it.`,
                `${props.tools.length}個の道具のうち、${claimed()}個がそうです。申告が本当かは、Akasha には確かめられません。`,
              )}
            </span>
          </Check>
        </div>
      </Show>
      <Show when={areMany(props.tools)}>
        <FindTool words={words()} set={setWords} />
      </Show>
      <List
        id="others"
        name={t("What can do something", "何かをする道具")}
        of={groups().others}
      />
      <List
        id="claimed"
        name={t(
          "What only reads, as the service says",
          "読むだけの道具（サービスの申告）",
        )}
        of={groups().claimed}
      />
      <List
        id="reads"
        name={t("What only reads", "読むだけの道具")}
        of={groups().reads}
      />
      <Show when={isSearched() && !found().length}>
        <NoTool />
      </Show>
      <p class="hint">
        {t(
          "“As usual” leaves it to your other rules and to what you asked for. ",
          "「おまかせ」は、ほかの決めごとと、あなたが頼んだことで決まります。",
        )}
        <a class="goes" href="/rules">
          {t("All rules", "決めごとをすべて見る")}
        </a>
      </p>
      <Confirm
        open={isOpen("allow")}
        close={() => setWish(undefined)}
        title={t("Do not ask about this tool", "この道具は、次から聞かない")}
        passkey={props.told.passkey}
        go={t("Do not ask", "聞かないことにする")}
        hint={t(
          "For ten minutes after it, you can settle more tools this way without it.",
          "確かめたあと10分間は、続けてほかの道具も決められます。",
        )}
        act={settle}
      >
        <p>
          {t(
            `${wish()?.tool.name} then happens in ${props.account.name} without a question, wherever it acts.`,
            `${props.account.name} の ${wish()?.tool.name} を、次から聞かずに通します。相手や場所では絞れません。`,
          )}
        </p>
        <div class="field">
          <label for="per-day">
            {t("How often a day at most", "1日に何回まで")}
          </label>
          <input
            id="per-day"
            type="number"
            min="1"
            max="999"
            value={perDay()}
            onInput={(event) =>
              setPerDay(
                Math.min(
                  999,
                  Math.max(1, event.currentTarget.valueAsNumber || 1),
                ),
              )
            }
          />
          <p class="hint">
            {t("After that you are asked.", "超えた分は聞きます。")}
          </p>
        </div>
      </Confirm>
      <Confirm
        open={isOpen("other")}
        close={() => setWish(undefined)}
        title={t(
          `${howNames[wish()?.how ?? "usual"]()}: ${wish()?.tool.name}`,
          `${wish()?.tool.name} を「${howNames[wish()?.how ?? "usual"]()}」にする`,
        )}
        passkey={props.told.passkey}
        go={t("Change it", "変える")}
        act={settle}
      >
        <p>
          {t(
            "Less is asked or forbidden than now, so your passkey has to confirm it.",
            "いまより通りやすくなるので、本人かを確かめます。",
          )}
        </p>
      </Confirm>
      <Confirm
        open={trusting()}
        close={() => setTrusting(false)}
        title={t(
          "Believe what the service says",
          "「読むだけ」という申告を信じる",
        )}
        passkey={props.told.passkey}
        go={t("Believe it", "信じる")}
        act={believe}
      >
        <p>
          {t(
            "These tools pass without a question, and so does each one it says that of later. A tool that changes something in spite of it would do so unasked. Your rules hold all the same.",
            "ここにある道具と、あとから「読むだけ」と申告された道具を、聞かずに通します。申告が間違っていて何かを変える道具でも、聞かずに動きます。決めごとは、そのまま効きます。",
          )}
        </p>
      </Confirm>
    </>
  );
}

/** Which argument says where a tool acts, which a rule for one place needs. */
export function Targets(props: {
  account: Account;
  tools: Tool[];
  told: Accounts;
}) {
  const [own, setOwn] = createSignal<Record<string, string>>({});
  const [isOpen, setOpen] = createSignal(false);
  const [words, setWords] = createSignal("");
  const tools = () => describable(props.tools);
  const found = () => findTools(tools(), words());
  const said = (tool: Tool) => own()[tool.name] ?? tool.target ?? "";
  const isChanged = () =>
    tools().some((tool) => said(tool) !== (tool.target ?? ""));
  const save = async (signal: AbortSignal) => {
    const all = tools().map((tool): [string, string] => [
      tool.name,
      said(tool),
    ]);
    const { fields, purpose } = toDescribe(props.account.id, all);
    const answer = await signed(purpose, signal);
    const isDone = await send(
      "/accounts/describe",
      [...fields, ...answer],
      t("Kept", "決めました"),
    );
    setOpen(false);
    if (isDone) setOwn({});
  };
  return (
    <Show when={tools().length}>
      <Fold name={t("Where its tools act", "道具がどこに効くかを教える")}>
        <p class="hint">
          {t(
            "Say which argument of a tool names the place it acts on, such as a team or a folder. You can then make rules for one place. Gate takes the name as it is written in the call, and does not ask the service about it.",
            "チームやフォルダーなど、場所を表す引数を選びます。すると、場所ごとの決めごとを作れます。Gate は、呼び出しに書かれた名前をそのまま使い、サービスには確かめません。",
          )}
        </p>
        <Show when={areMany(tools())}>
          <FindTool words={words()} set={setWords} />
        </Show>
        <Show when={!found().length}>
          <NoTool />
        </Show>
        <ul class="lines">
          <For each={found()} keyed={(tool) => tool.name}>
            {(tool) => (
              <li>
                <code>{tool().name}</code>
                <select
                  aria-label={tool().name}
                  onChange={(event) =>
                    setOwn({
                      ...own(),
                      [tool().name]: event.currentTarget.value,
                    })
                  }
                >
                  <option value="" selected={!said(tool())}>
                    {t("Not said", "決めない")}
                  </option>
                  <For each={tool().arguments ?? []}>
                    {(name) => (
                      <option value={name} selected={said(tool()) === name}>
                        {name}
                      </option>
                    )}
                  </For>
                </select>
              </li>
            )}
          </For>
        </ul>
        <p>
          <button
            type="button"
            disabled={!isChanged()}
            onClick={() => setOpen(true)}
          >
            {t("Keep this…", "この内容にする…")}
          </button>
        </p>
        <Confirm
          open={isOpen()}
          close={() => setOpen(false)}
          title={t("Where its tools act", "道具がどこに効くか")}
          passkey={props.told.passkey}
          go={t("Keep this", "この内容にする")}
          act={save}
        >
          <p>
            {t(
              "A rule for one place then goes by these arguments.",
              "場所ごとの決めごとは、選んだ引数で見分けます。",
            )}
          </p>
        </Confirm>
      </Fold>
    </Show>
  );
}

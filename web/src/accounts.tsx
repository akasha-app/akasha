import { createSignal, For, Match, Show, Switch } from "solid-js";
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
  standing,
  type Tool,
  toDescribe,
  toolLine,
  toSettle,
} from "./accounts.ts";
import { Confirm } from "./dialog.tsx";
import { t } from "./language.ts";
import { createOpen } from "./list.ts";
import {
  addressFlaw,
  failure,
  nameFlaw,
  notes,
  type Offer,
  offerLine,
  type Step,
  serviceName,
  steps,
  stepsAgain,
  suggested,
  toConnect,
  type Way,
  wayName,
} from "./offers.ts";
import { signed } from "./passkey.ts";
import { go, one } from "./route.ts";
import {
  createReading,
  leave,
  lookAgain,
  notify,
  Refusal,
  send,
  submit,
  why,
} from "./server.ts";
import {
  Check,
  Detail,
  Empty,
  Facts,
  Filter,
  Fold,
  Group,
  Icon,
  Part,
  Problems,
  Row,
  Split,
  Told,
  Warn,
  Words,
} from "./ui.tsx";

/** How often a day a tool passes at first. */
const PER_DAY = 20;

/** Gate takes a form at the address of the page alone. */
const Elsewhere = (props: { site: string | null; path: string }) => (
  <Show when={props.site}>
    {(site) => (
      <Warn>
        {t(
          "Accounts are connected and changed at ",
          "サービスの設定は、こちらで開いたときだけ変えられます：",
        )}
        <a href={`${site()}${props.path}`}>{`${site()}${props.path}`}</a>
      </Warn>
    )}
  </Show>
);

const Steps = (props: { of: Step[] }) => (
  <ol class="steps">
    <For each={props.of}>
      {(step) => (
        <li>
          <p>
            <Words of={step.words} />
          </p>
          <Show when={step.link}>
            {(link) => (
              <a
                class="out"
                href={link().to}
                target="_blank"
                rel="noopener noreferrer"
              >
                <Icon name="external" />
                {link().name}
              </a>
            )}
          </Show>
        </li>
      )}
    </For>
  </ol>
);

// ---- The tools of an account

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

function Tools(props: { account: Account; tools: Tool[]; told: Accounts }) {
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
    <ul class="settled">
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
        <section class="part">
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
              <button
                type="button"
                class="folds"
                aria-expanded={isShown() ? "true" : "false"}
                onClick={fold}
              >
                <Icon name="right" />
                <span>{list.name}</span>
                {count()}
              </button>
            </Show>
          </h3>
          <Show when={isSearched() || isShown()}>
            <Lines of={list.of} />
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
          <a href="/rules">{t("See the rules", "決めごとを見る")}</a>
        </Warn>
      </Show>
      <Show when={claimed() || props.account.trusts_claims}>
        <Part
          name={t(
            "Tools the service says only read",
            "「読むだけ」とサービスが申告した道具",
          )}
        >
          <Check
            on={props.account.trusts_claims}
            set={(on) => (on ? setTrusting(true) : doubt())}
          >
            {t(
              "Believe it, and let them pass without a question",
              "申告を信じて、聞かずに通す",
            )}
            <span class="hint">
              {t(
                `It says so of ${claimed()} of its ${props.tools.length} tools. Nobody checked it.`,
                `${props.tools.length}個の道具のうち、${claimed()}個がそうです。申告が本当かは、Akasha には確かめられません。`,
              )}
            </span>
          </Check>
        </Part>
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
        <a href="/rules">{t("All rules", "決めごとをすべて見る")}</a>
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
function Targets(props: { account: Account; tools: Tool[]; told: Accounts }) {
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

// ---- An account

type Act = "sign-in" | "rekey" | "disconnect";

function AccountView(props: {
  account: Account;
  told: Accounts;
  isNew: boolean;
}) {
  const [act, setAct] = createSignal<Act>();
  const state = () => standing(props.account);
  const canChange = () => !props.told.elsewhere;
  const sign = async (path: string, signal: AbortSignal) => {
    const { id } = props.account;
    const answer = await signed(`${path} ${id}`, signal);
    return [["account", id], ...answer] as [string, string][];
  };
  /** The page for the keys takes the place of this one. */
  const toKeys = (path: string) => async (signal: AbortSignal) =>
    leave(path, await sign(path, signal));
  const disconnect = async (signal: AbortSignal) => {
    const path = "/accounts/disconnect";
    const isDone = await send(
      path,
      await sign(path, signal),
      t("Disconnected", "接続をやめました"),
    );
    setAct(undefined);
    if (isDone) go("/accounts");
  };
  const again = () => stepsAgain(props.account.service, props.told.site);
  return (
    <Detail
      kind={serviceName(props.account.service)}
      mark={state().mark}
      state={state().words}
      title={props.account.name}
      bar={
        canChange() && (
          <>
            <Show
              when={props.account.signed_out || props.account.can_sign_in_again}
            >
              <button
                type="button"
                class={{ go: props.account.signed_out }}
                onClick={() => setAct("sign-in")}
              >
                {t("Sign in again…", "もう一度ログイン…")}
              </button>
            </Show>
            <Show when={props.account.takes_keys}>
              <button type="button" onClick={() => setAct("rekey")}>
                {t("Give it new keys…", "鍵を入れ替える…")}
              </button>
            </Show>
            <button
              type="button"
              class="stop"
              onClick={() => setAct("disconnect")}
            >
              {t("Disconnect…", "接続をやめる…")}
            </button>
          </>
        )
      }
    >
      <Show when={props.isNew}>
        <p class="given" role="status">
          {t(
            "It is connected. Nothing has to be settled now: whatever you leave as it is asks you where it has to.",
            "つながりました。いま何も決めなくても使えます。必要なときに、あなたに聞きます。",
          )}
        </p>
      </Show>
      <Show when={state().more}>
        {(more) => (
          <Warn bad={state().mark === "bad"}>
            <Words of={more()} />
          </Warn>
        )}
      </Show>
      <Elsewhere
        site={props.told.elsewhere}
        path={`/accounts/${props.account.id}`}
      />
      <Facts
        of={[
          [t("Workspace", "ワークスペース"), props.account.signed_in.workspace],
          [t("App", "アプリ"), props.account.signed_in.app],
          [t("Person", "名義"), props.account.signed_in.person],
          [
            t("Address", "アドレス"),
            props.account.address && <code>{props.account.address}</code>,
          ],
          [
            t("What arrives", "届くもの"),
            !props.account.tells_news && t("Nothing", "なし"),
          ],
          [
            t("Keys", "鍵"),
            t(
              "Gate holds them, encrypted. The secretary never sees them.",
              "Gate が暗号にして持っています。秘書には見えません。",
            ),
          ],
        ]}
      />
      <Show
        when={props.account.tools}
        fallback={
          <p class="hint">
            {t(
              "Its tools cannot be read at the moment.",
              "いまは道具を読めません。",
            )}
          </p>
        }
      >
        {(tools) => (
          <>
            <Tools account={props.account} tools={tools()} told={props.told} />
            <Show when={canChange()}>
              <Targets
                account={props.account}
                tools={tools()}
                told={props.told}
              />
            </Show>
          </>
        )}
      </Show>
      <Confirm
        open={act() === "sign-in"}
        close={() => setAct(undefined)}
        title={t(
          `Sign in to ${props.account.name} again`,
          `${props.account.name} にもう一度ログインする`,
        )}
        passkey={props.told.passkey}
        go={t("Go on", "次へ")}
        act={toKeys("/accounts/sign-in")}
      >
        <Steps of={again()} />
        <p>
          {t(
            "It stays the same account. The next page leads to the service.",
            "アカウントは同じままです。次の画面から、サービスへ進みます。",
          )}
        </p>
      </Confirm>
      <Confirm
        open={act() === "rekey"}
        close={() => setAct(undefined)}
        title={t("Give it new keys", "鍵を入れ替える")}
        passkey={props.told.passkey}
        go={t("Go on", "次へ")}
        act={toKeys("/accounts/rekey")}
      >
        <p>
          {t(
            "You type them on the next page. They go to Gate alone. This is for an account you connected with keys of your own.",
            "次の画面で貼ります。届くのは Gate だけです。自分の鍵でつないだアカウントで使います。",
          )}
        </p>
      </Confirm>
      <Confirm
        open={act() === "disconnect"}
        close={() => setAct(undefined)}
        title={t(
          `Disconnect ${props.account.name}`,
          `${props.account.name} の接続をやめる`,
        )}
        passkey={props.told.passkey}
        go={t("Disconnect", "接続をやめる")}
        act={disconnect}
      >
        <ul class="made">
          <li>
            <strong>{t("What goes", "なくなるもの")}</strong>
            <span>
              {t(
                "Its keys, and what still waits for your answer",
                "Gate が持つ鍵と、まだ返事を待っているもの",
              )}
            </span>
          </li>
          <li>
            <strong>{t("What stays", "残るもの")}</strong>
            <span>
              {t(
                "Your rules that name it. They hold for the next account you connect under this name",
                "このアカウントの決めごと。次に同じ名前でつないだものに効きます",
              )}
            </span>
          </li>
          <li>
            <strong>{t("At the service", "サービスの側")}</strong>
            <span>
              {t(
                "What you allowed there is taken back there",
                "そちらに残る許可は、そちらの設定で消してください",
              )}
            </span>
          </li>
        </ul>
      </Confirm>
    </Detail>
  );
}

// ---- Connecting

function Connect(props: { offer: Offer; told: Accounts }) {
  const { service } = props.offer;
  const taken = () => props.told.accounts.map(({ name }) => name);
  const [how, setHow] = createSignal(props.offer.ways[0]?.how);
  const way = () =>
    (props.offer.ways.find((way) => way.how === how()) ??
      props.offer.ways[0]) as Way;
  const [name, setName] = createSignal(suggested(service, taken()));
  const [person, setPerson] = createSignal("");
  const [address, setAddress] = createSignal("");
  const [isOwn, setOwn] = createSignal(false);
  const [isOpen, setOpen] = createSignal(false);
  const [isTried, setTried] = createSignal(false);
  const flaws = () => ({
    name: nameFlaw(name().trim(), taken()),
    person:
      way().needs_person && !person().trim()
        ? t("It is missing.", "入力してください。")
        : "",
    address: way().needs_address ? addressFlaw(address().trim()) : "",
  });
  const flaw = (of: "name" | "person" | "address") => isTried() && flaws()[of];
  const next = (event: Event) => {
    event.preventDefault();
    setTried(true);
    if (!Object.values(flaws()).some(Boolean)) setOpen(true);
  };
  const connect = async (signal: AbortSignal) => {
    const { fields, purpose } = toConnect(service, way(), {
      name: name().trim(),
      person: person().trim(),
      address: address().trim(),
      own: isOwn() && way().how === "sign-in",
    });
    leave("/accounts/connect", [...fields, ...(await signed(purpose, signal))]);
  };
  const Field = (field: {
    id: "name" | "person" | "address";
    label: string;
    value: string;
    set: (value: string) => void;
    hint?: string;
  }) => (
    <div class="field">
      <label for={field.id}>{field.label}</label>
      <input
        type="text"
        id={field.id}
        value={field.value}
        inputmode={field.id === "address" ? "url" : undefined}
        autocomplete="off"
        autocapitalize="none"
        spellcheck={false}
        aria-invalid={flaw(field.id) ? "true" : undefined}
        onInput={(event) => field.set(event.currentTarget.value)}
      />
      <Show
        when={flaw(field.id)}
        fallback={
          <Show when={field.hint}>
            <p class="hint">{field.hint}</p>
          </Show>
        }
      >
        {(flaw) => (
          <p class="bad" role="alert">
            <Words of={flaw()} />
          </p>
        )}
      </Show>
    </div>
  );
  return (
    <form class="whole" onSubmit={next}>
      <Detail
        kind={t("Connect", "つなぐ")}
        mark="off"
        state={offerLine(props.offer)}
        title={serviceName(service)}
        bar={
          !props.told.elsewhere && (
            <>
              <button type="submit" class="go">
                {t("Go on…", "次へ…")}
              </button>
              <a class="button" href="/accounts">
                {t("Leave it", "やめる")}
              </a>
            </>
          )
        }
      >
        <Elsewhere
          site={props.told.elsewhere}
          path={`/accounts/new-${service}`}
        />
        <Show when={props.offer.ways.length > 1}>
          <Filter
            label={t("How to connect it", "つなぎ方")}
            options={props.offer.ways.map((way) => [way.how, wayName(way)])}
            value={way().how}
            set={(how) => setHow(how as Way["how"])}
          />
        </Show>
        <Part name={t("What to do", "すること")}>
          <Steps of={steps(props.offer, way(), props.told.site)} />
        </Part>
        <Show when={!props.told.elsewhere}>
          <Field
            id="name"
            label={t("What you call it", "このアカウントの呼び名")}
            value={name()}
            set={setName}
            hint={t(
              "Your rules and questions call it by this name.",
              "決めごとや質問に、この名前で出ます。",
            )}
          />
          <Show when={way().needs_person}>
            <Field
              id="person"
              label={
                service === "slack"
                  ? t("Your member ID", "あなたのメンバー ID")
                  : t("Your id there", "サービスでのあなたの ID")
              }
              value={person()}
              set={setPerson}
            />
          </Show>
          <Show when={way().needs_address}>
            <Field
              id="address"
              label={t("Address of its MCP server", "MCP サーバーのアドレス")}
              value={address()}
              set={setAddress}
            />
            <Show when={way().how === "sign-in"}>
              <Check on={isOwn()} set={setOwn}>
                {t("I registered a client there", "登録したクライアントを使う")}
                <span class="hint">
                  {t(
                    `Only where the service lets no program register by itself. Its address to come back to is ${props.told.site}/accounts/connect`,
                    `サービスに言われたときだけ使います。戻り先は ${props.told.site}/accounts/connect にします`,
                  )}
                </span>
              </Check>
            </Show>
          </Show>
        </Show>
        <For each={notes(props.offer, way())}>
          {(note) => (
            <p class="hint">
              <Words of={note} />
            </p>
          )}
        </For>
        <Show when={props.offer.app_definition && way().how === "keys"}>
          <Fold name={t("What the app is made from", "アプリの中身")}>
            <pre>{props.offer.app_definition}</pre>
          </Fold>
        </Show>
      </Detail>
      <Confirm
        open={isOpen()}
        close={() => setOpen(false)}
        title={t(
          `Connect ${serviceName(service)}`,
          `${serviceName(service)} をつなぐ`,
        )}
        passkey={props.told.passkey}
        go={t("Go on", "次へ")}
        act={connect}
      >
        <ul class="made">
          <li>
            <strong>{t("Name", "呼び名")}</strong>
            <span>{name().trim()}</span>
          </li>
          <Show when={way().needs_address}>
            <li>
              <strong>{t("Address", "アドレス")}</strong>
              <span>{address().trim()}</span>
            </li>
          </Show>
        </ul>
        <p>
          {way().fields.length
            ? t(
                "The next page asks for the keys. They go to Gate alone.",
                "次の画面で鍵を貼ります。届くのは Gate だけです。",
              )
            : t(
                "The next page leads to the service.",
                "次の画面から、サービスへ進みます。",
              )}
        </p>
      </Confirm>
    </form>
  );
}

/** Gate makes a key as it starts for the first time, and the system may ask
 * about that. So it does not before the person wants an account. */
function SetUp(props: { told: Accounts }) {
  const [isOpen, setOpen] = createSignal(false);
  const setUp = async (signal: AbortSignal) => {
    const answer = await signed("/accounts/set-up ", signal);
    await send("/accounts/set-up", answer, t("Gate starts", "Gate を始めます"));
    setOpen(false);
  };
  return (
    <Detail
      kind={t("Accounts", "サービス")}
      mark="off"
      state={t("Not set up", "まだ使っていない")}
      title={t("Set up Gate first", "はじめに Gate を用意する")}
      bar={
        !props.told.elsewhere && (
          <button type="button" class="go" onClick={() => setOpen(true)}>
            {t("Set it up…", "用意する…")}
          </button>
        )
      }
    >
      <p class="lead">
        {t(
          "Gate holds your accounts and their keys, encrypted. The secretary never sees them.",
          "Gate は、つないだサービスの鍵を暗号にして持つところです。秘書からは見えません。",
        )}
      </p>
      <p>
        <Words
          of={
            props.told.keychain
              ? t(
                  "The key to them is made now and kept in the keychain of the computer Akasha runs on, which may ask you for it there.",
                  "それを守る鍵を、Akasha が動くパソコンのキーチェーンに作ります。そのパソコンに確認の窓が出ることがあります。",
                )
              : t(
                  "The key to them has to be in `AKASHA_GATE_KEY` where `akasha serve` was started.",
                  "それを守る鍵は、`akasha serve` を始めるときの `AKASHA_GATE_KEY` に入れておきます。",
                )
          }
        />
      </p>
      <Elsewhere site={props.told.elsewhere} path="/accounts" />
      <Confirm
        open={isOpen()}
        close={() => setOpen(false)}
        title={t("Set up Gate", "Gate を用意する")}
        passkey={props.told.passkey}
        go={t("Set it up", "用意する")}
        act={setUp}
      >
        <p>
          {t(
            "You can connect services after that.",
            "このあと、サービスをつなげるようになります。",
          )}
        </p>
      </Confirm>
    </Detail>
  );
}

// ---- The page

/** What Gate or a service led back with. It stands in the address. */
function cameBack() {
  one();
  return new URLSearchParams(location.search);
}

export function AccountsPage() {
  const reading = createReading<Accounts>({ path: () => "/api/accounts" });
  const accounts = () => reading.told()?.accounts ?? [];
  const broken = () =>
    accounts().filter((one) => ["you", "bad"].includes(standing(one).mark));
  const working = () => accounts().filter((one) => !broken().includes(one));
  const first = createOpen(
    () => "accounts",
    () => reading.told() && [...broken(), ...working()].map(({ id }) => id),
  );
  const connected = () =>
    one() === "connect" ? cameBack().get("connected") : undefined;
  const open = () => {
    if (one() === "again") return broken()[0]?.id ?? accounts()[0]?.id;
    return connected() ?? first();
  };
  const account = () => accounts().find(({ id }) => id === open());
  const offer = () =>
    reading.told()?.offers?.find(({ service }) => `new-${service}` === one());
  /** Nothing where nothing went wrong. */
  const wrong = () => {
    if (one() !== "connect") return undefined;
    const back = cameBack();
    if (back.has("refused"))
      return [
        t("It was not connected.", "つなげませんでした。"),
        t(
          "It was not allowed at the service.",
          "サービスの画面で、許可されませんでした。",
        ),
      ] as [string, string];
    const code = back.get("failed");
    return code === null
      ? undefined
      : failure(code, back.get("why"), reading.told()?.site ?? "");
  };
  /** Whether there is nothing to do but to choose from the list, which a phone
   * hides behind whatever is open. */
  const isChoosing = () =>
    one() === "connect" &&
    !!reading.told()?.has_gate &&
    !wrong() &&
    !connected();
  const Line = (props: { account: Account }) => (
    <Row
      to={`/accounts/${props.account.id}`}
      on={!offer() && open() === props.account.id}
      mark={standing(props.account).mark}
      title={props.account.name}
      line={`${serviceName(props.account.service)} · ${standing(props.account).words}`}
      at=""
    />
  );
  return (
    <Split
      title={t("Accounts", "サービス")}
      to="/accounts"
      isOpen={!!one() && !isChoosing()}
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <Show when={broken().length}>
                <Group name={t("Need you", "直すもの")} count={broken().length}>
                  <For each={broken()} keyed={(one) => one.id}>
                    {(one) => <Line account={one()} />}
                  </For>
                </Group>
              </Show>
              <Show when={working().length}>
                <Group
                  name={t("Connected", "つながっている")}
                  count={working().length}
                >
                  <For each={working()} keyed={(one) => one.id}>
                    {(one) => <Line account={one()} />}
                  </For>
                </Group>
              </Show>
              <Show when={told().offers}>
                {(offers) => (
                  <Group name={t("Connect", "つなぐ")}>
                    <For each={offers()} keyed={(one) => one.service}>
                      {(one) => (
                        <li class={["row", { on: offer() === one() }]}>
                          <a
                            href={`/accounts/new-${one().service}`}
                            aria-current={
                              offer() === one() ? "true" : undefined
                            }
                          >
                            <span class="state off">
                              <Icon name="plus" />
                            </span>
                            <span class="row-title">
                              {serviceName(one().service)}
                            </span>
                            <span class="row-at" />
                            <span class="row-line">{offerLine(one())}</span>
                          </a>
                        </li>
                      )}
                    </For>
                  </Group>
                )}
              </Show>
              <Show when={told().has_gate}>
                <p class="foot">
                  <a href="/ledger">
                    {t("Everything Gate did", "Gate がしたことをすべて見る")}
                  </a>
                </p>
              </Show>
              <Show when={!told().has_gate}>
                <Empty>
                  <p>
                    {t(
                      "No service is connected yet.",
                      "つないだサービスはまだありません。",
                    )}
                  </p>
                  <a class="link" href="/accounts/connect">
                    {t("Set up Gate", "Gate を用意する")}
                  </a>
                </Empty>
              </Show>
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
                <Show when={wrong()}>
                  {(wrong) => <Problems of={[wrong()]} />}
                </Show>
                <p>
                  {!one() || one() === "connect" || one() === "again"
                    ? t(
                        "Choose a service to connect.",
                        "つなぐサービスを選んでください。",
                      )
                    : t("This is not there.", "これはありません。")}
                </p>
              </Empty>
            }
          >
            <Match when={!told().has_gate}>
              <SetUp told={told()} />
            </Match>
            <Match when={!told().offers}>
              <Empty>
                <p>{t("Gate starts.", "Gate を始めています。")}</p>
                <p>
                  {told().keychain
                    ? t(
                        "The computer may ask there whether Akasha may use the keychain, which holds the key to your accounts. ",
                        "Akasha が動くパソコンに、キーチェーンを使ってよいかの確認が出ることがあります。",
                      )
                    : t("This takes a moment. ", "少し待ってください。")}
                  {t(
                    "Where this lasts, the Desk says what is wrong.",
                    "長くかかるときは、「待っている」に理由が出ます。",
                  )}
                </p>
              </Empty>
            </Match>
            <Match when={offer()?.service} keyed>
              <Show when={offer()}>
                {(offer) => <Connect offer={offer()} told={told()} />}
              </Show>
            </Match>
            <Match when={!wrong() && account()?.id} keyed>
              <Show when={account()}>
                {(one) => (
                  <AccountView
                    account={one()}
                    told={told()}
                    isNew={!!connected()}
                  />
                )}
              </Show>
            </Match>
          </Switch>
        )}
      </Show>
    </Split>
  );
}

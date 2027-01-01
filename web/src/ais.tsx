import { createSignal, For, Show } from "solid-js";
import {
  type Ai,
  type Ais,
  type Asked,
  aiName,
  change,
  gone,
  groupTools,
  type ToShow,
  toolWords,
} from "./ais.ts";
import { Confirm } from "./dialog.tsx";
import { t, time } from "./language.ts";
import { createOpen } from "./list.ts";
import { signed } from "./passkey.ts";
import { one } from "./route.ts";
import { createReading, notify, send, submit, why } from "./server.ts";
import {
  Check,
  Detail,
  Empty,
  Facts,
  Group,
  Icon,
  Part,
  Row,
  Split,
  Told,
  Unseen,
  Warn,
} from "./ui.tsx";

const redirect = (ai: { redirect: string; is_here: boolean }) => (
  <>
    <code>{ai.redirect}</code>
    <Show when={ai.is_here}>
      <span class="hint">
        {" "}
        {t(
          "On this computer. Any program there may be behind it.",
          "このパソコンの中です。どのプログラムが受け取るかは、わかりません。",
        )}
      </span>
    </Show>
  </>
);

/** Every tool there is, to be marked. */
function Tools(props: {
  from: ToShow;
  /** What it is shown now. */
  shown: string[];
  marked: string[];
  set: (marked: string[]) => void;
}) {
  const mark = (ids: string[], on: boolean) =>
    props.set([
      ...props.marked.filter((id) => !ids.includes(id)),
      ...(on ? ids : []),
    ]);
  const Line = (line: { id: string; name: string; hint?: string }) => (
    <li>
      <Check
        on={props.marked.includes(line.id)}
        set={(on) => mark([line.id], on)}
      >
        {line.name}
        <Show when={line.hint}>
          <span class="hint">{line.hint}</span>
        </Show>
      </Check>
    </li>
  );
  const lost = () => gone(props.from.accounts, props.shown);
  return (
    <>
      <p class="hint">
        {t(
          "It is shown what you mark, and nothing else. It reads at once, unless a rule of yours forbids it. Whatever it does beyond that waits for you, unless you made a rule for this AI.",
          "印を付けた道具だけが見えます。読むことは、決めごとで止めていなければすぐできます。それ以外は、この AI のための決めごとがなければ、毎回あなたに聞きます。",
        )}
      </p>
      <For
        each={props.from.accounts}
        keyed={(account) => account.id}
        fallback={
          <p>
            {t(
              "No account is connected, so there is nothing to show it yet.",
              "つないだサービスがないので、見せられる道具がありません。",
            )}
          </p>
        }
      >
        {(account) => (
          <Part name={`${account().name} (${account().service})`}>
            <For
              each={groupTools(account())}
              keyed={(group) => group.name}
              fallback={
                <p class="hint">
                  {t(
                    "Its tools cannot be read at the moment.",
                    "いまは道具を読めません。",
                  )}
                </p>
              }
            >
              {(group) => {
                const ids = () => group().tools.map(({ id }) => id);
                const isAll = () =>
                  ids().every((id) => props.marked.includes(id));
                return (
                  <div class="tools">
                    <p>
                      {group().name}
                      <button
                        type="button"
                        class="plain"
                        onClick={() => mark(ids(), !isAll())}
                      >
                        {isAll()
                          ? t("Mark none", "印をすべて外す")
                          : t("Mark all", "すべてに印を付ける")}
                      </button>
                    </p>
                    <ul>
                      <For each={group().tools} keyed={(tool) => tool.id}>
                        {(tool) => (
                          <Line
                            id={tool().id}
                            name={tool().name}
                            hint={
                              tool().reads_only === null && tool().claims_reads
                                ? t(
                                    "The service says it only reads",
                                    "サービスは「読むだけ」と言っています",
                                  )
                                : undefined
                            }
                          />
                        )}
                      </For>
                    </ul>
                  </div>
                );
              }}
            </For>
          </Part>
        )}
      </For>
      <Show when={lost().length}>
        <Part name={t("Not there at the moment", "いまはない道具")}>
          <ul class="tools">
            <For each={lost()}>
              {(id) => (
                <Line id={id} name={toolWords(props.from.accounts, id)} />
              )}
            </For>
          </ul>
        </Part>
      </Show>
    </>
  );
}

const Listed = (props: { from: ToShow; ids: string[]; name: string }) => (
  <Show when={props.ids.length}>
    <li>
      <strong>{props.name}</strong>
      <span>
        {props.ids
          .map((id) => toolWords(props.from.accounts, id))
          .join(t(", ", "、"))}
      </span>
    </li>
  </Show>
);

/** Gate takes the answer at the address of the page alone. */
const Elsewhere = (props: { to: string }) => (
  <Warn>
    {t(
      "Other AIs are let in and changed at ",
      "ほかの AI の設定は、こちらで開いたときだけ変えられます：",
    )}
    <a href={props.to}>{props.to}</a>
  </Warn>
);

function AiView(props: { ai: Ai; told: Ais }) {
  const [own, setOwn] = createSignal<string[]>();
  const [isOpen, setOpen] = createSignal(false);
  const marked = () => own() ?? props.ai.tools;
  const changed = () => change(props.ai.tools, marked());
  const isChanged = () => !!(changed().more.length || changed().less.length);
  const save = async (signal: AbortSignal) => {
    const tools = marked();
    const purpose = `/ais/change ${props.ai.id} ${tools.join(" ")}`;
    const answer = await signed(purpose, signal);
    const isDone = await send(
      "/ais/change",
      [
        ["ai", props.ai.id],
        ...tools.map((id): [string, string] => ["tool", id]),
        ...answer,
      ],
      t("Changed", "変えました"),
    );
    setOpen(false);
    if (isDone) setOwn(undefined);
  };
  const isThere = () => !props.ai.ended;
  return (
    <Detail
      kind={t("Other AI", "ほかの AI")}
      mark={isThere() ? "ok" : "off"}
      state={
        isThere()
          ? t("Let in", "使っている")
          : t("Let in no more", "もう使えない")
      }
      title={aiName(props.ai)}
      bar={
        isThere() && (
          <>
            <button
              type="button"
              class="go"
              disabled={!isChanged() || !!props.told.elsewhere}
              onClick={() => setOpen(true)}
            >
              {t("Show it these…", "この道具を見せる…")}
            </button>
            <Show when={isChanged()}>
              <button type="button" onClick={() => setOwn(undefined)}>
                {t("As before", "元に戻す")}
              </button>
            </Show>
            <button
              type="button"
              class="stop"
              onClick={() =>
                void send(
                  "/ais/end",
                  { ai: props.ai.id },
                  t("It is let in no more", "使えないようにしました"),
                )
              }
            >
              {t("End it", "使えなくする")}
            </button>
          </>
        )
      }
    >
      <Unseen of={props.ai.unseen} />
      <Facts
        of={[
          [
            t("Calls itself", "名乗った名前"),
            props.ai.calls_itself ?? t("Nothing", "なし"),
          ],
          [t("Gets its answers at", "返事の届く先"), redirect(props.ai)],
          [t("Let in", "許した日"), time(props.ai.let_in)],
          [t("Ended", "終わった日"), props.ai.ended && time(props.ai.ended)],
          [
            t("Lasts until", "期限"),
            isThere() &&
              t(
                `${time(props.ai.until)}, and longer each time it comes`,
                `${time(props.ai.until)}。使うたびに延びます`,
              ),
          ],
          [
            t("In a rule", "決めごとでは"),
            <code>{`who = "${props.ai.id}"`}</code>,
          ],
        ]}
      />
      <Show when={isThere()}>
        <Show when={props.told.elsewhere}>
          {(site) => <Elsewhere to={`${site()}/ais/${props.ai.id}`} />}
        </Show>
        <Tools
          from={props.told}
          shown={props.ai.tools}
          marked={marked()}
          set={setOwn}
        />
      </Show>
      <Confirm
        open={isOpen()}
        close={() => setOpen(false)}
        title={t("Change what it is shown", "見せる道具を変える")}
        passkey={props.told.passkey}
        go={t("Change", "変える")}
        act={save}
      >
        <ul class="made">
          <Listed
            from={props.told}
            ids={changed().more}
            name={t("Shown from now on", "新しく見せる")}
          />
          <Listed
            from={props.told}
            ids={changed().less}
            name={t("Shown no more", "見せるのをやめる")}
          />
        </ul>
        <Show when={changed().less.length}>
          <p>
            {t(
              "What it asked for with these and still waits is taken back.",
              "やめる道具で頼まれていて、まだ待っているものは取り消します。",
            )}
          </p>
        </Show>
      </Confirm>
    </Detail>
  );
}

function Address(props: { address: string }) {
  const copy = () =>
    navigator.clipboard.writeText(props.address).then(
      () => notify(t("Copied", "写しました")),
      () =>
        notify(
          t(
            "The browser did not let it be copied.",
            "ブラウザーが写させてくれませんでした。",
          ),
          true,
        ),
    );
  return (
    <div class="address-box">
      <p>
        {t(
          "To let one in, give it this address as an MCP server. It then asks you here.",
          "つなぐには、このアドレスをその AI の MCP サーバーに設定します。すると、ここであなたに聞きます。",
        )}
      </p>
      <p>
        <code>{props.address}</code>
        <button type="button" onClick={() => void copy()}>
          {t("Copy", "写す")}
        </button>
      </p>
    </div>
  );
}

export function AisPage() {
  const reading = createReading<Ais>({ path: () => "/api/ais" });
  const there = () => reading.told()?.ais.filter((ai) => !ai.ended) ?? [];
  const ended = () => reading.told()?.ais.filter((ai) => ai.ended) ?? [];
  const open = createOpen(
    () => "ais",
    () => reading.told() && [...there(), ...ended()].map(({ id }) => id),
  );
  const ai = () => reading.told()?.ais.find(({ id }) => id === open());
  const Line = (props: { ai: Ai }) => (
    <Row
      to={`/ais/${props.ai.id}`}
      on={open() === props.ai.id}
      mark={props.ai.ended ? "off" : "ok"}
      quiet={!!props.ai.ended}
      title={aiName(props.ai)}
      line={
        props.ai.ended
          ? props.ai.id
          : t(
              `${props.ai.tools.length} tools · ${props.ai.id}`,
              `道具 ${props.ai.tools.length}個 · ${props.ai.id}`,
            )
      }
      at={time(props.ai.ended ?? props.ai.let_in)}
    />
  );
  return (
    <Split
      title={t("Other AIs", "ほかの AI")}
      to="/ais"
      isOpen={!!one()}
      list={
        <Told from={reading}>
          {(told) => (
            <Show
              when={told().has_gate}
              fallback={
                <Empty>
                  <p>
                    {t(
                      "Another AI can be let in once an account is connected.",
                      "先にサービスをつなぐと、ほかの AI にも使わせられます。",
                    )}
                  </p>
                  <a class="link" href="/accounts">
                    {t("Connect an account", "サービスをつなぐ")}
                  </a>
                </Empty>
              }
            >
              <Address address={told().address} />
              <Show when={there().length}>
                <Group name={t("Let in", "使っている")} count={there().length}>
                  <For each={there()} keyed={(ai) => ai.id}>
                    {(ai) => <Line ai={ai()} />}
                  </For>
                </Group>
              </Show>
              <Show when={ended().length}>
                <Group
                  name={t("Let in no more", "もう使えない")}
                  count={ended().length}
                >
                  <For each={ended()} keyed={(ai) => ai.id}>
                    {(ai) => <Line ai={ai()} />}
                  </For>
                </Group>
              </Show>
            </Show>
          )}
        </Told>
      }
    >
      <Show
        when={ai()?.id}
        keyed
        fallback={
          <Show when={reading.told()}>
            <Empty>
              {one()
                ? t("This AI is not there.", "この AI はありません。")
                : t("No other AI is let in.", "つないでいる AI はありません。")}
            </Empty>
          </Show>
        }
      >
        <Show when={ai()}>
          {(ai) => <AiView ai={ai()} told={reading.told() as Ais} />}
        </Show>
      </Show>
    </Split>
  );
}

// ---- One that asks to be let in

const asked = () => new URLSearchParams(location.search).get("id") ?? "";

/** An AI led the browser here. That the person is logged in proves no wish of
 * theirs, so nothing is marked and nothing of the page stands around it. */
export function AskPage() {
  const reading = createReading<Asked>({
    path: () => `/api/ask?id=${encodeURIComponent(asked())}`,
  });
  return (
    <main class="alone">
      <div class="sheet broad">
        <Show
          when={reading.refusal()?.status !== 404}
          fallback={
            <>
              <h1>{t("This question is over", "この質問は終わりました")}</h1>
              <p>
                {t(
                  "It was answered, or it waited too long. Have the AI ask again.",
                  "答えたあとか、時間が切れたあとです。必要なら、その AI からもう一度つないでください。",
                )}
              </p>
              <a class="link" href="/ais">
                {t("Other AIs", "ほかの AI")}
              </a>
            </>
          }
        >
          <Told from={reading}>{(told) => <AskView told={told()} />}</Told>
        </Show>
      </div>
    </main>
  );
}

function AskView(props: { told: Asked }) {
  const [marked, setMarked] = createSignal<string[]>([]);
  const [isOpen, setOpen] = createSignal(false);
  const [isBusy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal("");
  const asks = () => props.told.asks;
  /** The browser goes back to the AI with the answer. */
  const answer = async (path: string, fields: [string, string][]) => {
    const { go } = await submit<{ go: string }>(path, [
      ["asks", asks().id],
      ...fields,
    ]);
    if (/^https?:\/\//.test(go)) location.assign(go);
  };
  const letIn = async (signal: AbortSignal) => {
    const tools = marked();
    const purpose = `/ais/let-in ${asks().id} ${tools.join(" ")}`;
    const by = await signed(purpose, signal);
    try {
      await answer("/ais/let-in", [
        ...tools.map((id): [string, string] => ["tool", id]),
        ...by,
      ]);
    } catch (error) {
      throw new Error(why(error));
    }
  };
  const refuse = async () => {
    setBusy(true);
    setFailed("");
    try {
      await answer("/ais/refuse", []);
    } catch (error) {
      setFailed(why(error));
    }
    setBusy(false);
  };
  return (
    <>
      <p class="crumb">
        <span class="state off">
          <Icon name="ais" />
          {t(
            "Another AI asks to be let in",
            "ほかの AI が、つなぎたいと言っています",
          )}
        </span>
      </p>
      <h1>
        {asks().calls_itself
          ? t(
              `It calls itself “${asks().calls_itself}”`,
              `「${asks().calls_itself}」と名乗っています`,
            )
          : t("It gives no name", "名乗っていません")}
      </h1>
      <Warn>
        {t(
          "Anybody can give this name. Go on only if you have just told an AI of yours to connect here.",
          "名前は相手が付けたもので、本物かはわかりません。いま自分でつなごうとしたのでなければ、断ってください。",
        )}
      </Warn>
      <Unseen of={asks().unseen} />
      <Facts
        of={[
          [t("Whoever is let in is at", "返事の届く先"), redirect(asks())],
          [
            t("Open until", "答えられる時間"),
            t(time(asks().until), `${time(asks().until)} まで`),
          ],
        ]}
      />
      <Show
        when={!props.told.elsewhere}
        fallback={
          <Elsewhere
            to={`${props.told.elsewhere}/ais/ask?id=${encodeURIComponent(asks().id)}`}
          />
        }
      >
        <Tools from={props.told} shown={[]} marked={marked()} set={setMarked} />
      </Show>
      <Show when={failed()}>
        <p class="bad" role="alert">
          {failed()}
        </p>
      </Show>
      <div class="modal-bar">
        <button
          type="button"
          class="go"
          disabled={isBusy()}
          onClick={() => setOpen(true)}
        >
          <Icon name="key" />
          {marked().length
            ? t("Show it these…", "印を付けた道具を見せる…")
            : t("Let it in without tools…", "道具を見せずにつなぐ…")}
        </button>
        <button type="button" disabled={isBusy()} onClick={() => void refuse()}>
          {t("Refuse", "断る")}
        </button>
      </div>
      <Confirm
        open={isOpen()}
        close={() => setOpen(false)}
        title={t("Let it in", "この AI をつなぐ")}
        passkey={props.told.passkey}
        go={t("Let it in", "つなぐ")}
        hint={t(
          "You are then led back to it.",
          "そのあと、その AI に戻ります。",
        )}
        act={letIn}
      >
        <Show
          when={marked().length}
          fallback={
            <p>
              {t(
                "It is shown no tool yet. You can mark some later.",
                "道具はまだ見せません。あとから印を付けられます。",
              )}
            </p>
          }
        >
          <ul class="made">
            <Listed from={props.told} ids={marked()} name={aiName(asks())} />
          </ul>
        </Show>
      </Confirm>
    </>
  );
}

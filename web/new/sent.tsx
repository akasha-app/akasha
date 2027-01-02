import { For, Show } from "solid-js";
import { byDay, t, time } from "../src/language.ts";
import {
  type Call,
  callState,
  callTitle,
  type LedgerEntry,
  ledgerWords,
} from "../src/records.ts";
import { clock, createReading } from "../src/server.ts";
import { isSuspect, Suspect } from "./caution.tsx";
import { Facts, Filter, Group, Index, More, Row, Single } from "./index.tsx";
import { BACK, createLimit } from "./list.ts";
import { ledger } from "./places.ts";
import { Prose } from "./prose.tsx";
import { go, one } from "./route.ts";
import { callResult, callSteps, type Step } from "./steps.ts";
import { OfTask } from "./tasks.tsx";
import { Empty, Fold, Ref, Said, signOf, Told, Warn } from "./ui.tsx";

interface Ledger {
  gate: boolean;
  entries: LedgerEntry[];
  more: boolean;
}

const Ways = (props: { at: string }) => (
  <Filter
    label={t("What to see", "見るもの")}
    value={props.at}
    set={(to) => go(`/${to}`)}
    options={[
      ["sent", t("Sent", "送ったもの")],
      ["ledger", ledger.name],
    ]}
  />
);

const Nothing = (props: { gate: boolean }) => (
  <Empty>
    {props.gate
      ? t("Nothing left through Gate yet.", "まだ何も送っていません。")
      : t(
          "Gate is not set up, so nothing leaves.",
          "Gate の設定がないので、何も送りません。",
        )}
  </Empty>
);

const LedgerLines = (props: { of: LedgerEntry[] }) => (
  <ol class="log">
    <For each={props.of}>
      {(entry) => (
        <li>
          <time>{time(entry.at)}</time>
          <span>{ledgerWords(entry)}</span>
          <div class="as-typed">{entry.words}</div>
        </li>
      )}
    </For>
  </ol>
);

/** What became of it, a line a step. */
const Steps = (props: { of: Step[] }) => (
  <ol class="steps">
    <For each={props.of} keyed={false}>
      {(step) => (
        <li>
          <p class="under">
            <span>{step().words}</span>
            <Show when={step().at}>{(at) => <time>{time(at())}</time>}</Show>
          </p>
          <Show when={step().before}>
            {(before) => (
              <Fold name={t("The text before that", "直す前の文")}>
                <Prose text={before()} keepsLines />
              </Fold>
            )}
          </Show>
        </li>
      )}
    </For>
  </ol>
);

function CallView(props: { id: string; call?: Call }) {
  const { limit, raise } = createLimit(() => props.id);
  const reading = createReading<Ledger>({
    path: () =>
      `/api/ledger?call=${encodeURIComponent(props.id)}&limit=${limit()}`,
  });
  const Raw = () => (
    <>
      <LedgerLines of={reading.told()?.entries ?? []} />
      <More when={!!reading.told()?.more} more={raise} />
    </>
  );
  return (
    <Show
      when={props.call}
      fallback={
        <Single
          kind={t(`Action ${props.id}`, `送信 ${props.id}`)}
          sign="sent"
          mark="off"
          state=""
          title={t("An earlier action", "前に送ったもの")}
          record=""
        >
          <Told from={reading}>
            {(told) => (
              <Show when={told().entries.length} fallback={<Lost />}>
                <Raw />
              </Show>
            )}
          </Told>
        </Single>
      }
    >
      {(call) => (
        <Single
          kind={t("Sent", "送信")}
          sign={signOf(call().service)}
          mark={callState(call())[0]}
          state={callResult(call())}
          title={callTitle(call())}
          under={
            <>
              <span>{call().account}</span>
              <time>{time(call().at)}</time>
            </>
          }
          record={
            <Fold name={t("Full record", "くわしい記録")}>
              <Facts
                of={[
                  [t("Number", "番号"), call().call],
                  [t("Tool", "道具"), <code>{call().tool}</code>],
                  [t("Asked for by", "頼んだ AI"), call().ai],
                  [
                    t("Rule", "決めごと"),
                    call().decided?.rule && <code>{call().decided?.rule}</code>,
                  ],
                ]}
              />
              <Raw />
            </Fold>
          }
        >
          <Show when={call().state === "unknown"}>
            <Warn bad>
              {t(
                `See at ${call().account} whether it was done.`,
                `できているか、${call().account} で確かめてください。`,
              )}
            </Warn>
          </Show>
          <Show
            when={call().text}
            fallback={
              <Show when={call().summary}>
                {(summary) => <Said>{summary()}</Said>}
              </Show>
            }
          >
            {(text) => (
              <div class="text">
                <Prose text={text()} keepsLines />
              </div>
            )}
          </Show>
          <Steps of={callSteps(call(), reading.told()?.entries ?? [])} />
          <Show when={call().task}>
            {(task) => (
              <p class="refs">
                <OfTask task={task()} />
              </p>
            )}
          </Show>
        </Single>
      )}
    </Show>
  );
}

const Lost = () => (
  <p class="hint">{t("Nothing here.", "ここには何もありません。")}</p>
);

export function SentPage() {
  const { limit, raise } = createLimit(() => "sent");
  const reading = createReading<{
    gate: boolean;
    calls: Call[];
    more: boolean;
  }>({ path: () => `/api/sent?limit=${limit()}` });
  const calls = () => reading.told()?.calls ?? [];
  const listed = (all = calls()) => all.find(({ call }) => call === one());
  // What leads here from elsewhere can be older than what the list begins with.
  const earlier = createReading<{ calls: Call[] }>({
    path: () =>
      reading.told()?.more && !listed() ? `/api/sent?limit=${BACK}` : undefined,
  });
  /** Whether all that can hold it was read. */
  const isSought = () =>
    !!listed() || reading.told()?.more === false || !!earlier.told();
  return (
    <Index
      title={t("Sent", "送ったもの")}
      sign="sent"
      to="/sent"
      isOpen={!!one()}
      tools={<Ways at="sent" />}
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <For
                each={byDay(calls(), (call) => call.created, clock())}
                keyed={(day) => day.name}
                fallback={<Nothing gate={told().gate} />}
              >
                {(day) => (
                  <Group name={day().name}>
                    <For each={day().of} keyed={(call) => call.call}>
                      {(call) => (
                        <Row
                          to={`/sent/${call().call}`}
                          mark={callState(call())[0]}
                          title={callTitle(call())}
                          beside={<Suspect when={isSuspect(call().text)} />}
                          line={[callState(call())[1], call().summary]
                            .filter(Boolean)
                            .join(" · ")}
                          at={time(call().created)}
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
      <Show when={one()} keyed>
        {(id) => (
          <Show
            when={isSought()}
            fallback={
              <Told from={reading.told() ? earlier : reading}>
                {() => <Empty>{t("Reading…", "読んでいます…")}</Empty>}
              </Told>
            }
          >
            <CallView
              id={id}
              call={listed() ?? listed(earlier.told()?.calls)}
            />
          </Show>
        )}
      </Show>
    </Index>
  );
}

export function LedgerPage() {
  const { limit, raise } = createLimit(() => "ledger");
  const reading = createReading<Ledger>({
    path: () => `/api/ledger?limit=${limit()}`,
  });
  return (
    <Index
      title={ledger.name}
      sign={ledger.icon}
      to={ledger.to}
      isOpen={false}
      tools={<Ways at="ledger" />}
      list={
        <Told from={reading}>
          {(told) => (
            <Show
              when={told().entries.length}
              fallback={<Nothing gate={told().gate} />}
            >
              <ol class="log">
                <For each={told().entries}>
                  {(entry) => (
                    <li>
                      <time>{time(entry.at)}</time>
                      <span>{ledgerWords(entry)}</span>
                      <div>
                        <Show when={entry.call}>
                          {(call) => <Ref kind="sent" of={call()} />}
                        </Show>
                        <p class="as-typed">{entry.words}</p>
                      </div>
                    </li>
                  )}
                </For>
              </ol>
              <More when={told().more} more={raise} />
            </Show>
          )}
        </Told>
      }
    />
  );
}

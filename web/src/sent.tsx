import { For, Show } from "solid-js";
import { byDay, t, time } from "./language.ts";
import { BACK, createLimit, createOpen } from "./list.ts";
import {
  type Call,
  callState,
  callTitle,
  decidedWords,
  type LedgerEntry,
  ledgerWords,
} from "./records.ts";
import { go, one } from "./route.ts";
import { clock, createReading } from "./server.ts";
import {
  Detail,
  Empty,
  Facts,
  Filter,
  Group,
  More,
  Part,
  Ref,
  Row,
  Split,
  Told,
} from "./ui.tsx";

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
      ["ledger", t("What Gate did", "Gate の記録")],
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

function CallView(props: { id: string; call?: Call }) {
  const { limit, raise } = createLimit(() => props.id);
  const reading = createReading<Ledger>({
    path: () =>
      `/api/ledger?call=${encodeURIComponent(props.id)}&limit=${limit()}`,
  });
  const state = () =>
    props.call ? callState(props.call) : (["off", ""] as const);
  return (
    <Detail
      kind={t(`Action ${props.id}`, `送信 ${props.id}`)}
      mark={state()[0]}
      state={state()[1]}
      title={
        props.call
          ? callTitle(props.call)
          : t("An earlier action", "前に送ったもの")
      }
    >
      <Show when={props.call}>
        {(call) => (
          <>
            <Show when={call().text ?? call().summary}>
              {(text) => <div class="text as-typed">{text()}</div>}
            </Show>
            <Facts
              of={[
                [t("Decided by", "決めたもの"), decidedWords(call().decided)],
                [
                  t("Where", "場所"),
                  [call().account, ...call().targets].join(" · "),
                ],
                [t("Tool", "道具"), <code>{call().tool}</code>],
                [t("Asked for by", "頼んだ AI"), call().ai],
                [t("Asked for at", "頼まれた時刻"), time(call().created)],
                [t("Last changed", "変わった時刻"), time(call().at)],
                [
                  t("For", "つながり"),
                  call().task && (
                    <Ref kind="tasks" of={call().task as number} />
                  ),
                ],
              ]}
            />
          </>
        )}
      </Show>
      <Part name={t("What Gate did", "Gate の記録")}>
        <Show
          when={reading.told()?.entries.length}
          fallback={
            <p class="hint">
              {reading.told()
                ? t("Nothing here.", "ここには何もありません。")
                : t("Reading…", "読んでいます…")}
            </p>
          }
        >
          <LedgerLines of={reading.told()?.entries ?? []} />
        </Show>
        <More when={!!reading.told()?.more} more={raise} />
      </Part>
    </Detail>
  );
}

export function SentPage() {
  const { limit, raise } = createLimit(() => "sent");
  const reading = createReading<{
    gate: boolean;
    calls: Call[];
    more: boolean;
  }>({ path: () => `/api/sent?limit=${limit()}` });
  const calls = () => reading.told()?.calls ?? [];
  const open = createOpen(
    () => "sent",
    () => calls().map((call) => call.call),
  );
  const listed = (all = calls()) => all.find(({ call }) => call === open());
  // What leads here from elsewhere can be older than what the list begins with.
  const earlier = createReading<{ calls: Call[] }>({
    path: () =>
      reading.told()?.more && !listed() ? `/api/sent?limit=${BACK}` : undefined,
  });
  return (
    <Split
      title={t("Sent", "送ったもの")}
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
                    <For each={day().of}>
                      {(call) => (
                        <Row
                          to={`/sent/${call.call}`}
                          on={open() === call.call}
                          mark={callState(call)[0]}
                          title={callTitle(call)}
                          line={[callState(call)[1], call.summary]
                            .filter(Boolean)
                            .join(" · ")}
                          at={time(call.created)}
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
        {(id) => (
          <CallView id={id} call={listed() ?? listed(earlier.told()?.calls)} />
        )}
      </Show>
    </Split>
  );
}

export function LedgerPage() {
  const { limit, raise } = createLimit(() => "ledger");
  const reading = createReading<Ledger>({
    path: () => `/api/ledger?limit=${limit()}`,
  });
  return (
    <div class="detail-scroll">
      <article>
        <div class="list-head">
          <h1>{t("What Gate did", "Gate の記録")}</h1>
          <Ways at="ledger" />
        </div>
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
      </article>
    </div>
  );
}

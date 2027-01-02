import { For, Show } from "solid-js";
import { byDay, t, time } from "./language.ts";
import { createLimit, createOpen } from "./list.ts";
import {
  askedStates,
  checkWords,
  happened,
  type Item,
  itemChoices,
  itemLine,
  itemPlace,
  itemState,
  itemTitle,
  judgeWords,
  type OneItem,
  remarkWords,
} from "./records.ts";
import { asked, one, show } from "./route.ts";
import { clock, createReading, send } from "./server.ts";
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
  Told,
} from "./ui.tsx";

const ItemView = (props: { of: OneItem }) => {
  const act = (what: "now" | "needless" | "missed", done: string) =>
    send("/inbox", { do: what, item: String(props.of.n) }, done);
  const noted = () =>
    t(
      "Noted for the next time something arrives",
      "覚えました。次からの選り分けに使います",
    );
  return (
    <Detail
      kind={t(`Arrived ${props.of.n}`, `届いたもの ${props.of.n}`)}
      mark={itemState(props.of)[0]}
      state={itemState(props.of)[1]}
      title={itemTitle(props.of)}
      bar={
        <>
          <Show when={props.of.state !== "running"}>
            <button
              type="button"
              class="go"
              onClick={() =>
                act(
                  "now",
                  t(
                    "The secretary looks at it with the next run",
                    "次の実行で秘書が見ます",
                  ),
                )
              }
            >
              {t("Look at this now", "いま見てもらう")}
            </button>
          </Show>
          <button type="button" onClick={() => act("needless", noted())}>
            {t("This was not worth it", "要らなかった")}
          </button>
          <button type="button" onClick={() => act("missed", noted())}>
            {t("You should have woken up for this", "起こしてほしかった")}
          </button>
        </>
      }
    >
      <Show when={props.of.text}>
        <div class="text">
          <Prose text={props.of.text} html={props.of.html} />
        </div>
      </Show>
      <Show when={props.of.material}>
        <Part name={t("Quoted or attached", "引用や添付")}>
          <blockquote class="as-typed">{props.of.material}</blockquote>
        </Part>
      </Show>
      <Part name={t("How it was sorted", "選り分け")}>
        <Facts
          of={[
            [t("Decided by", "決めたもの"), judgeWords(props.of)],
            [t("Why", "理由"), props.of.why],
            [t("Check for deception", "だます文の確認"), checkWords(props.of)],
            [
              t("You said", "あなたの言葉"),
              props.of.said && remarkWords(props.of.said),
            ],
          ]}
        />
      </Part>
      <Part name={t("Where it came from", "届いたところ")}>
        <Facts
          of={[
            [t("Service", "サービス"), props.of.service ?? props.of.source],
            [t("Place", "場所"), itemPlace(props.of)],
            [t("By", "だれが"), props.of.who],
            [t("What happened", "できごと"), happened(props.of)],
            [t("At", "時刻"), time(props.of.at)],
            [
              t("There", "元の場所"),
              props.of.link && <Out link={props.of.link} />,
            ],
            [
              t("Led to", "つながり"),
              (props.of.run || props.of.task) && (
                <span class="refs">
                  <Show when={props.of.run}>
                    {(run) => <Ref kind="journal" of={run()} />}
                  </Show>
                  <Show when={props.of.task}>
                    {(task) => <Ref kind="tasks" of={task()} />}
                  </Show>
                </span>
              ),
            ],
          ]}
        />
      </Part>
      <Fold name={t("As it was recorded", "届いたままの記録")}>
        <pre>{props.of.record}</pre>
      </Fold>
    </Detail>
  );
};

const OneItemView = (props: { id: string }) => {
  const reading = createReading<OneItem>({
    path: () => `/api/inbox/${props.id}`,
  });
  return <Told from={reading}>{(of) => <ItemView of={of()} />}</Told>;
};

export function InboxPage() {
  const states = () => askedStates(asked("state"));
  const asks = (states: string) => states && `?state=${states}`;
  const { limit, raise } = createLimit(states);
  const reading = createReading<{ items: Item[]; more: boolean }>({
    path: () => `/api/inbox?state=${states()}&limit=${limit()}`,
  });
  const items = () => reading.told()?.items ?? [];
  const open = createOpen(states, () =>
    reading.isCurrent() ? items().map((item) => item.n) : undefined,
  );
  return (
    <Split
      title={t("Inbox", "届いたもの")}
      to={`/inbox${asks(states())}`}
      isOpen={!!one()}
      tools={
        <Filter
          label={t("What to see", "見るもの")}
          value={states()}
          set={(states) => show(asks(states))}
          options={itemChoices(states())}
        />
      }
      list={
        <Told from={reading}>
          {(told) => (
            <>
              <For
                each={byDay(items(), (item) => item.at, clock())}
                keyed={(day) => day.name}
                fallback={
                  <Empty>
                    {t("Nothing here.", "ここには何もありません。")}
                  </Empty>
                }
              >
                {(day) => (
                  <Group name={day().name}>
                    <For each={day().of}>
                      {(item) => (
                        <Row
                          to={`/inbox/${item.n}${asks(states())}`}
                          on={open() === String(item.n)}
                          quiet={item.state === "skipped"}
                          mark={itemState(item)[0]}
                          title={itemTitle(item)}
                          line={itemLine(item)}
                          at={time(item.at)}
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
        {(id) => <OneItemView id={id} />}
      </Show>
    </Split>
  );
}

import { For, Show } from "solid-js";
import { byDay, t, time } from "../src/language.ts";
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
  type OneTask,
  remarkWords,
} from "../src/records.ts";
import { clock, createReading, send } from "../src/server.ts";
import { isSuspect, Suspect } from "./caution.tsx";
import {
  Facts,
  Filter,
  Group,
  Index,
  More,
  Part,
  Row,
  Single,
} from "./index.tsx";
import { createLimit } from "./list.ts";
import { Prose } from "./prose.tsx";
import { asked, one, show } from "./route.ts";
import { headOf, isPlanted, isSaid } from "./things.ts";
import { Empty, Fold, Out, Ref, signOf, Told, Warn } from "./ui.tsx";

/** The way to the task something led to, by its name. */
const OfTask = (props: { task: number }) => {
  const reading = createReading<OneTask>({
    path: () => `/api/tasks/${props.task}`,
  });
  return <Ref kind="tasks" of={props.task} name={reading.told()?.task.title} />;
};

const ItemView = (props: { of: OneItem }) => {
  const act = (what: "now" | "needless" | "missed", done: string) =>
    void send("/inbox", { do: what, item: String(props.of.n) }, done);
  /** One warning is enough above a text that raises a doubt by itself. */
  const isAlone = () => isPlanted(props.of) && !isSuspect(props.of.text);
  const noted = () =>
    t(
      "Noted for the next time something arrives",
      "覚えました。次からの選り分けに使います",
    );
  return (
    <Single
      kind={t(`Arrived ${props.of.n}`, `届いたもの ${props.of.n}`)}
      sign={signOf(props.of.service)}
      mark={itemState(props.of)[0]}
      state={itemState(props.of)[1]}
      title={headOf(props.of)}
      under={
        <>
          <span>{itemPlace(props.of)}</span>
          <Show when={!isSaid(props.of) && props.of.who}>
            {(who) => <span>{who()}</span>}
          </Show>
          <time>{time(props.of.at)}</time>
        </>
      }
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
      record={
        <Fold name={t("Full record", "くわしい記録")}>
          <Facts
            of={[
              [t("Service", "サービス"), props.of.service ?? props.of.source],
              [t("What happened", "できごと"), happened(props.of)],
            ]}
          />
          <pre>{props.of.record}</pre>
        </Fold>
      }
    >
      <Show when={isAlone()}>
        <Warn bad>{checkWords(props.of)}</Warn>
      </Show>
      <Show when={props.of.text}>
        {(text) => (
          <div class="text">
            <Prose text={text()} html={props.of.html} keepsLines />
          </div>
        )}
      </Show>
      <Show when={props.of.cut}>
        <p class="hint">
          {t("Only its beginning came.", "届いたのは冒頭だけです。")}
        </p>
      </Show>
      <Show when={props.of.material}>
        {(material) => (
          <Part name={t("Quoted or attached", "引用や添付")}>
            <blockquote>
              <Prose text={material()} keepsLines />
            </blockquote>
          </Part>
        )}
      </Show>
      <Facts
        of={[
          [t("Sorted by", "選り分けた人"), judgeWords(props.of)],
          [t("Why so", "選り分けた理由"), props.of.why],
          [
            t("Check for deception", "だます文の確認"),
            !isAlone() && checkWords(props.of),
          ],
          [
            t("You said", "あなたの言葉"),
            props.of.said && remarkWords(props.of.said),
          ],
          [
            t("Led to", "つながり"),
            (props.of.run || props.of.task) && (
              <span class="refs">
                <Show when={props.of.task}>
                  {(task) => <OfTask task={task()} />}
                </Show>
                <Show when={props.of.run}>
                  {(run) => <Ref kind="journal" of={run()} />}
                </Show>
              </span>
            ),
          ],
          [
            t("There", "元の場所"),
            props.of.link && <Out link={props.of.link} />,
          ],
        ]}
      />
    </Single>
  );
};

const OneItemView = (props: { id: string }) => {
  const reading = createReading<OneItem>({
    path: () => `/api/inbox/${encodeURIComponent(props.id)}`,
  });
  return <Told from={reading}>{(of) => <ItemView of={of()} />}</Told>;
};

export function InboxPage() {
  const states = () => askedStates(asked("state"));
  const asks = (states: string) => states && `?state=${states}`;
  const { limit, raise } = createLimit(states);
  const reading = createReading<{ items: Item[]; more: boolean }>({
    path: () =>
      one() ? undefined : `/api/inbox?state=${states()}&limit=${limit()}`,
  });
  const items = () => reading.told()?.items ?? [];
  return (
    <Index
      title={t("Arrived", "届いたもの")}
      sign="arrived"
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
                    <For each={day().of} keyed={(item) => item.n}>
                      {(item) => (
                        <Row
                          to={`/inbox/${item().n}${asks(states())}`}
                          quiet={item().state === "skipped"}
                          mark={itemState(item())[0]}
                          title={itemTitle(item())}
                          beside={
                            <Suspect
                              when={isPlanted(item()) || isSuspect(item().text)}
                            />
                          }
                          line={itemLine(item())}
                          at={time(item().at)}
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
        {(id) => <OneItemView id={id} />}
      </Show>
    </Index>
  );
}

import { For, Match, Show, Switch } from "solid-js";
import { type Account, type Accounts, standing } from "../src/accounts.ts";
import { t } from "../src/language.ts";
import { failure, offerLine, serviceName } from "../src/offers.ts";
import { createReading } from "../src/server.ts";
import { AccountView } from "./account.tsx";
import { Connect, SetUp } from "./connect.tsx";
import { Group, Index, Row } from "./index.tsx";
import { one } from "./route.ts";
import { inSettings } from "./sections.tsx";
import { Empty, Told } from "./ui.tsx";
import { Problems } from "./unable.tsx";

/** What Gate or a service led back with. It stands in the address. */
function cameBack() {
  one();
  return new URLSearchParams(location.search);
}

export function AccountsPage() {
  const reading = createReading<Accounts>({ path: () => "/api/accounts" });
  const accounts = () => reading.told()?.accounts ?? [];
  /** Those that do nothing until the person puts them right. */
  const broken = () =>
    accounts().filter((one) => ["you", "bad"].includes(standing(one).mark));
  const working = () => accounts().filter((one) => !broken().includes(one));
  const connected = () =>
    one() === "connect" ? cameBack().get("connected") : undefined;
  const open = () => {
    if (one() === "again") return broken()[0]?.id ?? accounts()[0]?.id;
    return connected() ?? one();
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
      mark={standing(props.account).mark}
      title={props.account.name}
      line={`${serviceName(props.account.service)} · ${standing(props.account).words}`}
      at=""
    />
  );
  return (
    <Index
      sign="services"
      title={t("Accounts", "サービス")}
      within={inSettings}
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
                        <li class="row">
                          <a href={`/accounts/new-${one().service}`} data-step>
                            <span class="row-title">
                              {serviceName(one().service)}
                            </span>
                            <span class="row-line">{offerLine(one())}</span>
                          </a>
                        </li>
                      )}
                    </For>
                  </Group>
                )}
              </Show>
              <Show when={told().has_gate}>
                <p class="hint">
                  <a class="goes" href="/ledger">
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
                  <a class="goes" href="/accounts/connect">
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
                <Show
                  when={!one() || one() === "connect" || one() === "again"}
                  fallback={
                    <p>{t("This is not there.", "これはありません。")}</p>
                  }
                >
                  <a class="goes" href="/accounts">
                    {t("Choose a service to connect", "つなぐサービスを選ぶ")}
                  </a>
                </Show>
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
                    "Where this lasts, the report says what is wrong.",
                    "長くかかるときは、「報告」に理由が出ます。",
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
    </Index>
  );
}

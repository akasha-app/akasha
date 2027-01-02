import { createSignal, For, Show } from "solid-js";
import type { Accounts } from "../src/accounts.ts";
import { Confirm } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import {
  addressFlaw,
  nameFlaw,
  notes,
  type Offer,
  offerLine,
  serviceName,
  steps,
  suggested,
  toConnect,
  type Way,
  wayName,
} from "../src/offers.ts";
import { signed } from "../src/passkey.ts";
import { leave, send } from "../src/server.ts";
import { Elsewhere, Steps } from "./elsewhere.tsx";
import { Filter, Part, Single } from "./index.tsx";
import { Check, Fold, Words } from "./ui.tsx";

/** What the person fills in before they are led to the service. */
export function Connect(props: { offer: Offer; told: Accounts }) {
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
      <Single
        sign="services"
        kind={t("Connect", "つなぐ")}
        mark="off"
        state={offerLine(props.offer)}
        title={serviceName(service)}
        record={undefined}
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
                {t("I registered a client there", "登録したクライアントを使う")}{" "}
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
      </Single>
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
export function SetUp(props: { told: Accounts }) {
  const [isOpen, setOpen] = createSignal(false);
  const setUp = async (signal: AbortSignal) => {
    const answer = await signed("/accounts/set-up ", signal);
    await send("/accounts/set-up", answer, t("Gate starts", "Gate を始めます"));
    setOpen(false);
  };
  return (
    <Single
      sign="services"
      kind={t("Accounts", "サービス")}
      mark="off"
      state={t("Not set up", "まだ使っていない")}
      title={t("Set up Gate first", "はじめに Gate を用意する")}
      record={undefined}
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
    </Single>
  );
}

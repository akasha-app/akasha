import { t } from "./language.ts";

/** One way to connect a service, as Gate tells it. */
export interface Way {
  how: "sign-in" | "keys";
  /** What has to be typed for Gate. */
  fields: string[];
  needs_person: boolean;
  needs_address: boolean;
}

export interface Offer {
  service: string;
  ways: Way[];
  /** What an app is made from where the keys are those of one. */
  app_definition: string | null;
}

/** A step, and where it is done. */
export interface Step {
  words: string;
  link?: { to: string; name: string };
}

/** The address a service leads back to. */
export const backTo = (site: string) => `${site}/accounts/connect`;

/** The kind of service the person says the address of. */
const ANY = "mcp";

const names: Record<string, () => string> = {
  slack: () => "Slack",
  github: () => "GitHub",
  gmail: () => "Gmail",
  google_calendar: () => t("Google Calendar", "Google カレンダー"),
  linear: () => "Linear",
  clickup: () => "ClickUp",
  slite: () => "Slite",
  [ANY]: () => t("Any other, by its MCP server", "そのほか（MCP サーバー）"),
};
export const serviceName = (service: string) => names[service]?.() ?? service;

const arrives: Record<string, () => string> = {
  slack: () =>
    t("Messages of its channels arrive", "チャンネルのメッセージが届きます"),
  github: () => t("Notifications arrive", "通知が届きます"),
  gmail: () =>
    t("The beginning of new mail arrives", "新しいメールの書き出しが届きます"),
  google_calendar: () =>
    t(
      "What changes in the next seven days arrives",
      "7日先までの予定の変更が届きます",
    ),
  linear: () => t("Notifications arrive", "通知が届きます"),
};
const silent = () =>
  t("It can be used. Nothing arrives", "使えます。届くものはありません");

/** What the person gets with it, in a line. */
export function offerLine({ service }: Pick<Offer, "service">): string {
  if (arrives[service]) return arrives[service]();
  return names[service] ? silent() : "";
}

const isOfGoogle = (service: string) =>
  service === "gmail" || service === "google_calendar";

export const wayName = (way: Way) =>
  way.how === "sign-in"
    ? t("Sign in there", "ログインしてつなぐ")
    : t("With a key of my own", "自分の鍵でつなぐ");

/** The app at Slack, filled in. Slack takes no more room than it needs. */
function appAtSlack(definition: string): string {
  let short = definition;
  try {
    short = JSON.stringify(JSON.parse(definition));
  } catch {
    // Slack then says what is wrong with it.
  }
  return `https://api.slack.com/apps?new_app=1&manifest_json=${encodeURIComponent(short)}`;
}

/** One client does for every service of Google, so the link asks for them all. */
const CLIENT_AT_GOOGLE =
  "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=web&isAgent=true";

const thenKeys = (): Step => ({
  words: t(
    "Go on here, and type it on the next page.",
    "この画面で「次へ」を押し、次の画面に貼ります。",
  ),
});
const allows = (name: string): Step => ({
  words: t(
    `${name} asks you to allow it, and leads you back.`,
    `${name} の画面で許可すると、ここに戻ります。`,
  ),
});

/** What the person does to go this way. `site` is where a service leads back to. */
export function steps(offer: Offer, way: Way, site: string): Step[] {
  const { service } = offer;
  const name = serviceName(service);
  const back = backTo(site);
  switch (`${service} ${way.how}`) {
    case "slack sign-in":
      return [
        {
          words: t(
            "Under Your App Configuration Tokens, generate a token for the workspace and copy the access token. It begins with `xoxe.` It is used once and not kept.",
            "「Your App Configuration Tokens」でワークスペースのトークンを作り、`xoxe.` で始まるアクセストークンを写します。使うのは1回だけで、残しません。",
          ),
          link: {
            to: "https://api.slack.com/apps",
            name: t("Apps at Slack", "Slack のアプリの画面"),
          },
        },
        thenKeys(),
        allows(name),
      ];
    case "slack keys":
      return [
        {
          words: t(
            "Make the app: choose the workspace, look through what is filled in, and choose Create. Where you have made it before, go on with that one.",
            "アプリを作ります。ワークスペースを選び、入っている内容を確かめて Create を押します。前に作ったものがあれば、それを使います。",
          ),
          link: {
            to: appAtSlack(offer.app_definition ?? ""),
            name: t("Make the app at Slack", "Slack でアプリを作る"),
          },
        },
        {
          words: t(
            "Choose Install to Workspace and allow it. Then copy the Bot User OAuth Token under OAuth & Permissions, which begins with `xoxb-`.",
            "Install to Workspace を押して許可し、「OAuth & Permissions」の Bot User OAuth Token（`xoxb-` で始まる）を写します。",
          ),
        },
        {
          words: t(
            "Under Basic Information, App-Level Tokens, generate one with the scope `connections:write` and copy it. It begins with `xapp-`.",
            "「Basic Information」の App-Level Tokens で、スコープ `connections:write` のトークン（`xapp-` で始まる）を作って写します。",
          ),
        },
        {
          words: t(
            "In Slack, open your profile and choose Copy member ID in its menu.",
            "Slack で自分のプロフィールを開き、メニューの「メンバー ID をコピー」を押します。",
          ),
        },
        thenKeys(),
      ];
    case "github sign-in":
      return [
        {
          words: t(
            `Under OAuth Apps, register a new app. Its Authorization callback URL is \`${back}\`; the rest is up to you, and Expire user access tokens can stay on.`,
            `「OAuth Apps」で新しいアプリを登録します。Authorization callback URL は \`${back}\` にします。ほかは自由で、「Expire user access tokens」は付けたままで構いません。`,
          ),
          link: {
            to: "https://github.com/settings/developers",
            name: t("Apps at GitHub", "GitHub のアプリの画面"),
          },
        },
        {
          words: t(
            "Generate a client secret there, and copy it and the Client ID.",
            "そこで client secret を作り、Client ID と一緒に写します。",
          ),
        },
        thenKeys(),
        allows(name),
      ];
    case "github keys":
      return [
        {
          words: t(
            "Generate a personal access token (classic) with the scopes `repo` and `project`, and give it an end date. GitHub shows its notifications to no other kind.",
            "スコープ `repo` と `project` の personal access token (classic) を、期限を付けて作ります。通知を読めるのはこの種類だけです。",
          ),
          link: {
            to: "https://github.com/settings/tokens",
            name: t("Tokens at GitHub", "GitHub のトークンの画面"),
          },
        },
        thenKeys(),
      ];
    case "linear keys":
      return [
        {
          words: t(
            "In the settings of your account at Linear, make a personal API key.",
            "Linear の自分の設定で、personal API key を作ります。",
          ),
        },
        thenKeys(),
      ];
    case "gmail sign-in":
    case "google_calendar sign-in":
      return [
        {
          words: t(
            "Make a client that only you can use: choose a new project, or one of your own. Where you have made it before, go on with that one.",
            "自分だけが使うクライアントを作ります。プロジェクトは新しいものでも、手持ちのものでも構いません。前に作ったものがあれば、それを使います。",
          ),
          link: {
            to: CLIENT_AT_GOOGLE,
            name: t("Make a client at Google", "Google でクライアントを作る"),
          },
        },
        {
          words: t(
            `Leave the type at Web application and have the client used for an AI agent. Under Authorized redirect URIs, add \`${back}\`.`,
            `種類は「ウェブ アプリケーション」のまま、AI エージェントで使うことにします。「承認済みのリダイレクト URI」に \`${back}\` を足します。`,
          ),
        },
        {
          words: t(
            "Agree to what Google asks, and copy the Client ID and the Client secret.",
            "Google の確認に同意し、クライアント ID とクライアント シークレットを写します。",
          ),
        },
        thenKeys(),
        allows("Google"),
      ];
    case `${ANY} sign-in`:
      return [
        {
          words: t(
            "Type the address of its MCP server below.",
            "下に、MCP サーバーのアドレスを入れます。",
          ),
        },
        {
          words: t(
            "The service asks you to allow Gate, and leads you back. One that asks nobody to sign in is connected at once.",
            "サービスの画面で許可すると、ここに戻ります。ログインのいらないサービスは、すぐにつながります。",
          ),
        },
      ];
    case `${ANY} keys`:
      return [
        {
          words: t(
            "Get a key or token for its MCP server at the service.",
            "サービスの側で、MCP サーバー用の鍵かトークンを作ります。",
          ),
        },
        thenKeys(),
      ];
  }
  if (way.how === "keys") return [thenKeys()];
  return way.fields.length ? [thenKeys(), allows(name)] : [allows(name)];
}

/** What the person should know of before. */
export function notes(offer: Offer, way: Way): string[] {
  const { service } = offer;
  const said: string[] = [];
  if (service === "slack")
    said.push(
      t(
        "Afterwards, invite the app to each channel it should know of, by typing `/invite @Akasha` there.",
        "つないだあと、読ませたいチャンネルで `/invite @Akasha` と打って招きます。",
      ),
    );
  if (service === "github") {
    if (way.how === "sign-in")
      said.push(
        t(
          "Where the tokens of the app expire, Gate keeps the Client ID and the secret in its vault, encrypted, to renew them. Otherwise they are used once and not kept.",
          "アプリのトークンに期限があるときは、更新のために Client ID と secret を Gate が暗号にして持ちます。期限がなければ、1回使うだけで残しません。",
        ),
      );
    said.push(
      t(
        "What is done there is done in your name. The tools can merge, push and delete files and whole repositories wherever you can. Your rules and your answers decide what of it happens.",
        "GitHub では、あなたの名前で動きます。道具には、あなたの権限でのマージ、プッシュ、ファイルやリポジトリの削除もあります。実際に何をするかは、決めごととあなたの返事で決まります。",
      ),
    );
  }
  if (isOfGoogle(service)) {
    said.push(
      t(
        "Gate keeps the client and its secret in its vault, encrypted, to renew the sign-in. Where the project is only being tested, Google ends the sign-in after seven days.",
        "ログインを更新するために、クライアントとシークレットを Gate が暗号にして持ちます。プロジェクトが「テスト中」だと、7日でログインが切れます。",
      ),
    );
    said.push(
      service === "gmail"
        ? t(
            "Gate looks every few minutes at the newest conversations in the inbox, and of each with something new the beginning of its latest message arrives. After a pause in which a great many came, the older ones are missing. Mail can be read, sorted and drafted there. You send it yourself.",
            "数分おきに受信トレイの新しいやりとりを見て、最新のメールの書き出しを届けます。止まっている間に大量に届くと、古いものは抜けます。できるのは読む、整理する、下書きするまでです。送るのはあなたです。",
          )
        : t(
            "Gate looks every few minutes, and what is new or changed in your main calendar for the next seven days arrives.",
            "数分おきに見て、メインのカレンダーの7日先までの新しい予定と変更を届けます。",
          ),
    );
  }
  if (service === "linear")
    said.push(
      t(
        "Gate looks every few minutes at your inbox there. Of what is new its kind and its link arrive, without what anybody wrote.",
        "数分おきに Linear の受信トレイを見て、新しい通知の種類とリンクを届けます。書かれた文は届きません。",
      ),
    );
  const isKnown = service === "slack" || service === "github";
  if (names[service] && !isKnown) {
    if (!arrives[service])
      said.push(
        t(
          "Nothing that happens there arrives.",
          "サービスで起きたことは届きません。",
        ),
      );
    said.push(
      t(
        "Gate does not know what the tools there do. So you are asked about each call, until you settle the tool, or choose to believe what the service says only reads.",
        "道具が何をするかを、Gate は知りません。だから毎回あなたに聞きます。つないだあとで、道具ごとの扱いを決めるか、「読むだけ」という申告を信じると、聞かれなくなります。",
      ),
    );
  }
  return said;
}

/** How the person signs in again to an account there is. */
export function stepsAgain(service: string, site: string): Step[] {
  const back = backTo(site);
  if (service === "github")
    return [
      {
        words: t(
          `Open the app you made. Its Authorization callback URL has to be \`${back}\`.`,
          `自分で作ったアプリを開きます。Authorization callback URL が \`${back}\` になっているか確かめます。`,
        ),
        link: {
          to: "https://github.com/settings/developers",
          name: t("Apps at GitHub", "GitHub のアプリの画面"),
        },
      },
      {
        words: t(
          "Copy its Client ID. GitHub shows a client secret only once, so generate a new one if you did not keep it.",
          "Client ID を写します。client secret は一度しか表示されないので、控えがなければ新しく作ります。",
        ),
      },
    ];
  if (isOfGoogle(service))
    return [
      {
        words: t(
          `Open the client you made. Its Authorized redirect URIs have to name \`${back}\`.`,
          `自分で作ったクライアントを開きます。「承認済みのリダイレクト URI」に \`${back}\` があるか確かめます。`,
        ),
        link: {
          to: "https://console.cloud.google.com/auth/clients",
          name: t("Clients at Google", "Google のクライアントの画面"),
        },
      },
      {
        words: t(
          "Copy its Client ID. Google shows a client secret only once, so add a new one if you did not keep it.",
          "クライアント ID を写します。シークレットは一度しか表示されないので、控えがなければ新しく足します。",
        ),
      },
    ];
  return [];
}

/** What a field of Gate's takes. */
export function fieldName(field: string): string {
  const known: Record<string, string> = {
    setup: t(
      "Access token for configurations (xoxe.…)",
      "設定用のアクセストークン（xoxe.…）",
    ),
    bot: t("Bot token (xoxb-…)", "Bot トークン（xoxb-…）"),
    app: t("App-level token (xapp-…)", "App-level トークン（xapp-…）"),
    token: t("Key or token", "鍵またはトークン"),
    client_id: t("Client ID", "Client ID"),
    client_secret: t("Client secret", "Client secret"),
  };
  return known[field] ?? field;
}

/** What an account of it can be called at first. */
export function suggested(service: string, taken: string[]): string {
  if (service === ANY) return "";
  const plain = service === "google_calendar" ? "calendar" : service;
  const base = plain.toLowerCase().replace(/[^a-z0-9-]+/g, "-");
  let name = base;
  for (let n = 2; taken.includes(name); n++) name = `${base}-${n}`;
  return name;
}

/** What is wrong with a name, if anything. */
export function nameFlaw(name: string, taken: string[]): string {
  if (!/^[a-z0-9-]{1,32}$/.test(name))
    return t(
      "Lower-case letters, digits and hyphens, at most 32.",
      "使えるのは、英小文字、数字、ハイフンで32文字までです。",
    );
  return taken.includes(name)
    ? t("An account already has this name.", "もう使っている名前です。")
    : "";
}

/** Keys would pass in the open to any other address. */
export const addressFlaw = (address: string) =>
  /^(https:\/\/|http:\/\/(localhost|127\.0\.0\.1|\[::1\])(:|\/|$))/i.test(
    address,
  )
    ? ""
    : t(
        "It has to begin with `https://`, or be on the computer Akasha runs on, such as `http://localhost:4000/mcp`.",
        "`https://` で始まるものか、Akasha が動くパソコンの中（`http://localhost:4000/mcp` など）だけ使えます。",
      );

export interface Typed {
  name: string;
  person: string;
  address: string;
  /** Whether the person registered a client at the service. */
  own: boolean;
}

/** What is sent to connect it, and what the passkey signs. The server puts the
 * same together from the form. */
export function toConnect(service: string, way: Way, typed: Typed) {
  const { name, person, address } = typed;
  const client = typed.own ? "own" : "";
  const fields: [string, string][] = [
    ["service", service],
    ["how", way.how],
    ["name", name],
  ];
  let purpose = `/accounts/connect ${service} ${way.how} ${name} `;
  if (way.needs_person) {
    fields.push(["person", person]);
    purpose += person;
  }
  if (way.needs_address) {
    fields.push(["address", address]);
    if (client) fields.push(["client", client]);
    purpose += ` ${address} ${client}`;
  }
  return { fields, purpose };
}

/** Why nothing came of it. Whoever makes the person open a link chooses the
 * code in it, so an unknown one is not repeated. */
export function failure(
  code: string,
  why: string | null,
  site: string,
): [what: string, more: string] {
  if (why === "registration_needed")
    return [
      t(
        "This service lets no program register by itself.",
        "このサービスでは、先にクライアントの登録がいります。",
      ),
      t(
        `Register a client there, with \`${backTo(site)}\` as the address to come back to. Then connect it again, and mark that you registered one.`,
        `サービスの側でクライアントを登録し、戻り先を \`${backTo(site)}\` にします。そのあと、「登録したクライアントを使う」に印を付けて、もう一度つないでください。`,
      ),
    ];
  const known: Record<string, string> = {
    account_exists: t(
      "An account already has this name. Choose another, or disconnect it.",
      "その名前のアカウントがもうあります。別の名前にするか、今あるほうの接続をやめてください。",
    ),
    one_account_only: t(
      "Only one account of this service can be connected.",
      "このサービスは、1つのアカウントしかつなげません。",
    ),
    account_differs: t(
      "That belongs to another account there. Nothing was changed; to use it, connect it as a new one.",
      "それは別のアカウントのものでした。何も変えていません。使うなら、新しくつないでください。",
    ),
    unknown_account: t(
      "This account is not connected any more.",
      "このアカウントは、もうつながっていません。",
    ),
    malformed_request: t(
      "Something is missing, or is not of the kind that is asked for.",
      "足りないものがあるか、書き方が違っています。",
    ),
    missing_permission: t(
      "The app or token lacks a permission it needs.",
      "アプリかトークンに、必要な権限がありません。",
    ),
    service_refused: t(
      "The service refused.",
      "サービスが受け付けませんでした。",
    ),
    service_unreachable: t(
      "The service could not be reached.",
      "サービスに接続できませんでした。",
    ),
    unknown_setup: t(
      "The time to finish is over, or it was finished before. Begin again.",
      "時間が切れたか、もう終わった手続きです。はじめからやり直してください。",
    ),
    not_running: t(
      "Gate does not run at the moment.",
      "いま Gate が動いていません。",
    ),
  };
  const isWord = !!why && /^[a-z0-9_]{1,64}$/.test(why);
  return [
    t("It was not connected.", "つなげませんでした。"),
    (known[code] ?? t("That did not work.", "うまくいきませんでした。")) +
      (isWord ? t(` It said: \`${why}\``, `理由のコード：\`${why}\``) : ""),
  ];
}

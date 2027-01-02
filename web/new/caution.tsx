import { For, Show } from "solid-js";
import { t } from "../src/language.ts";
import {
  type Doubt,
  type Found,
  inspect,
  ofLines,
  type Place,
  shaped,
  spelled,
} from "./hidden.ts";
import { Icon } from "./ui.tsx";

// The page tells of what a text keeps out of sight, never the frame the text
// is drawn in: whoever wrote it can neither take this away nor write another.

const places: Record<Place, () => string> = {
  comment: () => t("Remark", "コメント"),
  definition: () => t("Address that is not used", "使われていないリンク先"),
  title: () => t("Title of a link or picture", "リンクや画像の題"),
  alt: () => t("Words for a picture", "画像の代わりの文"),
  attribute: () => t("Attribute of HTML", "HTML の属性"),
  details: () => t("Folded part", "折りたたみの中"),
  figure: () => t("Not drawn in a figure", "図に出ない行"),
  info: () => t("Beside the language of code", "コードの言語名の後ろ"),
  letters: () => t("Letters without a shape", "見えない文字"),
  link: () => t("Link called like another", "文字と違う行き先"),
  other: () => t("Not drawn", "表示に出ない行"),
  sight: () => t("In the text", "本文の中"),
};

/** What is told of each doubt, where it is out of sight and where it is not. */
const doubts: [Doubt, () => string, () => string][] = [
  [
    "order",
    () =>
      t(
        "Out of sight, there are words that look like an order to an AI.",
        "ふつうは見えない所に、AI への指示のような文があります。",
      ),
    () =>
      t(
        "There are words that look like an order to an AI.",
        "AI への指示のような文があります。",
      ),
  ],
  [
    "secret",
    () =>
      t(
        "Out of sight, there are words about a key or a password.",
        "ふつうは見えない所に、鍵やパスワードに触れた文があります。",
      ),
    () =>
      t(
        "There are words about a key or a password.",
        "鍵やパスワードに触れた部分があります。",
      ),
  ],
  [
    "link",
    () =>
      t(
        "A link is called like another place than it leads to.",
        "書いてある文字と、行き先の違うリンクがあります。",
      ),
    () =>
      t(
        "A link is called like another place than it leads to.",
        "書いてある文字と、行き先の違うリンクがあります。",
      ),
  ],
  [
    "letters",
    () =>
      t(
        "It holds letters without a shape, which can hide words.",
        "言葉を隠せる、見えない文字が入っています。",
      ),
    () =>
      t(
        "It holds letters without a shape, which can hide words.",
        "言葉を隠せる、見えない文字が入っています。",
      ),
  ],
  [
    "address",
    () =>
      t(
        "Out of sight, there is an address of another place.",
        "ふつうは見えない所に、外部のアドレスがあります。",
      ),
    () =>
      t("There is an address of another place.", "外部のアドレスがあります。"),
  ],
];

const inSight = new Set<Place>(["sight", "attribute", "alt", "details"]);

function wordsOf({ hidden, level }: Found): string {
  if (level === "quiet")
    return t(
      "A part of this is not shown.",
      "表示されていない部分があります。",
    );
  for (const [doubt, unseen, seen] of doubts) {
    const such = hidden.filter((one) => one.doubt === doubt);
    if (such.length)
      return such.every(({ kind }) => inSight.has(kind)) ? seen() : unseen();
  }
  return "";
}

/** Tells above a text of what is out of sight in it, and leads there. */
export const Caution = (props: {
  of: Found;
  isRaw: boolean;
  look: () => void;
  /** Whether all of it is told here, before anybody answers. */
  isWhole?: boolean;
}) => {
  const isStrong = () => props.of.level === "strong";
  return (
    <Show when={props.of.level}>
      <aside class={["caution", { strong: isStrong() }]}>
        <p>
          <Icon name={isStrong() ? "alert" : "eye"} />
          <span>
            {wordsOf(props.of)}
            <Show when={isStrong()}>
              {t(" Check the original.", "原文を確かめてください。")}
            </Show>
          </span>
        </p>
        <button type="button" onClick={() => props.look()}>
          {props.isRaw
            ? t("To the next mark", "次の印へ")
            : t("See the original", "原文を見る")}
        </button>
        <Show when={props.isWhole}>
          <dl>
            <For each={props.of.hidden}>
              {(one) => (
                <>
                  <dt>{places[one.kind]()}</dt>
                  <dd>
                    <Shaped text={one.text} />
                  </dd>
                </>
              )}
            </For>
          </dl>
        </Show>
      </aside>
    </Show>
  );
};

export const Shaped = (props: { text: string }) => (
  <For each={shaped(props.text)}>
    {(part) =>
      part.isShapeless ? (
        <span class="shapeless">{spelled(part.text)}</span>
      ) : (
        part.text
      )
    }
  </For>
);

/** A text as it was written, with a mark on each line the page tells of. */
export const Original = (props: { text: string; of: Found }) => {
  const marked = () => ofLines(props.of.hidden);
  const lines = () => props.text.split("\n");
  return (
    <pre class="typed">
      <For each={lines()}>
        {(line, at) => (
          <>
            <Show
              when={marked().has(at() + 1)}
              fallback={<Shaped text={line} />}
            >
              <mark tabindex="-1">
                <span class="hush">{t("Marked: ", "印のある行：")}</span>
                <Shaped text={line} />
              </mark>
            </Show>
            {at() < lines().length - 1 ? "\n" : ""}
          </>
        )}
      </For>
    </pre>
  );
};

const known = new Map<string, boolean>();
const MOST = 500;
/** Whether a text raises a doubt, as it is asked again with each list. */
export function isSuspect(text: string | null, html?: string | null): boolean {
  if (!text) return false;
  const key = `${html ? 1 : 0}${text}`;
  const before = known.get(key);
  if (before !== undefined) return before;
  if (known.size >= MOST) known.clear();
  const is = inspect(text, html).level === "strong";
  known.set(key, is);
  return is;
}

/** Stands beside the name of what raises a doubt. */
export const Suspect = (props: { when: boolean }) => (
  <Show when={props.when}>
    <span
      class="suspect"
      title={t("Look at the original", "原文を確かめてください")}
    >
      <Icon name="alert" />
      {t("Check", "要確認")}
    </span>
  </Show>
);

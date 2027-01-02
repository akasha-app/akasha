import type { JSX } from "@solidjs/web";
import { createMemo, For, Show } from "solid-js";
import { t, time } from "../src/language.ts";
import { clock, createReading } from "../src/server.ts";
import {
  addressOf,
  byMonth,
  type Documents,
  dateWords,
  excerptWords,
  type Gone,
  type Listed,
  leadsOf,
  type Named,
  type NoArchive,
  type OneDocument,
  type Passage,
  shortDate,
  sinceOf,
} from "./archive.ts";
import { isSuspect, Shaped, Suspect } from "./caution.tsx";
import { type Change, changes } from "./changes.ts";
import { Facts, Group, Index, More, Part, Row, Single } from "./index.tsx";
import { createLimit } from "./list.ts";
import { Prose } from "./prose.tsx";
import { asked, one, show } from "./route.ts";
import { Empty, Fold, Icon, Told } from "./ui.tsx";

/** Archive takes a while to answer, and seldom has anything new. */
const SELDOM = 30_000;

const passageWords = ({ heading, excerpt }: Passage) =>
  [...heading.slice(-1), excerptWords(excerpt)].join(t(": ", "："));

const listedWords = (of: Listed) => {
  const [passage] = of.passages;
  return passage
    ? passageWords(passage)
    : [of.kind, ...of.topics].filter(Boolean).join(t(", ", "、"));
};

/** What Archive is less sure of than that the words stand in the text. */
const foundBy: Record<string, () => string> = {
  meaning: () => t("Close in meaning", "意味が近い"),
  some_words: () => t("Some of the words", "一部の言葉だけ"),
};

const DocumentRow = (props: { of: Listed; isFound: boolean }) => {
  return (
    <Row
      to={`${addressOf(props.of.reference)}${written(asks())}`}
      title={props.of.title}
      line={listedWords(props.of)}
      at={
        props.of.date
          ? shortDate(props.of.date, props.isFound ? clock() : undefined)
          : ""
      }
      beside={
        <>
          <Show when={foundBy[props.of.match ?? ""]}>
            {(words) => <small class="found-by">{words()()}</small>}
          </Show>
          <Suspect
            when={props.of.passages.some(({ excerpt }) => isSuspect(excerpt))}
          />
        </>
      }
    />
  );
};

const ASKS = ["q", "from", "topic", "kind", "tag"] as const;
type Asks = Partial<Record<(typeof ASKS)[number], string>>;
const asks = (): Asks =>
  Object.fromEntries(ASKS.map((name) => [name, asked(name)]));
const written = (asks: Asks) => {
  const said = new URLSearchParams();
  for (const name of ASKS) if (asks[name]) said.set(name, asks[name]);
  return said.size ? `?${said}` : "";
};

const Choice = (props: {
  name: "from" | "topic" | "kind" | "tag";
  label: string;
  all: string;
  options: [id: string, name: string][];
}) => {
  const value = () => asked(props.name) ?? "";
  const options = () =>
    !value() || props.options.some(([id]) => id === value())
      ? props.options
      : [...props.options, [value(), value()] as [string, string]];
  return (
    <Show when={options().length}>
      <select
        aria-label={props.label}
        class={{ chosen: !!value() }}
        onChange={(event) =>
          show(written({ ...asks(), [props.name]: event.currentTarget.value }))
        }
      >
        <option value="" selected={!value()}>
          {props.all}
        </option>
        <For each={options()} keyed={([id]) => id}>
          {(option) => (
            <option value={option()[0]} selected={option()[0] === value()}>
              {option()[1]}
            </option>
          )}
        </For>
      </select>
    </Show>
  );
};

const plain = (names: string[]) =>
  names.map((name): [string, string] => [name, name]);

const Tools = (props: { of?: Documents }) => (
  <search class="seek">
    <form
      onSubmit={(event) => {
        event.preventDefault();
        const q = new FormData(event.currentTarget).get("q");
        show(written({ ...asks(), q: String(q ?? "").trim() }));
      }}
    >
      <input
        type="search"
        name="q"
        aria-label={t("Find in the documents", "文書の中を探す")}
        placeholder={t(
          "Words, or what it was about",
          "言葉や、書いてあったこと",
        )}
        value={asked("q") ?? ""}
      />
      <button type="submit" aria-label={t("Find documents", "文書を探す")}>
        <Icon name="search" />
        <span>{t("Find documents", "文書を探す")}</span>
      </button>
    </form>
    <div class="narrow">
      <Choice
        name="from"
        label={t("Time", "期間")}
        all={t("Any time", "すべての期間")}
        options={[
          ["30", t("The last 30 days", "この30日")],
          ["90", t("The last 90 days", "この90日")],
          ["365", t("The last year", "この1年")],
        ]}
      />
      <Choice
        name="topic"
        label={t("Topic", "テーマ")}
        all={t("Any topic", "すべてのテーマ")}
        options={plain(props.of?.topics ?? [])}
      />
      <Choice
        name="kind"
        label={t("Kind", "種類")}
        all={t("Any kind", "すべての種類")}
        options={plain(props.of?.kinds ?? [])}
      />
      <Choice
        name="tag"
        label={t("Tag", "タグ")}
        all={t("Any tag", "すべてのタグ")}
        options={plain(props.of?.tags ?? [])}
      />
      <Show when={Object.values(asks()).some(Boolean)}>
        <button type="button" class="acts" onClick={() => show("")}>
          {t("Clear", "条件を外す")}
        </button>
      </Show>
    </div>
  </search>
);

/** Documents under what ties them to this one. */
const Tied = (props: {
  name: string;
  of: (Named & { note?: JSX.Element })[];
}) => (
  <Show when={props.of.length}>
    <div class="tied">
      <p class="hint">{props.name}</p>
      <ul>
        <For each={props.of} keyed={(one) => one.reference}>
          {(one) => (
            <li>
              <a href={addressOf(one().reference)}>{one().title}</a>
              <Show when={one().note}>{(note) => <small>{note()}</small>}</Show>
            </li>
          )}
        </For>
      </ul>
    </div>
  </Show>
);

const tiedTo = (of: OneDocument) =>
  new Set(
    [...of.links, ...of.backlinks, ...of.confirmed, ...of.suggested].map(
      ({ reference }) => reference,
    ),
  );

/** So many that only share a topic are told of. The list has them all. */
const SHARED = 5;

const Connected = (props: { of: OneDocument }) => {
  const told = () => tiedTo(props.of);
  const shared = () =>
    props.of.shared
      .filter(({ reference }) => !told().has(reference))
      .map((one) => ({ ...one, note: one.by.join(t(", ", "、")) }));
  const isAny = () =>
    told().size || shared().length || props.of.unresolved.length;
  return (
    <Show when={isAny()}>
      <Part name={t("Connected documents", "つながる文書")}>
        <Tied
          name={t("This one names", "この文書に出てくる")}
          of={props.of.links}
        />
        <Show when={props.of.unresolved.length}>
          <p class="hint">
            {t("Named, but not found: ", "出てくるが、見つからない：")}
            {props.of.unresolved.join(t(", ", "、"))}
          </p>
        </Show>
        <Tied
          name={t("These name this one", "この文書が出てくる")}
          of={props.of.backlinks}
        />
        <Tied
          name={t("Said to belong together", "関連すると決めた")}
          of={props.of.confirmed}
        />
        <Tied
          name={t("May belong together", "関連するかもしれない")}
          of={props.of.suggested}
        />
        <Tied
          name={t("On the same topic", "同じテーマ")}
          of={shared().slice(0, SHARED)}
        />
        <Show when={shared().length > SHARED}>
          <p class="refs">
            <For each={props.of.topics}>
              {(topic) => (
                <a class="goes" href={`/archive${written({ topic })}`}>
                  {t(`All on ${topic}`, `「${topic}」の文書をすべて見る`)}
                </a>
              )}
            </For>
          </p>
        </Show>
      </Part>
    </Show>
  );
};

const signs: Record<Change["how"], [sign: string, words: string]> = {
  same: [" ", ""],
  gone: ["−", t("Taken out: ", "消えた行：")],
  come: ["+", t("Put in: ", "足された行：")],
  skip: [" ", ""],
};

/** What its last revision did. Archive has no more than that one. */
const Changed = (props: { from: string; to: string }) => {
  const all = createMemo(() => changes(props.from, props.to));
  return (
    <Show when={all().length}>
      <Fold name={t("What changed last", "前の版との違い")}>
        <p class="hint">
          {t(
            "Archive keeps only the text before its last change, and not when that was.",
            "Archive に残っているのは、最後に書きかえる前の文だけです。書きかえた時刻は残っていません。",
          )}
          <Suspect when={isSuspect(props.from)} />
        </p>
        <div class="typed changed">
          <For each={all()} keyed={false}>
            {(one) => (
              <p class={one().how}>
                <span aria-hidden="true">{signs[one().how][0]}</span>
                <span>
                  <span class="hush">{signs[one().how][1]}</span>
                  {one().how === "skip" ? "…" : <Shaped text={one().text} />}
                </span>
              </p>
            )}
          </For>
        </div>
      </Fold>
    </Show>
  );
};

const dateSources: Record<string, () => string> = {
  front_matter: () => t("written in the file", "ファイルに書いてある"),
};

const DocumentView = (props: { of: OneDocument }) => {
  const leads = createMemo(() => leadsOf(props.of));
  /** What is known to belong to it is told of already. */
  const similar = () =>
    props.of.similar.filter(
      ({ reference }) => !tiedTo(props.of).has(reference),
    );
  return (
    <Single
      kind={t("Document", "文書")}
      sign="archive"
      title={props.of.title}
      under={
        <>
          <span>
            {props.of.date
              ? dateWords(props.of.date)
              : t("Without a date", "日付なし")}
          </span>
          <Show when={props.of.kind}>{(kind) => <span>{kind()}</span>}</Show>
          <Show when={props.of.topics.length}>
            <span>{props.of.topics.join(t(", ", "、"))}</span>
          </Show>
        </>
      }
      record={
        <>
          <Show when={props.of.before}>
            {(before) => <Changed from={before()} to={props.of.text} />}
          </Show>
          <Fold name={t("Full record", "くわしい記録")}>
            <Facts
              of={[
                [t("File", "ファイル"), <code>{props.of.path}</code>],
                [
                  t("Reference", "参照"),
                  <code>{`archive:${props.of.reference}`}</code>,
                ],
                [
                  t("Last changed", "変わった時刻"),
                  props.of.changed && time(props.of.changed),
                ],
                [
                  t("Where its date is from", "日付の出どころ"),
                  props.of.date_from &&
                    (dateSources[props.of.date_from]?.() ?? props.of.date_from),
                ],
                [t("Tags", "タグ"), props.of.tags.join(t(", ", "、"))],
              ]}
            />
            <Show when={!isSuspect(props.of.front) && props.of.front}>
              {(front) => <pre>{front()}</pre>}
            </Show>
          </Fold>
        </>
      }
    >
      <div class="text">
        <Prose
          text={props.of.text}
          html={props.of.html}
          titled={props.of.title}
          leads={leads()}
          hasHeadings
        />
      </div>
      {/* What raises a doubt is not folded away with the record. */}
      <Show when={isSuspect(props.of.front) && props.of.front}>
        {(front) => <Prose text={front()} />}
      </Show>

      <Connected of={props.of} />
      <Show when={similar().length}>
        <Part name={t("Similar documents", "似た文書")}>
          <Tied
            name={t(
              "Found by meaning. They may have nothing to do with it.",
              "意味の近さで探したもの。関係がないこともあります。",
            )}
            of={similar().map((one) => ({
              ...one,
              note: one.passage && (
                <>
                  {passageWords(one.passage)}
                  <Suspect when={isSuspect(one.passage.excerpt)} />
                </>
              ),
            }))}
          />
        </Part>
      </Show>
    </Single>
  );
};

const gone: Record<string, () => string> = {
  trashed: () =>
    t("It lies in the trash of Archive.", "Archive のごみ箱に入っています。"),
  removed: () =>
    t("It was removed from Archive.", "Archive から消されました。"),
};

/** A text can name a document for longer than there is one. */
const GoneView = (props: { code: string }) => (
  <Single
    kind={t("Document", "文書")}
    sign="archive"
    title={t("This document is not there", "この文書はありません")}
  >
    <p>
      {gone[props.code]?.() ??
        t(
          "Archive knows no document by this reference.",
          "この番号の文書は、Archive に見つかりません。",
        )}
    </p>
    <p>
      <a class="goes" href="/archive">
        {t("All documents", "文書の一覧へ")}
      </a>
    </p>
  </Single>
);

const None = () => (
  <Empty>
    {t(
      "Archive, which keeps the documents, is not installed here.",
      "文書をしまう Archive が、ここには入っていません。",
    )}
  </Empty>
);

const OneDocumentView = (props: { id: string }) => {
  const reading = createReading<OneDocument | Gone | NoArchive>({
    path: () => `/api/archive/${props.id}`,
    every: SELDOM,
  });
  const document = (told: OneDocument | Gone | NoArchive) =>
    "reference" in told ? told : undefined;
  return (
    <Told from={reading}>
      {(told) => (
        <Show
          when={document(told())}
          fallback={
            <Show
              when={"none" in told()}
              fallback={<GoneView code={codeOf(told())} />}
            >
              <None />
            </Show>
          }
        >
          {(of) => <DocumentView of={of()} />}
        </Show>
      )}
    </Told>
  );
};

const codeOf = (told: object) =>
  "gone" in told && typeof told.gone === "string" ? told.gone : "";

const List = (props: {
  of: Documents;
  groups: { name: string; of: Listed[] }[];
  /** What was asked for last is still being looked for. */
  isComing: boolean;
  more: () => void;
}) => (
  <div class="found" aria-busy={props.isComing ? "true" : "false"}>
    <p class="hint" role="status">
      {props.isComing ? t("Looking…", "探しています…") : ""}
    </p>
    <For
      each={props.groups}
      keyed={({ name }) => name}
      fallback={
        <Empty>
          {written(asks())
            ? t(
                "No document is found. Try other words, or clear what narrows it.",
                "見つかりません。別の言葉で探すか、条件を外してください。",
              )
            : t("Nothing is kept yet.", "まだ文書はありません。")}
        </Empty>
      }
    >
      {(group) => (
        <Group name={group().name}>
          <For each={group().of} keyed={({ reference }) => reference}>
            {(one) => <DocumentRow of={one()} isFound={!!props.of.q} />}
          </For>
        </Group>
      )}
    </For>
    <More when={props.of.more} more={props.more} />
    <Show when={props.of.cut}>
      <p class="hint">
        {t(
          "There are more. Look for words, or narrow the list, to see them.",
          "ほかにもあります。言葉で探すか、条件で絞り込むと出てきます。",
        )}
      </p>
    </Show>
  </div>
);

/** What the secretary and the person keep in Archive, to be read. */
export function ArchivePage() {
  const { limit, raise } = createLimit(() => written(asks()));
  /** The list is still there when one comes back from a document, and is not
   * read for one that was come to from elsewhere. */
  let before: string | undefined;
  const reading = createReading<Documents | NoArchive>({
    path: () => {
      if (one()) return before;
      const said = new URLSearchParams(
        written({ ...asks(), from: sinceOf(asked("from"), new Date()) }),
      );
      said.set("limit", String(limit()));
      before = `/api/archive?${said}`;
      return before;
    },
    every: SELDOM,
  });
  const documents = () => {
    const told = reading.told();
    return told && "documents" in told ? told : undefined;
  };
  const isComing = () =>
    !(reading.isCurrent() || reading.refusal() || reading.lost());
  const groups = (of: Documents) =>
    of.q && of.documents.length
      ? [{ name: t("Found", "見つかったもの"), of: of.documents }]
      : byMonth(of.documents);
  return (
    <Index
      title={t("Documents", "文書")}
      sign="archive"
      to={`/archive${written(asks())}`}
      isOpen={!!one()}
      tools={<Tools of={documents()} />}
      list={
        <Told from={reading}>
          {() => (
            <Show when={documents()} fallback={<None />}>
              {(told) => (
                <List
                  of={told()}
                  groups={groups(told())}
                  isComing={isComing()}
                  more={raise}
                />
              )}
            </Show>
          )}
        </Told>
      }
    >
      <Show when={one()} keyed>
        {(id) => <OneDocumentView id={id} />}
      </Show>
    </Index>
  );
}

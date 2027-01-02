import { t } from "../src/language.ts";

export interface Place {
  to: string;
  icon: string;
  name: string;
  /** What it is called in a row with others of its kind. */
  short?: string;
}

/** What the report is put together from, each kind whole. */
export const records: Place[] = [
  { to: "/tasks", icon: "tasks", name: t("Tasks", "仕事") },
  { to: "/inbox", icon: "arrived", name: t("Arrived", "届いたもの") },
  { to: "/journal", icon: "runs", name: t("Runs", "実行") },
  { to: "/sent", icon: "sent", name: t("Sent", "送ったもの") },
  { to: "/now", icon: "now", name: t("Now", "いま") },
];

/** No notice and no number leads there. */
export const diary: Place = {
  to: "/diary",
  icon: "diary",
  name: t("The secretary's diary", "秘書の日記"),
};

/** What the secretary and the person keep to read again. */
export const archive: Place = {
  to: "/archive",
  icon: "archive",
  name: t("Documents", "文書"),
};

/** What Gate wrote down is another way to look at what was sent. */
export const ledger: Place = {
  to: "/ledger",
  icon: "sent",
  name: t("What Gate did", "Gate の記録"),
};

/** The parts of the one page with all that the person sets. Each keeps the
 * address it is known by, since notices and other pages lead there. */
export const settings: Place[] = [
  { to: "/accounts", icon: "services", name: t("Accounts", "サービス") },
  { to: "/rules", icon: "rules", name: t("Rules", "決めごと") },
  { to: "/ais", icon: "ais", name: t("Other AIs", "ほかの AI") },
  { to: "/settings/models", icon: "ais", name: t("Models", "AI の設定") },
  {
    to: "/settings/times",
    icon: "clock",
    name: t("Report times", "報告と日報の時刻"),
    short: t("Times", "報告の時刻"),
  },
  {
    to: "/settings/look",
    icon: "settings",
    name: t("Look and keys", "見た目とキー"),
    short: t("Look", "見た目"),
  },
  {
    to: "/settings/devices",
    icon: "key",
    name: t("Devices and passkeys", "端末とパスキー"),
    short: t("Devices", "端末"),
  },
  {
    to: "/settings/erase",
    icon: "trash",
    name: t("Erase", "残った言葉を消す"),
    short: t("Erase", "言葉を消す"),
  },
];

/** They are read along with the models, which are changed in them. */
export const files: Place = {
  to: "/settings/files",
  icon: "file",
  name: t("Files", "設定ファイル"),
};

/** Which part of the settings an address shows, if any. Without a name it is
 * the first. */
export function partAt(page: string, one?: string): string | undefined {
  if (page !== "settings")
    return settings.find(({ to }) => to === `/${page}`)?.to;
  const to = one ? `/settings/${one}` : settings[0]?.to;
  return to === files.to ? "/settings/models" : to;
}

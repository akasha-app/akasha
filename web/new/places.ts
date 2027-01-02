import { t } from "../src/language.ts";

export interface Place {
  to: string;
  icon: string;
  name: string;
}

/** What the report is put together from, each kind whole. */
export const records: Place[] = [
  { to: "/tasks", icon: "tasks", name: t("Tasks", "仕事") },
  { to: "/inbox", icon: "arrived", name: t("Arrived", "届いたもの") },
  { to: "/journal", icon: "runs", name: t("Runs", "実行") },
  { to: "/sent", icon: "sent", name: t("Sent", "送ったもの") },
  { to: "/now", icon: "now", name: t("Now", "いま") },
];

/** What the person sets. */
export const settings: Place[] = [
  { to: "/settings", icon: "settings", name: t("Settings", "設定") },
  { to: "/accounts", icon: "services", name: t("Accounts", "サービス") },
  { to: "/rules", icon: "rules", name: t("Rules", "決めごと") },
  { to: "/ais", icon: "ais", name: t("Other AIs", "ほかの AI") },
];

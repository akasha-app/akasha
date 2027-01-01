import { expect, test } from "bun:test";
import {
  type Account,
  describable,
  findTools,
  groupTools,
  hows,
  standing,
  type Tool,
  toDescribe,
  toolLine,
  toSettle,
} from "./accounts.ts";

const tool = (name: string, over: Partial<Tool> = {}): Tool => ({
  name,
  title: null,
  description: null,
  reads_only: null,
  claims_reads: null,
  knows_target: false,
  target: null,
  arguments: null,
  rule: null,
  per_day: null,
  other_rules: null,
  ...over,
});
const account = (over: Partial<Account> = {}): Account => ({
  id: "a1",
  name: "studio",
  service: "mcp",
  signed_in: { workspace: null, app: null, person: null },
  listening: true,
  tells_news: true,
  trouble: null,
  in_doubt: false,
  signed_out: false,
  address: null,
  can_sign_in_again: true,
  takes_keys: false,
  trusts_claims: false,
  tools: [],
  ...over,
});

test("an account whose sign-in may have ended waits only where that is known", () => {
  expect(standing(account()).mark).toBe("ok");
  expect(standing(account({ in_doubt: true })).mark).toBe("later");
  expect(standing(account({ in_doubt: true, signed_out: true })).mark).toBe(
    "you",
  );
  expect(standing(account({ trouble: "sign_in_ended" })).mark).toBe("you");
  expect(standing(account({ trouble: "keys_missing" })).mark).toBe("bad");
  expect(standing(account({ trouble: "odd" })).more).toContain("odd");
});

test("an account nothing arrives from is not said to miss anything", () => {
  const silent = account({ signed_out: true, tells_news: false });
  expect(standing(silent).more).not.toContain("arrives");
});

test("what only the service calls a reading stands apart", () => {
  const groups = groupTools([
    tool("known", { reads_only: true, claims_reads: true }),
    tool("said", { claims_reads: true }),
    tool("quiet"),
    tool("post", { reads_only: false, claims_reads: true }),
  ]);
  const names = (tools: Tool[]) => tools.map(({ name }) => name);
  expect(names(groups.reads)).toEqual(["known"]);
  expect(names(groups.claimed)).toEqual(["said"]);
  expect(names(groups.others)).toEqual(["quiet", "post"]);
});

test("a tool passes wherever it acts only if no rule can name the place", () => {
  expect(hows(tool("quiet"))).toContain("allow");
  expect(hows(tool("post", { knows_target: true }))).not.toContain("allow");
});

test("a claim lets a tool pass only once the person believes it", () => {
  const said = tool("said", { claims_reads: true });
  expect(toolLine(account(), said)).toBe("Asked about each time");
  expect(toolLine(account({ trusts_claims: true }), said)).toContain("only");
  const ruled = tool("said", { claims_reads: true, rule: "never" });
  expect(toolLine(account({ trusts_claims: true }), ruled)).toContain("Never");
});

test("the passkey signs what the server puts together from the form", () => {
  expect(toSettle("a1", "send away", "allow", 5).purpose).toBe(
    "/accounts/tool a1 allow 5 send away",
  );
  const never = toSettle("a1", "send", "never", 5);
  expect(never.purpose).toBe("/accounts/tool a1 never  send");
  expect(never.fields).toContainEqual(["per_day", ""]);
  const said = toDescribe("a3", [
    ["send", "to"],
    ["shelve", ""],
  ]);
  expect(said.purpose).toBe('/accounts/describe a3 ["send to","shelve"]');
  expect(said.fields).toEqual([
    ["account", "a3"],
    ["target", "send to"],
    ["target", "shelve"],
  ]);
});

test("a place is asked for only where a tool has one and may do something", () => {
  const found = describable([
    tool("send", { arguments: ["to"] }),
    tool("plain", { arguments: [] }),
    tool("known"),
    tool("said", { arguments: ["to"], claims_reads: true }),
  ]);
  expect(found.map(({ name }) => name)).toEqual(["send"]);
});

test("a tool is found by the words of its name or title, in any order", () => {
  const all = [
    tool("list_issue_labels", { title: "See the labels" }),
    tool("issue.save"),
  ];
  const names = (words: string) => findTools(all, words).map((one) => one.name);
  expect(names(" ")).toEqual(["list_issue_labels", "issue.save"]);
  expect(names("LABELS list")).toEqual(["list_issue_labels"]);
  expect(names("issue_l")).toEqual(["list_issue_labels"]);
  expect(names("issue save")).toEqual(["issue.save"]);
  expect(names("see the")).toEqual(["list_issue_labels"]);
  expect(names("none")).toEqual([]);
});

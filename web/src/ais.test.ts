import { expect, test } from "bun:test";
import { type Account, change, gone, groupTools, toolWords } from "./ais.ts";

const tool = (name: string, reads_only: boolean | null) => ({
  id: `a1/${name}`,
  name,
  reads_only,
  claims_reads: reads_only ?? true,
});
const account: Account = {
  id: "a1",
  name: "studio",
  service: "slack",
  tools: [tool("list", true), tool("search", null), tool("post", false)],
};

test("what only the service calls a reading stands with what does something", () => {
  const names = groupTools(account).map(({ tools }) =>
    tools.map(({ name }) => name),
  );
  expect(names).toEqual([["list"], ["search", "post"]]);
});

test("a tool that is shown but not there is not lost in silence", () => {
  expect(gone([account], ["a1/list", "a0/find", "a1/burn"])).toEqual([
    "a0/find",
    "a1/burn",
  ]);
  expect(toolWords([account], "a1/burn")).toBe("burn (studio)");
  expect(toolWords([account], "a0/with/slash")).toBe("with/slash (a0)");
});

test("the change tells what is added and what is taken away", () => {
  expect(change(["a", "b"], ["b", "c"])).toEqual({ more: ["c"], less: ["a"] });
});

import { afterEach, expect, spyOn, test } from "bun:test";
import { signed } from "./passkey.ts";

const fetching = spyOn(globalThis, "fetch");
afterEach(() => fetching.mockReset());

test("an earlier answer that holds is none once the person went back", async () => {
  const asking = new AbortController();
  fetching.mockImplementation((async () => {
    asking.abort();
    return Response.json({ holds: true });
  }) as unknown as typeof fetch);
  await expect(signed("/actions a@1", asking.signal)).rejects.toThrow();
});

test("nothing is asked for while an earlier answer holds", async () => {
  fetching.mockResolvedValue(Response.json({ holds: true }));
  const { signal } = new AbortController();
  expect(await signed("/actions a@1", signal)).toEqual([]);
});

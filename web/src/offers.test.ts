import { expect, test } from "bun:test";
import {
  addressFlaw,
  failure,
  nameFlaw,
  notes,
  type Offer,
  steps,
  suggested,
  toConnect,
  type Way,
} from "./offers.ts";

const way = (how: Way["how"], over: Partial<Way> = {}): Way => ({
  how,
  fields: ["token"],
  needs_person: false,
  needs_address: false,
  ...over,
});
const offer = (service: string, ...ways: Way[]): Offer => ({
  service,
  ways,
  app_definition: null,
});
const SITE = "https://desk.example";
const words = (service: string, how: Way["how"]) => {
  const one = way(how);
  const all = offer(service, one);
  const told = steps(all, one, SITE).map(({ words }) => words);
  return [...told, ...notes(all, one)].join("\n");
};

test("whoever makes an app or client is told which address it leads back to", () => {
  for (const service of ["github", "gmail", "google_calendar"])
    expect(words(service, "sign-in")).toContain(`${SITE}/accounts/connect`);
});

test("the app at Slack is filled in with what Gate says it is made from", () => {
  const definition = '{ "name": "Akasha & co" }';
  const keys = way("keys", { needs_person: true });
  const all = { ...offer("slack", keys), app_definition: definition };
  const link = steps(all, keys, SITE)[0]?.link?.to ?? "";
  const manifest = new URL(link).searchParams.get("manifest_json") ?? "";
  expect(JSON.parse(manifest)).toEqual(JSON.parse(definition));
});

test("the person is told of what arrives and of what Gate does not know", () => {
  expect(words("gmail", "sign-in")).toContain(
    "beginning of its latest message arrives",
  );
  expect(words("google_calendar", "sign-in")).toContain("next seven days");
  expect(words("linear", "sign-in")).toContain("without what anybody wrote");
  for (const service of ["clickup", "slite", "mcp"])
    expect(words(service, "sign-in")).toContain("Nothing that happens there");
  for (const service of ["linear", "clickup", "slite", "mcp"])
    expect(words(service, "sign-in")).toContain("asked about each call");
  expect(words("github", "keys")).toContain("merge, push and delete");
  expect(words("github", "keys")).toContain("`repo` and `project`");
});

test("a service nobody wrote words for can be connected", () => {
  expect(words("press", "sign-in")).toContain("press");
  expect(words("press", "keys")).not.toBe("");
});

test("the passkey signs what the server puts together from the form", () => {
  const typed = {
    name: "studio",
    person: "U1",
    address: "https://a",
    own: true,
  };
  const plain = toConnect("slack", way("sign-in"), typed);
  expect(plain.purpose).toBe("/accounts/connect slack sign-in studio ");
  expect(plain.fields.map(([name]) => name)).toEqual([
    "service",
    "how",
    "name",
  ]);
  const keys = way("keys", { needs_person: true });
  expect(toConnect("slack", keys, typed).purpose).toBe(
    "/accounts/connect slack keys studio U1",
  );
  const any = way("sign-in", { needs_address: true });
  expect(toConnect("mcp", any, typed).purpose).toBe(
    "/accounts/connect mcp sign-in studio  https://a own",
  );
  expect(toConnect("mcp", any, { ...typed, own: false }).purpose).toBe(
    "/accounts/connect mcp sign-in studio  https://a ",
  );
});

test("a name is suggested that nobody has yet and that Gate takes", () => {
  expect(suggested("slack", [])).toBe("slack");
  expect(suggested("slack", ["slack", "slack-2"])).toBe("slack-3");
  expect(nameFlaw(suggested("google_calendar", []), [])).toBe("");
  expect(nameFlaw("slack", ["slack"])).not.toBe("");
  expect(nameFlaw("My Slack", [])).not.toBe("");
});

test("keys go to no address in the open but to one on the computer", () => {
  for (const fine of ["https://a.example/mcp", "http://localhost:4000/mcp"])
    expect(addressFlaw(fine)).toBe("");
  expect(addressFlaw("HTTP://LOCALHOST:4000/mcp")).toBe("");
  for (const bad of ["http://a.example", "http://localhost.evil.example", "x"])
    expect(addressFlaw(bad)).not.toBe("");
});

test("what a link says went wrong is not repeated unless it is a code", () => {
  const made = failure("Send money", "to me now", SITE).join(" ");
  expect(made).not.toContain("money");
  expect(made).not.toContain("to me");
  expect(failure("service_refused", "invalid_auth", SITE)[1]).toContain(
    "invalid_auth",
  );
  expect(failure("service_refused", "registration_needed", SITE)[1]).toContain(
    `${SITE}/accounts/connect`,
  );
});

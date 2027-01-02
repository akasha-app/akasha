import { expect, test } from "bun:test";
import { poll } from "./poll.ts";

function asked() {
  const answers: PromiseWithResolvers<string>[] = [];
  const told: string[] = [];
  const reading = poll<string>({
    read: () => {
      const answer = Promise.withResolvers<string>();
      answers.push(answer);
      return answer.promise;
    },
    heard: (said) => told.push(said),
    lost: () => told.push("lost"),
    isSeen: () => false,
  });
  return { answers, told, reading };
}

test("an older answer that comes late changes nothing", async () => {
  const { answers, told, reading } = asked();
  const looks = [reading.look(), reading.look()];
  answers[1]?.resolve("new");
  answers[0]?.resolve("old");
  await Promise.all(looks);
  expect(told).toEqual(["new"]);
});

test("a failure is told, but not one of a page that was left", async () => {
  const { answers, told, reading } = asked();
  const first = reading.look();
  answers[0]?.reject(new Error("gone"));
  await first;
  expect(told).toEqual(["lost"]);
  const second = reading.look();
  reading.stop();
  answers[1]?.reject(new Error("gone"));
  await second;
  expect(told).toEqual(["lost"]);
});

test("what seldom changes is asked for again as seldom as it was said", async () => {
  let many = 0;
  const reading = poll<string>({
    read: async () => `${++many}`,
    heard: () => {},
    lost: () => {},
    isSeen: () => true,
    every: 1,
  });
  await reading.look();
  while (many < 3) await Bun.sleep(1);
  reading.stop();
  expect(many).toBeGreaterThan(2);
});

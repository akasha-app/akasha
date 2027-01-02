import { t } from "../src/language.ts";
import {
  groupTasks,
  type Item,
  isUnanswered,
  itemTitle,
  type Task,
  taskState,
} from "../src/records.ts";

// What a task or something that arrived is called on a page of its own.

/** A task with a time is due once that is over. Its question waits on. */
const asItStands = (task: Task): Task =>
  isUnanswered(task) ? { ...task, state: "asking" } : task;

export const markOfTask = (task: Task) => taskState(asItStands(task));

export const groupsOf = (tasks: Task[]) => groupTasks(tasks.map(asItStands));

/** Something somebody said has no name of its own. */
export const isSaid = (item: Item) =>
  item.thing === null && !!item.service && (item.person || !!item.who);

/** What it is called where all of its text stands below. */
export function headOf(item: Item): string {
  if (!isSaid(item)) return itemTitle(item);
  const who = item.person ? t("you", "あなた") : item.who;
  return t(`From ${who}`, `${who} から`);
}

/** Whether the check raised a doubt, for which the reason may be erased. */
export const isPlanted = ({ planted }: Item) => typeof planted === "string";

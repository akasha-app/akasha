/** On which sides a box goes on beyond what is seen of it. */
export function beyond(box: {
  scrollLeft: number;
  scrollWidth: number;
  clientWidth: number;
}): string {
  const left = box.scrollLeft > 1;
  const right = box.scrollWidth - box.clientWidth - box.scrollLeft > 1;
  return [left && "left", right && "right"].filter(Boolean).join(" ");
}

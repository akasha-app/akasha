const skies = [
  [4, "night"],
  [7, "dawn"],
  [11, "morning"],
  [15, "noon"],
  [17, "afternoon"],
  [19.5, "dusk"],
] as const;

/** The sky a page is opened under. */
export const skyOf = (at: Date) => {
  const hour = at.getHours() + at.getMinutes() / 60;
  return skies.find(([until]) => hour < until)?.[1] ?? "night";
};

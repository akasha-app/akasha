/** All that the HTML of a text without any marks is made of. */
const MARK = /<(?!\/?p[ >]|br>)/;

/** Whether there is anything to draw. A text that looks the same either way
 * stands as it was written. */
export const isMarked = (html?: string | null): html is string =>
  !!html && MARK.test(html);

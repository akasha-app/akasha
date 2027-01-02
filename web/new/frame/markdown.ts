import * as arto from "@arto-app/markdown/wasm";

// What the chat reads Markdown with, in place of Arto itself (the build sees to
// it). The page tells of what is out of sight by the HTML of the server, so the
// chat must not take for a mark what the server takes for plain words.

export * from "@arto-app/markdown/wasm";

/** As `src/markdown.rs` has it. */
export const PLAIN: arto.RenderOptions = {
  rawHtml: "escape",
  htmlEmbed: false,
  math: true,
  wikiLinks: false,
  superscript: false,
  subscript: false,
  definitionLists: false,
  headingAttributes: false,
  smartPunctuation: false,
};

export const render: typeof arto.render = (text, path, options, files) =>
  arto.render(text, path, { ...options, ...PLAIN }, files);

export const renderDetached: typeof arto.renderDetached = (
  text,
  path,
  options,
  files,
) => arto.renderDetached(text, path, { ...options, ...PLAIN }, files);

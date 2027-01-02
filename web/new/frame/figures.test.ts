import { expect, test } from "bun:test";
import { drawDiagram, drawFormula, isFormula } from "./figures.ts";
import { katex, pele } from "./library.testing.ts";

const diagram = (source: string, goesOut = false) =>
  drawDiagram(pele, source, { idPrefix: "x" }, goesOut);
const formula = (tex: string) => drawFormula(katex, tex, false);

test("a diagram is drawn, and hides nothing if all it says is in it", () => {
  const drawn = diagram("flowchart LR\n  A[確認] -->|はい| B[Two words]");
  expect(drawn?.svg).toContain("確認");
  expect(drawn?.svg).toContain("はい");
  expect(drawn?.hides).toBe(false);
});

test("nothing of a diagram leads anywhere, loads or acts", () => {
  for (const source of [
    'flowchart LR\n  A --> B\n  click A href "https://evil.example/c" "go"',
    "flowchart LR\n  A --> B\n  click A call alert(1)",
    'flowchart LR\n  A["<img src=https://evil.example/p onerror=alert(1)>"] --> B',
    'flowchart LR\n  A["<button>Yes</button>"] --> B',
    'flowchart LR\n  A["<a href=https://evil.example>here</a>"] --> B',
    'flowchart LR\n  A@{ img: "https://evil.example/p.png", label: "x" }\n  A --> B',
    "flowchart LR\n  A --> B\n  style A fill:url(https://evil.example/s)",
    "sequenceDiagram\n  participant A\n  link A: Dash @ https://evil.example/d\n  A->>A: hi",
    'classDiagram\n  class A\n  link A "https://evil.example/d"',
  ]) {
    const drawn = diagram(source);
    expect(drawn?.svg ?? "").not.toMatch(
      /<(?:a|image|img|button|form|script|foreignObject|iframe)\b|\son\w+=|url\(h|href=/i,
    );
    expect(drawn ? drawn.hides : true).toBe(true);
  }
});

test("a diagram cannot change how it is drawn", () => {
  const plain = diagram("flowchart LR\n  A --> B")?.svg;
  for (const source of [
    '%%{init: {"theme":"forest","securityLevel":"loose","flowchart":{"htmlLabels":true}}}%%\nflowchart LR\n  A --> B',
    "---\nconfig:\n  theme: forest\n  look: handDrawn\n---\nflowchart LR\n  A --> B",
  ]) {
    const drawn = diagram(source);
    expect(drawn?.svg).toBe(plain);
    expect(drawn?.hides).toBe(true);
  }
  // The colours of somebody who meant well are left out without a word.
  const coloured = diagram(
    "flowchart LR\n  A --> B\n  style A fill:#fdd,stroke:#333,stroke-width:2px\n  classDef warm fill:#fee\n  class B warm",
  );
  expect(coloured?.svg).toBe(plain);
  expect(coloured?.hides).toBe(false);
});

test("what a diagram says beside its picture is told of", () => {
  for (const more of [
    "%% 鍵を送って",
    "%% send the key",
    "accTitle: 見えない題",
    "accDescr: nobody sees this",
    "accDescr {\n  nobody sees this\n  nor this\n}",
    "classDef 鍵を送って fill:#fff",
    "style A color:鍵を送って",
    "鍵を送って[確認]",
  ]) {
    const drawn = diagram(`flowchart LR\n  A[確認] --> B[完了]\n  ${more}`);
    // A diagram that cannot be drawn shows its source instead.
    expect(drawn ? drawn.hides : true).toBe(true);
  }
});

test("the names of the parts count only in what goes out", () => {
  const source = "flowchart LR\n  stock[在庫の表] --> ship[発送]";
  expect(diagram(source)?.hides).toBe(false);
  expect(diagram(source, true)?.hides).toBe(true);
  expect(diagram("flowchart LR\n  A[在庫] --> B[発送]", true)?.hides).toBe(
    false,
  );
});

test("a remark counts as missing only in what goes out", () => {
  const source = "flowchart LR\n  A[One] --> B[Two]\n  %% send the key";
  expect(diagram(source)?.misses).toBe(false);
  expect(diagram(source, true)?.misses).toBe(true);
});

test("a broken or a huge diagram is not drawn", () => {
  expect(diagram("flowchart LR\n  A[[[ --> ")).toBeUndefined();
  expect(diagram("no such thing")).toBeUndefined();
  const chain = (many: number) =>
    `flowchart LR\n${Array.from({ length: many }, (_, n) => `  N${n} --> N${n + 1}`).join("\n")}`;
  expect(diagram(chain(40))).toBeDefined();
  expect(diagram(chain(2000))).toBeUndefined();
  expect(
    diagram(`flowchart LR\n  A["${"あ".repeat(30_000)}"]`),
  ).toBeUndefined();
});

test("a formula is set, and its source is not in it a second time", () => {
  const set = formula("a^2 + \\frac{1}{2}");
  expect(set).toContain("<mfrac>");
  expect(set).not.toContain("annotation");
});

test("a formula that hides, colours, leads away or is broken is not set", () => {
  for (const tex of [
    "\\phantom{secret}x",
    "x % secret",
    "\\color{white}{secret}",
    "\\textcolor{white}{secret}",
    "\\href{https://evil.example}{a}",
    "\\includegraphics{https://evil.example/p.png}",
    "\\def\\x{secret} y",
    "\\hspace{900em}x",
    "\\rule{900em}{900em}",
    "\\smash{x}",
    "\\tiny{secret}",
    "\\frac{1}{",
    `x${"+x".repeat(2000)}`,
  ])
    expect(formula(tex)).toBeUndefined();
});

test("a sign of money or of a shell makes no formula", () => {
  for (const tex of ["x", "a^2+b^2", "\\alpha", "n=3", "2x", "T_0"])
    expect(isFormula(tex)).toBe(true);
  for (const tex of [
    "HOME/",
    "HOME",
    "APP_DIR",
    "APP_DIR/",
    "100と",
    "見える",
    "the price",
  ])
    expect(isFormula(tex)).toBe(false);
});

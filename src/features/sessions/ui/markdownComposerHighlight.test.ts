import { describe, expect, it } from "vitest";
import { tokenizeMarkdownComposer } from "./markdownComposerHighlight";

describe("tokenizeMarkdownComposer", () => {
  it("preserves exact text verbatim across headings, inline styles, lists, links, and fences", () => {
    const sample = [
      "# Heading with **bold** and `code`",
      "> A quote with *italic* and ~~strike~~",
      "- [x] Check [Monocode](https://usemono.dev)",
      "```ts",
      "const x = **not bold**;",
      "```",
      "Plain tail",
    ].join("\n");

    const tokens = tokenizeMarkdownComposer(sample);
    expect(tokens.map((t) => t.text).join("")).toBe(sample);
    expect(tokens).toContainEqual({ text: "# ", kind: "marker" });
    expect(tokens).toContainEqual({ text: "Heading with ", kind: "heading" });
    expect(tokens).toContainEqual({ text: "bold", kind: "bold" });
    expect(tokens).toContainEqual({ text: "code", kind: "code" });
    expect(tokens).toContainEqual({ text: "italic", kind: "italic" });
    expect(tokens).toContainEqual({ text: "strike", kind: "strike" });
    expect(tokens).toContainEqual({ text: "Monocode", kind: "link" });
    expect(tokens).toContainEqual({
      text: "const x = **not bold**;",
      kind: "codeblock",
    });
  });

  it("leaves unclosed syntax markers as plain text", () => {
    const sample = "Use a * b and `unclosed and **open";
    const tokens = tokenizeMarkdownComposer(sample);
    expect(tokens).toEqual([{ text: sample, kind: "plain" }]);
  });
});

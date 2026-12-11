import { Fragment } from "react";

export type MarkdownComposerTokenKind =
  | "plain"
  | "marker"
  | "heading"
  | "quote"
  | "bold"
  | "italic"
  | "strike"
  | "code"
  | "codeblock"
  | "link";

export type MarkdownComposerToken = {
  text: string;
  kind: MarkdownComposerTokenKind;
};

/**
 * Lightweight Markdown source tokenizer for composer overlays.
 *
 * Concatenating all returned `token.text` values always reproduces `text`
 * verbatim so a mirrored `<textarea>` overlay stays in glyph lockstep.
 */
export function tokenizeMarkdownComposer(
  text: string,
  lineStart = true,
): MarkdownComposerToken[] {
  if (!text) return [];

  const tokens: MarkdownComposerToken[] = [];
  const push = (value: string, kind: MarkdownComposerTokenKind) => {
    if (!value) return;
    const prev = tokens[tokens.length - 1];
    if (prev && prev.kind === kind) {
      prev.text += value;
    } else {
      tokens.push({ text: value, kind });
    }
  };

  let inFence = false;
  let fenceChar = "";
  let fenceLen = 0;

  let pos = 0;
  let atLineStart = lineStart;
  while (pos < text.length) {
    const nl = text.indexOf("\n", pos);
    const lineEnd = nl === -1 ? text.length : nl;
    const line = text.slice(pos, lineEnd);

    if (atLineStart) {
      const fenceMatch = line.match(/^(\s{0,3})(`{3,}|~{3,})(.*)$/);
      if (fenceMatch) {
        const [, indent, ticks, info] = fenceMatch;
        if (!inFence) {
          inFence = true;
          fenceChar = ticks[0];
          fenceLen = ticks.length;
          push(indent, "plain");
          push(ticks, "marker");
          push(info, "marker");
        } else if (
          ticks[0] === fenceChar &&
          ticks.length >= fenceLen &&
          info.trim().length === 0
        ) {
          inFence = false;
          fenceChar = "";
          fenceLen = 0;
          push(line, "marker");
        } else {
          push(line, "codeblock");
        }
      } else if (inFence) {
        push(line, "codeblock");
      } else {
        tokenizeLine(line, push);
      }
    } else if (inFence) {
      push(line, "codeblock");
    } else {
      tokenizeInline(line, "plain", push);
    }

    if (nl !== -1) {
      push("\n", "plain");
      pos = nl + 1;
      atLineStart = true;
    } else {
      pos = text.length;
    }
  }

  return tokens;
}

function tokenizeLine(
  line: string,
  push: (value: string, kind: MarkdownComposerTokenKind) => void,
) {
  // ATX heading: `# ...` through `###### ...`
  const heading = line.match(/^(\s{0,3})(#{1,6}[ \t]+)(.*)$/);
  if (heading) {
    push(heading[1], "plain");
    push(heading[2], "marker");
    tokenizeInline(heading[3], "heading", push);
    return;
  }

  // Blockquote: `> ...`
  const quote = line.match(/^(\s{0,3}(?:>[ \t]?)+)(.*)$/);
  if (quote) {
    push(quote[1], "marker");
    tokenizeInline(quote[2], "quote", push);
    return;
  }

  // Unordered or ordered list marker (including task list checkbox)
  const list = line.match(
    /^(\s*(?:[-*+]|\d+[.)])[ \t]+(?:\[[ xX]\][ \t]+)?)(.*)$/,
  );
  if (list) {
    push(list[1], "marker");
    tokenizeInline(list[2], "plain", push);
    return;
  }

  tokenizeInline(line, "plain", push);
}

function tokenizeInline(
  text: string,
  baseKind: MarkdownComposerTokenKind,
  push: (value: string, kind: MarkdownComposerTokenKind) => void,
) {
  let i = 0;
  const len = text.length;

  while (i < len) {
    const ch = text[i];

    // Escaped punctuation: keep verbatim
    if (ch === "\\" && i + 1 < len) {
      push(text.slice(i, i + 2), baseKind);
      i += 2;
      continue;
    }

    // Inline code: `` `...` ``
    if (ch === "`") {
      let tickEnd = i;
      while (tickEnd < len && text[tickEnd] === "`") tickEnd++;
      const ticks = text.slice(i, tickEnd);
      const close = text.indexOf(ticks, tickEnd);
      if (close !== -1 && close > tickEnd) {
        push(ticks, "marker");
        push(text.slice(tickEnd, close), "code");
        push(ticks, "marker");
        i = close + ticks.length;
        continue;
      }
      push(ticks, baseKind);
      i = tickEnd;
      continue;
    }

    // Markdown link: `[label](url)`
    if (ch === "[") {
      const closeBracket = text.indexOf("]", i + 1);
      if (
        closeBracket !== -1 &&
        closeBracket > i + 1 &&
        text[closeBracket + 1] === "("
      ) {
        const closeParen = text.indexOf(")", closeBracket + 2);
        if (closeParen !== -1) {
          push("[", "marker");
          push(text.slice(i + 1, closeBracket), "link");
          push(text.slice(closeBracket, closeParen + 1), "marker");
          i = closeParen + 1;
          continue;
        }
      }
    }

    // Bold: `**...**` or `__...__`
    if (
      (ch === "*" && text[i + 1] === "*") ||
      (ch === "_" && text[i + 1] === "_")
    ) {
      const delim = text.slice(i, i + 2);
      const close = text.indexOf(delim, i + 2);
      if (close !== -1 && close > i + 2 && text[i + 2] !== " ") {
        push(delim, "marker");
        push(text.slice(i + 2, close), "bold");
        push(delim, "marker");
        i = close + 2;
        continue;
      }
    }

    // Strikethrough: `~~...~~`
    if (ch === "~" && text[i + 1] === "~") {
      const close = text.indexOf("~~", i + 2);
      if (close !== -1 && close > i + 2 && text[i + 2] !== " ") {
        push("~~", "marker");
        push(text.slice(i + 2, close), "strike");
        push("~~", "marker");
        i = close + 2;
        continue;
      }
    }

    // Italic: `*...*` (single star, not followed by space or star)
    if (ch === "*" && text[i + 1] !== "*" && text[i + 1] !== " ") {
      const close = text.indexOf("*", i + 1);
      if (
        close !== -1 &&
        close > i + 1 &&
        text[close - 1] !== " " &&
        text[close + 1] !== "*"
      ) {
        push("*", "marker");
        push(text.slice(i + 1, close), "italic");
        push("*", "marker");
        i = close + 1;
        continue;
      }
    }

    push(ch, baseKind);
    i++;
  }
}

function tokenClassName(kind: MarkdownComposerTokenKind): string | undefined {
  // Strictly glyph-width-preserving classes so the mirrored <textarea> stays in
  // exact caret lockstep (no font-size, font-family, or width-shifting weights).
  switch (kind) {
    case "marker":
      return "text-content/35";
    case "heading":
      return "text-content";
    case "quote":
      return "text-content/70";
    case "bold":
      return "text-content";
    case "italic":
      return "text-content/85";
    case "strike":
      return "line-through text-content/50";
    case "code":
      return "rounded-[5px] bg-content/10 text-content";
    case "codeblock":
      return "text-content/80";
    case "link":
      return "text-accent underline decoration-accent/50 underline-offset-2";
    case "plain":
      return undefined;
  }
}

export function hasMarkdownSyntax(text: string): boolean {
  return tokenizeMarkdownComposer(text).some((token) => token.kind !== "plain");
}

export function MarkdownComposerHighlight({
  text,
  lineStart = true,
}: {
  text: string;
  lineStart?: boolean;
}) {
  if (!text) return null;
  const tokens = tokenizeMarkdownComposer(text, lineStart);
  return (
    <>
      {tokens.map((token, index) => {
        const className = tokenClassName(token.kind);
        return className ? (
          <span
            key={index}
            className={className}
            data-md-token={token.kind}
          >
            {token.text}
          </span>
        ) : (
          <Fragment key={index}>{token.text}</Fragment>
        );
      })}
    </>
  );
}

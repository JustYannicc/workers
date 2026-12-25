// What links.ts needs from T3's `@t3tools/shared` (markdownLinks.ts), copied as it is.

// Punctuation and symbols from CJK Symbols and Punctuation and from Halfwidth and Fullwidth Forms,
// plus the Arabic-script comma, semicolon, question mark, and full stop.
export const SCRIPT_PUNCTUATION = /(?=[　-〿＀-￯،؛؟۔])[\p{P}\p{S}]/u;

/** Where ASCII text runs into such a mark, or -1. Unicode before it may make the mark part of the text. */
export function scriptPunctuationAfterAscii(text: string): number {
  const index = text.search(/[^!-~]/u);
  return index > 0 && SCRIPT_PUNCTUATION.test(text.charAt(index)) ? index : -1;
}

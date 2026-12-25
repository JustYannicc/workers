/** A page's script that writes on the console's own root: its theme, and every
 *  other page's. */
const ROOT_WRITE =
  /\bdocument\s*\.\s*(?:documentElement|body)\s*\.\s*(?:style\s*(?:\.\s*(?:setProperty|removeProperty|cssText|(?:background|color)\w*)|\[)|dataset\s*(?:\.\s*theme\w*\s*=(?!=)|\[)|(?:setAttribute|removeAttribute|toggleAttribute)\s*\(\s*['"](?:style|class|data-theme[\w-]*|data-contrast)['"]|class(?:Name\s*[+]?=(?!=)|List\s*\.\s*(?:add|remove|toggle|replace)))/g

/** `[index]` of each place that writes there. A page's `fixtures/` are a page of their own. */
export function rootWrites(source, file) {
  if (/^fixtures\//.test(file)) return []
  return [...source.matchAll(ROOT_WRITE)].map((match) => match.index)
}

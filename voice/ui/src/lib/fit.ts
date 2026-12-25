/**
 * Dictated text, fitted to what stands around the place it goes to: the
 * spaces at its edges, its first letter and its last full stop. Nothing
 * between them is touched. A recogniser hears a sentence and writes it as
 * one, with a capital and a full stop, also when it is the middle of another.
 */

export interface Around {
  before: string
  after: string
  /** In a code block, what was heard goes in as it is. */
  code?: boolean
}

const WORD = /[\p{L}\p{M}\p{N}]/u
/** Written without spaces between the words. */
const SPACELESS = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u
/** What runs on into the next word. */
const OPENS = /(?:[\s([{<@#/\\_-]|(?:^|\s)[$£])$/u
/** What follows a word without a space; a dot does so unless a name begins with it, as `.env` does. */
const CLOSES = /^(?:[\s,;:!?…)\]}>%]|\.(?![\p{L}\p{N}_]))/u
/** Opening quotes with what closes each, in English, German, French and Swiss text. */
const QUOTES: [string, string][] = [['„', '“”'], ['“', '”'], ['‚', '‘’'], ['‘', '’'], ['«', '»'], ['»', '«'], ['‹', '›'], ['›', '‹']]
/** The same on either side: the second one closes. */
const PAIRED = ['"', '`', '*', '~']
/** French: `l'avion`, `qu'il`. */
const ELISION = /(?:^|[^\p{L}])(?:[cdjlmnst]|(?:jus|lors|puis|quoi)?qu)['’]$/iu
/** A line that so far is only the mark of a list, a task, a heading or a quote. */
const MARKER = /(?:^|\n)[ \t]*(?:(?:[-*+]|\d+[.)])[ \t]+(?:\[[ xX]\][ \t]+)?|#{1,6}[ \t]+|>[ \t]*)$/u
const SENTENCE_END = /[.!?…。！？]["'’”»)\]]*$/u
/** A dot after these ends no sentence. */
const SHORT = /(?:^|[\s(])(?:etc|e\.g|i\.e|vs|approx|mr|mrs|ms|dr|prof|st|usw|bzw|ca|evtl|ggf|inkl|nr|z\.\s?B|d\.\s?h|u\.\s?a)\.$/iu
/** After `J.` and `no.` it may. */
const MAYBE_SHORT = /(?:^|[\s(])(?:(?!I\.)\p{L}|[Nn]o)\.$/u
/** A path, an address or a file: written as it is. */
const LITERAL = /[/\\@_]|:\S|\.[\p{L}\p{N}]/u
const TITLE = /^(?:Mr|Mrs|Ms|Dr|Prof|St)\.?$/
/** English writes these with a capital wherever they stand. */
const ALWAYS_CAPITAL =
  /^(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday|January|February|March|April|June|July|August|September|October|November|December|Christmas|Easter|English|German|French|Italian|Spanish|Swiss|European|American|British|Chinese|Japanese)(?:['’]?s)?$/

const ENGLISH = new Set(
  'the and is are were to of it that this with for you i not have has would can could should do does did what when where which who how then there they we he she be been but if on at from by or as please let'.split(' '),
)
const GERMAN = new Set(
  'der die das den dem des und ist sind war nicht ein eine einen einem einer zu mit auf für von ich du er sie es wir ihr auch noch aber oder wenn dann dass wie wer wo schon mal bitte habe hat haben wird werden kann soll muss im zum zur bei nach über mir mich dir dich'.split(' '),
)

/**
 * English, as far as its small words tell; those both have (was, will, an, am)
 * tell nothing. German's nouns have capitals, so there a capital stays.
 */
function isEnglish(text: string): boolean {
  let english = 0
  let german = /[äöüß]/i.test(text) ? 1 : 0
  for (const word of text.toLowerCase().match(/\p{L}+/gu) ?? []) {
    if (ENGLISH.has(word)) english += 1
    if (GERMAN.has(word)) german += 1
  }
  return english > german
}

const lineOf = (before: string): string => before.slice(before.lastIndexOf('\n') + 1)

/** Whether `mark`, standing right behind `before`, closes what was opened there. */
function closesQuote(mark: string, before: string): boolean {
  const line = lineOf(before)
  if (PAIRED.includes(mark)) return (line.match(new RegExp(`\\${mark}+`, 'g'))?.length ?? 0) % 2 === 1
  const isOpen = ([opening, closing]: [string, string]) => {
    const at = line.lastIndexOf(opening)
    return closing.includes(mark) && at >= 0 && ![...closing].some((each) => line.indexOf(each, at + 1) >= 0)
  }
  // An apostrophe closes nothing and opens nothing: it belongs to its word.
  return QUOTES.some(isOpen) || !QUOTES.some(([opening]) => opening === mark)
}

const isQuote = (mark: string): boolean =>
  PAIRED.includes(mark) || QUOTES.some(([opening, closing]) => opening === mark || closing.includes(mark))

function begins(before: string): 'a sentence' | 'in one' | 'perhaps' {
  // A file or a mention leads the line; the sentence begins behind it.
  const line = lineOf(before).replace(/\uFFFC/gu, '')
  if (/^\s*$/u.test(line) || MARKER.test(line)) return 'a sentence'
  const said = line.trimEnd()
  if (!SENTENCE_END.test(said) || SHORT.test(said)) return 'in one'
  return MAYBE_SHORT.test(said) ? 'perhaps' : 'a sentence'
}

/** It stands with a capital in the middle of a sentence: a name. */
function isName(word: string, texts: string[]): boolean {
  return texts.some((text) => {
    for (let at = text.indexOf(word); at >= 0; at = text.indexOf(word, at + 1)) {
      const whole = !WORD.test(text[at - 1] ?? ' ') && !WORD.test(text[at + word.length] ?? ' ')
      if (whole && begins(text.slice(0, at)) === 'in one') return true
    }
    return false
  })
}

function withCase(text: string, { before, after }: Around): string {
  const word = /^[^\s,;:!?]+/u.exec(text)?.[0] ?? ''
  const first = String.fromCodePoint(text.codePointAt(0) ?? 0)
  const rest = text.slice(first.length)
  // API, iPhone, N8, src/main.ts: written the way they are for a reason.
  if (/[\p{Lu}\p{N}]/u.test(word.slice(first.length)) || LITERAL.test(/^\S+/u.exec(text)?.[0] ?? '')) return text
  const at = begins(before)
  if (at === 'perhaps') return text
  if (at === 'a sentence') return first.toUpperCase() + rest
  const bare = word.replace(/\.$/, '')
  const keeps =
    /^I(?:['’]\p{L}+)?$/u.test(bare) || TITLE.test(word) || ALWAYS_CAPITAL.test(bare) || isName(bare, [before, after, text])
  if (keeps || !isEnglish(`${before.slice(-300)} ${text}`)) return text
  return first.toLowerCase() + rest
}

function withoutStop(text: string, after: string): string {
  const next = /^[ \t]*(.)/u.exec(after)?.[1] ?? ''
  if (/[.!?]/.test(next)) return text.replace(/(?<![.!?…])[.!?]$/u, '')
  if (!/[\p{Ll},;:)]/u.test(next) || SHORT.test(text)) return text
  return text.replace(/(?<![.!?…])\.$/u, '')
}

export function fit(heard: string, around: Around): string {
  if (around.code) return heard
  const { before, after } = around
  let text = heard.trim()
  if (!text) return ''
  const left = before.at(-1) ?? ''
  const right = after[0] ?? ''
  // Inside a word it is a part of it.
  if (WORD.test(left) && WORD.test(right) && !SPACELESS.test(left)) return text

  text = withoutStop(withCase(text, around), after)

  // Between two of the same, `**|**`, it is what they are there for.
  const wrapped = left === right && PAIRED.includes(left)
  const runsOn =
    !left ||
    wrapped ||
    OPENS.test(before) ||
    (isQuote(left) && !closesQuote(left, before.slice(0, -1))) ||
    ELISION.test(before) ||
    /^[,.;:!?…)\]}]/u.test(text) ||
    SPACELESS.test(left) ||
    SPACELESS.test(text[0])
  const closes =
    !right ||
    wrapped ||
    CLOSES.test(after) ||
    (isQuote(right) && closesQuote(right, before)) ||
    SPACELESS.test(right) ||
    SPACELESS.test(text.at(-1) ?? '')
  return `${runsOn ? '' : ' '}${text}${closes ? '' : ' '}`
}

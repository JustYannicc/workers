// @vitest-environment jsdom
import { undo } from '@tiptap/pm/history'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { SkillEntry } from '@/lib/backend/directory-prompts'
import { insertIntoComposer } from '@/lib/composer-insert'
import { holdComposerPlace } from '@/lib/composer-place'
import {
  refreshSkillPhrases,
  resetSkillPhrasesForTests,
  saveSkillPhrasesOn,
} from '@/lib/skill-phrase-source'
import { RichComposerFromProps } from './like-classic/props.fixture'
import { litPhrases } from './skill-phrases'

/** "babysit this PR", in the editor the chat really mounts. */

const listed = vi.hoisted(() => vi.fn())
const read = vi.hoisted(() => vi.fn())
vi.mock('@/lib/backend/directory-prompts', async (original) => ({
  ...(await original<object>()),
  listSkills: listed,
  getSkill: read,
}))
vi.mock('@/lib/iii-client', async (original) => ({
  ...(await original<object>()),
  getIiiClient: async () => ({}),
}))

const row = (id: string, over: Partial<SkillEntry>): SkillEntry => ({
  id,
  title: id,
  description: `What ${id} does`,
  modified_at: '',
  disable_model_invocation: false,
  phrases_by: 'skill',
  source: { kind: 'global' },
  ...over,
})
const SKILLS = [
  row('babysit-pr', { phrases: ['babysit', 'keep an eye on'] }),
  row('kit-polish', {
    phrases: ['polish'],
    source: { kind: 'kit', kit: 'k/x' },
  }),
  row('ship-a', { phrases: ['ship it'], phrases_by: 'person' }),
  row('ship-b', { phrases: ['ship it'] }),
  row('silent', {}),
]

type Props = Parameters<typeof RichComposerFromProps>[0]
let root: Root
const onSubmit = vi.fn()

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [new DOMRect()],
      getBoundingClientRect: () => new DOMRect(),
    })
  }
  Object.assign(document, { elementFromPoint: () => null })
  localStorage.clear()
  resetSkillPhrasesForTests()
  onSubmit.mockReset()
  listed.mockReset()
  listed.mockResolvedValue(SKILLS)
  await refreshSkillPhrases()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const render = (props: Partial<Props> = {}) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <RichComposerFromProps
          model="made-up::model"
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={onSubmit}
          {...props}
        />
      </TooltipProvider>,
    ),
  )
const again = async (props: Partial<Props> = {}) => {
  await act(async () => root.unmount())
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await render(props)
}
const field = () => document.querySelector<HTMLElement>('.composer-rich')!
const editor = () =>
  (field() as unknown as { editor: import('@tiptap/core').Editor }).editor
const type = (text: string) =>
  act(async () => {
    editor().view.focus()
    for (const char of text) {
      editor().view.dispatch(editor().state.tr.insertText(char))
    }
  })
const press = async (key: string) => {
  const event = new KeyboardEvent('keydown', {
    key,
    bubbles: true,
    cancelable: true,
  })
  await act(async () => void field().dispatchEvent(event))
  return event
}
const paste = (text: string) =>
  act(async () => {
    const event = Object.assign(
      new Event('paste', { bubbles: true, cancelable: true }),
      {
        clipboardData: {
          files: [],
          getData: (kind: string) => (kind === 'text/plain' ? text : ''),
        },
      },
    )
    field().dispatchEvent(event)
  })
/** Dictated at the caret, as the voice worker does it. */
const say = (text: string, heard: string | null = text) =>
  act(async () => {
    const place = holdComposerPlace(field())
    place?.insert(text, heard === null ? undefined : { heard })
  })
const send = async () => {
  await act(async () =>
    document.querySelector<HTMLElement>('[aria-label="send message"]')?.click(),
  )
  return onSubmit.mock.lastCall?.[0]
}
/** The lit words, `?` behind an offer. */
const lit = () =>
  litPhrases(editor().state).map(
    ({ from, to, going }) =>
      editor().state.doc.textBetween(from, to, ' ') + (going.length ? '' : '?'),
  )
const replaceAll = (text: string) => {
  const { tr, schema, doc } = editor().state
  const line = schema.nodes.paragraph.create(null, schema.text(text))
  editor().view.dispatch(tr.replaceWith(0, doc.content.size, line))
}
const caretTo = (pos: number) =>
  act(async () => void editor().commands.setTextSelection(pos))
const card = () => document.querySelector('[data-skill-phrase-card]')
const cardButton = (name: string) =>
  [...(card()?.querySelectorAll('button') ?? [])].find(
    (button) => button.textContent === name,
  )

it('lights up what is typed, and takes the skill along', async () => {
  await render()
  await type('babysit this PR')
  expect(lit()).toEqual(['babysit'])
  expect(field().querySelector('.composer-phrase')?.textContent).toBe('babysit')
  expect(await send()).toEqual({
    text: 'babysit this PR',
    skills: ['babysit-pr'],
    attachments: [],
  })
  // The next message starts anew.
  await type('and this')
  expect(await send()).toEqual({ text: 'and this', attachments: [] })
})

// Prevents: a skill from a cloned repository is in every message.
it('only offers a phrase of somebody else, until Tab takes it', async () => {
  await render()
  await type('polish')
  expect(lit()).toEqual(['polish?'])
  expect(field().querySelector('.composer-phrase')).toBeNull()
  expect((await press('Tab')).defaultPrevented).toBe(true)
  expect(lit()).toEqual(['polish'])
  await type(' it')
  expect((await send()).skills).toEqual(['kit-polish'])
  await type('polish it')
  expect((await send()).skills).toBeUndefined()
})

describe('Escape', () => {
  it('takes it back at the words, and nothing else happens', async () => {
    const stop = vi.fn()
    window.addEventListener('keydown', stop)
    await render()
    await type('babysit')
    const pressed = await press('Escape')
    window.removeEventListener('keydown', stop)
    expect(pressed.defaultPrevented).toBe(true)
    expect(lit()).toEqual([])
    // Everywhere in this message, for every phrase of the skill.
    await type(' it and keep an eye on it')
    expect(lit()).toEqual([])
    expect((await send()).skills).toBeUndefined()
    await type('babysit it')
    expect(lit()).toEqual(['babysit'])
  })

  it('is the chat’s in an offer nobody took', async () => {
    await render()
    await type('polish')
    expect((await press('Escape')).defaultPrevented).toBe(false)
  })

  it('is said to a screen reader', async () => {
    await render()
    const said = () => document.querySelector('[role="status"]')?.textContent
    await type('babysit')
    expect(said()).toContain('Uses the skill babysit-pr')
    await press('Escape')
    expect(said()).toBe('Not this time: babysit-pr.')
  })

  it('is the chat’s when the caret is elsewhere', async () => {
    await render()
    await type('babysit this')
    expect((await press('Escape')).defaultPrevented).toBe(false)
    expect(lit()).toEqual(['babysit'])
  })

  it('is taken back by an undo', async () => {
    await render()
    await type('babysit')
    await press('Escape')
    expect(lit()).toEqual([])
    await act(async () => void undo(editor().state, editor().view.dispatch))
    expect(editor().getText()).toBe('babysit')
    expect(lit()).toEqual(['babysit'])
  })
})

describe('words that are not the person’s', () => {
  it('stay dark when they were pasted, also with words around them', async () => {
    await render()
    await paste('please babysit this and keep an eye on it')
    expect(lit()).toEqual([])
    await type(' babysit')
    expect(lit()).toEqual(['babysit'])
    // Written into the middle of it.
    await caretTo(8)
    await type('keep an eye on, ')
    expect(lit()).toEqual(['keep an eye on', 'babysit'])
  })

  // Prevents: half a pasted word and half a typed one start a skill.
  it('stay dark when a word is only partly typed', async () => {
    await render()
    await paste('baby')
    await type('sit it')
    expect(lit()).toEqual([])
  })

  it('stay dark when an undo brings them back', async () => {
    await render()
    await paste('babysit this')
    await act(async () => {
      editor().commands.selectAll()
      editor().commands.deleteSelection()
    })
    await act(async () => void undo(editor().state, editor().view.dispatch))
    expect(editor().getText()).toBe('babysit this')
    expect(lit()).toEqual([])
  })

  // Prevents: an undo makes words of a draft nobody knows the person's own.
  it.each([
    [
      'deleted',
      'babysit this',
      (): void => void editor().commands.deleteSelection(),
    ],
    ['rewritten', 'babysit this', () => replaceAll('(babysit this)')],
  ])('stay dark when they were %s and come back', async (_, words, change) => {
    await render({ initialText: words })
    await act(async () => {
      editor().commands.selectAll()
      change()
    })
    await act(async () => void undo(editor().state, editor().view.dispatch))
    expect(editor().getText()).toBe(words)
    expect(lit()).toEqual([])
  })

  it('stay dark with typed words in their middle, after an undo too', async () => {
    await render()
    await paste('please babysit this')
    await caretTo(8)
    await type('really ')
    await act(async () => {
      editor().commands.selectAll()
      editor().commands.deleteSelection()
    })
    await act(async () => void undo(editor().state, editor().view.dispatch))
    expect(editor().getText()).toBe('please really babysit this')
    expect(lit()).toEqual([])
  })

  it('do not make the person’s own dark: a tiny paste, words dragged along', async () => {
    await render()
    await paste('it')
    await act(async () => {
      editor().commands.selectAll()
      editor().commands.deleteSelection()
    })
    await type('babysit it')
    await act(async () => {
      editor().commands.selectAll()
      editor().commands.deleteSelection()
    })
    await act(async () => void undo(editor().state, editor().view.dispatch))
    expect(lit()).toEqual(['babysit'])
    // "babysit" dragged behind "it".
    await act(async () => {
      const { tr, schema } = editor().state
      tr.delete(1, 9).insert(3, schema.text(' babysit'))
      editor().view.dispatch(tr.setMeta('uiEvent', 'drop'))
    })
    expect(editor().getText()).toBe('it babysit')
    expect(lit()).toEqual(['babysit'])
  })

  it('stay dark when another page puts them in', async () => {
    await render()
    await act(async () => insertIntoComposer('babysit this'))
    expect(editor().getText()).toContain('babysit this')
    expect(lit()).toEqual([])
  })

  it('and a quoted line or code never count', async () => {
    await render()
    const set = (html: string) =>
      act(async () => void editor().commands.setContent(html))
    await set('<p>babysit</p>')
    expect(lit()).toEqual(['babysit'])
    await set('<blockquote><p>babysit</p></blockquote>')
    expect(editor().getHTML()).toContain('<blockquote')
    expect(lit()).toEqual([])
    await set('<pre><code>babysit</code></pre>')
    expect(editor().getText()).toBe('babysit')
    expect(lit()).toEqual([])
    await act(async () => void editor().commands.clearContent())
    await type('see `babysit` and "babysit" here')
    expect(lit()).toEqual([])
  })
})

describe('dictated words', () => {
  it('light up like typed ones, and take the skill along', async () => {
    await render()
    await say('Baby sit this PR')
    expect(lit()).toEqual(['Baby sit'])
    expect((await send()).skills).toEqual(['babysit-pr'])
  })

  // Prevents: the clean-up writes a phrase nobody said, and a skill starts.
  it('stay dark when nobody said them, after an undo and redo too', async () => {
    await render()
    await say('babysit this', 'maybe sit with this')
    expect(lit()).toEqual([])
    await act(async () => void editor().commands.undo())
    expect(editor().getText()).toBe('')
    await act(async () => void editor().commands.redo())
    expect(editor().getText()).toBe('babysit this')
    expect(lit()).toEqual([])
  })

  it('stay dark from a page that doesn’t say it was dictation', async () => {
    await render()
    await say('babysit this', null)
    expect(editor().getText()).toContain('babysit this')
    expect(lit()).toEqual([])
  })

  it('are known where they went, whatever stands beside them', async () => {
    await render()
    await type('see branch')
    await caretTo(5)
    await say('baby sit the ')
    expect(editor().getText()).toBe('see baby sit the branch')
    expect(lit()).toEqual(['baby sit'])
  })

  it('light up in place of selected words, also of the same ones', async () => {
    await render()
    await type('see baby')
    await act(
      async () => void editor().commands.setTextSelection({ from: 5, to: 9 }),
    )
    await say('babysit')
    expect(editor().getText()).toBe('see babysit')
    expect(lit()).toEqual(['babysit'])
  })

  it('light up in the middle of pasted ones, which stay dark', async () => {
    await render()
    await paste('babysit one two')
    await caretTo(12)
    await say(' keep an eye on ')
    expect(lit()).toEqual(['keep an eye on'])
  })

  it('light up in several lines', async () => {
    await render()
    await say('First this.\nThen babysit it.')
    expect(lit()).toEqual(['babysit'])
  })

  it('light up once the person puts a wrong word right', async () => {
    await render()
    await say('keep an aye on it')
    expect(lit()).toEqual([])
    await act(
      async () => void editor().commands.setTextSelection({ from: 9, to: 10 }),
    )
    await act(async () =>
      editor().view.dispatch(editor().state.tr.insertText('e')),
    )
    expect(editor().getText()).toBe('keep an eye on it')
    expect(lit()).toEqual(['keep an eye on'])
  })

  it('are still dictated after a look at another chat', async () => {
    await render()
    await say('baby sit this')
    await again({ initialText: 'another draft' })
    await again({ initialText: 'baby sit this' })
    expect(lit()).toEqual(['baby sit'])
  })
})

describe('a draft that comes back', () => {
  it('is dark when nobody knows how it was written', async () => {
    await render({ initialText: 'babysit this' })
    expect(lit()).toEqual([])
    await type(', babysit')
    expect(lit()).toEqual(['babysit'])
  })

  it('is as it was after a look at another chat', async () => {
    await render()
    await paste('babysit this ')
    await type('and keep an eye on that, polish')
    await press('Tab')
    expect(lit()).toEqual(['keep an eye on', 'polish'])
    const text = editor().getText()
    await again({ initialText: 'another draft' })
    await again({ initialText: text })
    expect(lit()).toEqual(['keep an eye on', 'polish'])
  })

  // Prevents: the same words typed in one chat light up a paste in another.
  it('belongs to its chat', async () => {
    await render({ sessionId: 'a' })
    await paste('babysit this')
    await again({ sessionId: 'b' })
    await type('babysit this')
    expect(lit()).toEqual(['babysit'])
    await again({ sessionId: 'a', initialText: 'babysit this' })
    expect(lit()).toEqual([])
    await again({ sessionId: 'b', initialText: 'babysit this' })
    expect(lit()).toEqual(['babysit'])
  })

  // Prevents: the words of an answer join the message, and it goes out
  // without the skills that were lit in it.
  it('keeps its lights when something was added behind it', async () => {
    await render({ sessionId: 'grows' })
    await type('babysit this, polish')
    await press('Tab')
    await again({
      sessionId: 'grows',
      initialText: 'babysit this, polish\n\nkeep an eye on that',
    })
    expect(lit()).toEqual(['babysit', 'polish'])
    expect((await send()).skills).toEqual(['babysit-pr', 'kit-polish'])
  })

  it('is dark when a word it ends with goes on', async () => {
    await render({ sessionId: 'goes-on' })
    await type('babysit')
    await again({ sessionId: 'goes-on', initialText: 'babysitter wanted' })
    expect(lit()).toEqual([])
  })

  // Prevents: what a page inserts goes out with a skill, as it begins like a
  // message that was sent before.
  it('is dark when it only begins like a message that was sent', async () => {
    await render({ sessionId: 'sent-before' })
    await type('babysit')
    expect((await send()).skills).toEqual(['babysit-pr'])
    await again({ sessionId: 'sent-before', initialText: 'babysit the deploy' })
    expect(lit()).toEqual([])
  })

  it('after it was sent and refused is as it was', async () => {
    await render()
    await type(' babysit and polish')
    await press('Tab')
    await type(' it ')
    expect((await send()).skills).toEqual(['babysit-pr', 'kit-polish'])
    await again({ initialText: 'babysit and polish it' })
    expect(lit()).toEqual(['babysit', 'polish'])
  })

  describe('from the queue', () => {
    const onEditQueued = vi.fn()
    const onReleaseQueued = vi.fn()
    const open = async (text: string, skills?: string[]) => {
      onEditQueued.mockReset()
      onReleaseQueued.mockReset()
      await render({
        queuedForEdit: [{ id: 'q1', text, attachments: [], skills }],
        onEditQueued,
        onReserveQueued: async () => true,
        onReleaseQueued,
        onAbandonQueued: vi.fn(),
        onBrowseChange: vi.fn(),
      })
      await press('ArrowUp')
      expect(editor().getText()).toBe(text)
    }

    it('takes along what it was sent with', async () => {
      await open('babysit this, polish that', ['babysit-pr', 'kit-polish'])
      expect(lit()).toEqual(['babysit', 'polish'])
      await press('ArrowDown')
      expect(onReleaseQueued).toHaveBeenCalledWith('q1')
    })

    // Prevents: a dictated message is changed while it waits, and loses its skill.
    it('takes along what was dictated', async () => {
      await open('baby sit this', ['babysit-pr'])
      expect(lit()).toEqual(['baby sit'])
      await press('Enter')
      expect(onEditQueued.mock.lastCall?.[1].skills).toEqual(['babysit-pr'])
    })

    it('still has out what was taken back before', async () => {
      await open('babysit this')
      expect(lit()).toEqual([])
      await press('Enter')
      expect(onEditQueued.mock.lastCall?.[1].skills).toBeUndefined()
    })

    // Prevents: Escape in a waiting message, and the skill runs all the same.
    it('is changed once a skill is taken back', async () => {
      await open('babysit this', ['babysit-pr'])
      await caretTo(8)
      await press('Escape')
      expect(lit()).toEqual([])
      await caretTo(13)
      await press('ArrowDown')
      expect(onReleaseQueued).not.toHaveBeenCalled()
      await press('Enter')
      expect(onEditQueued.mock.lastCall?.[0]).toBe('q1')
      expect(onEditQueued.mock.lastCall?.[1].skills).toBeUndefined()
    })
  })
})

// Prevents: a skill runs that nobody saw, because the list came after Enter.
it('sends what waited only with the skills that were lit at the key', async () => {
  resetSkillPhrasesForTests()
  let arrive = (_: SkillEntry[]) => {}
  listed.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
  await render({ submitBlocked: true, holdSubmit: true })
  await type('babysit this')
  expect(lit()).toEqual([])
  await press('Enter')
  await act(async () => arrive(SKILLS))
  expect(lit()).toEqual(['babysit'])
  await render({ submitBlocked: false, holdSubmit: false })
  expect(onSubmit.mock.lastCall?.[0]).toEqual({
    text: 'babysit this',
    attachments: [],
  })
  await render({ submitBlocked: true, holdSubmit: true })
  await type('babysit this')
  await press('Enter')
  await render({ submitBlocked: false, holdSubmit: false })
  expect(onSubmit.mock.lastCall?.[0].skills).toEqual(['babysit-pr'])
})

it('counts only words that are lit on the page', async () => {
  await render()
  await type('babysit this')
  // As while an IME writes the word: ProseMirror draws nothing in it.
  field()
    .querySelector('.composer-phrase')
    ?.removeAttribute('data-skill-phrase')
  expect((await send()).skills).toBeUndefined()
})

// Prevents: a phrase lights up in words that go to no agent, and nothing runs.
it('lights nothing in a command that sends no message here', async () => {
  const slashCommands = [
    { command: '/side', description: '', text: true },
    { command: '/goal', description: '', text: true },
    { command: '/clear', description: '', alone: true, run: () => {} },
  ]
  await render({ slashCommands })
  const draft = async (text: string) => {
    await act(async () => void editor().commands.clearContent())
    await type(text)
    return lit()
  }
  expect(await draft('/compact and babysit the summary')).toEqual([])
  expect(await draft('/side babysit this')).toEqual([])
  // These are messages.
  expect(await draft('/goal babysit this until it is merged')).toEqual([
    'babysit',
  ])
  expect(await draft('/clear and babysit this')).toEqual(['babysit'])
  expect(await draft('/review and babysit this')).toEqual(['babysit'])
})

it('leaves out a skill that is in the message already', async () => {
  await render()
  await type('/skill:babysit-pr ')
  await type('babysit this')
  expect(lit()).toEqual([])
})

describe('the card', () => {
  const tap = async (words: string) => {
    const target = [...field().querySelectorAll('[data-skill-phrase]')].find(
      (element) => element.textContent === words,
    )
    await act(async () => {
      target?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      await new Promise((resolve) => setTimeout(resolve, 20))
    })
  }

  it('says which skill it is, and takes it back', async () => {
    await render()
    await type('babysit this')
    await tap('babysit')
    expect(card()?.textContent).toContain('What babysit-pr does')
    expect(card()?.textContent).toContain('Yours')
    await act(async () => cardButton('Not this time')?.click())
    expect(lit()).toEqual([])
    expect(editor().getText()).toBe('babysit this')
  })

  it('stays closed when the same place has new words', async () => {
    await render()
    await type('babysit this')
    await tap('babysit')
    expect(card()).not.toBeNull()
    await send()
    await type('babysit next')
    expect(lit()).toEqual(['babysit'])
    expect(card()).toBeNull()
  })

  it('opens the skill’s file, or says that there is none', async () => {
    const onOpenFileMention = vi.fn()
    await render({ onOpenFileMention })
    await type('babysit this')
    await tap('babysit')
    read.mockResolvedValueOnce({ id: 'babysit-pr' })
    await act(async () => cardButton('View instructions')?.click())
    expect(card()?.textContent).toContain('Its file could not be found.')
    read.mockResolvedValueOnce({ path: '/made/up/babysit-pr/SKILL.md' })
    await act(async () => cardButton('View instructions')?.click())
    expect(read.mock.lastCall?.[1]).toBe('babysit-pr')
    expect(onOpenFileMention).toHaveBeenCalledWith({
      path: '/made/up/babysit-pr/SKILL.md',
    })
    expect(card()).toBeNull()
    expect(lit()).toEqual(['babysit'])
  })

  // Prevents: a wrong guess between two skills.
  it('asks which of two skills is meant', async () => {
    await render()
    await type('ship it')
    expect(lit()).toEqual(['ship it?'])
    await tap('ship it')
    const picks = [...(card()?.querySelectorAll('button') ?? [])].filter(
      (button) => button.textContent === 'Use this one',
    )
    expect(picks).toHaveLength(2)
    await act(async () => picks[1].click())
    expect((await send()).skills).toEqual(['ship-b'])
  })
})

it('goes through several skills with Tab, and then on', async () => {
  await render()
  await type('ship it')
  const going = () => litPhrases(editor().state)[0].going
  await press('Tab')
  expect(going()).toEqual(['ship-a'])
  expect((await press('Tab')).defaultPrevented).toBe(true)
  expect(going()).toEqual(['ship-b'])
  expect((await press('Tab')).defaultPrevented).toBe(false)
  expect((await send()).skills).toEqual(['ship-b'])
  // Words that are sure leave Tab alone.
  await type('babysit')
  expect((await press('Tab')).defaultPrevented).toBe(false)
})

it('does nothing when it is switched off, or the list is not there', async () => {
  await render()
  await type('babysit this')
  await act(async () => saveSkillPhrasesOn(false))
  expect(lit()).toEqual([])
  expect((await send()).skills).toBeUndefined()
  await type('babysit this')
  await act(async () => saveSkillPhrasesOn(true))
  expect(lit()).toEqual(['babysit'])

  resetSkillPhrasesForTests()
  listed.mockRejectedValue(new Error('down'))
  await again()
  await type('babysit this')
  expect(lit()).toEqual([])
  expect((await send()).text).toBe('babysit this')
})

it('stays dark while the box holds the answer to a question', async () => {
  await render({ answerActions: <button type="button">Submit</button> })
  await type('babysit this PR')
  expect(litPhrases(editor().state)).toEqual([])
  await press('Enter')
  expect(onSubmit.mock.calls[0][0]).not.toHaveProperty('skills')
})

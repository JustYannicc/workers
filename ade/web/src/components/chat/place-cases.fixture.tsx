import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  type ComposerPlace,
  connectStoredDrafts,
  holdComposerPlace,
} from '@/lib/composer-place'
import type { Attachment } from '@/types/chat'
import type { Composer as ComposerType } from './Composer'

/** What a test does to the editor itself, which only its own library can. */
export interface EditorDriver {
  /** Counted in letters: a new line and a chip are one each. */
  select(dom: HTMLElement, from: number, to?: number): void
  selection(dom: HTMLElement): [number, number]
  type(dom: HTMLElement, text: string): void
  undo(dom: HTMLElement): void
}

type Props = React.ComponentProps<typeof ComposerType>

const plan: Attachment = {
  id: 'a1',
  name: 'plan.txt',
  type: 'text/plain',
  size: 1,
}

/** The cases DI1 to DI26 and DI50 to DI61 that need no language, for both editors. */
export function describePlaces(
  Composer: typeof ComposerType,
  driver: EditorDriver,
): void {
  let root: Root
  const drafts = new Map<string, string>()
  const chipPlaces = new Map<string, ReadonlyMap<string, number>>()
  const onSubmit = vi.fn()
  let off: () => void

  beforeEach(() => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    onSubmit.mockReset()
    drafts.clear()
    chipPlaces.clear()
    root = createRoot(document.body.appendChild(document.createElement('div')))
    off = connectStoredDrafts({
      text: (id) => drafts.get(id) ?? null,
      places: (id) => chipPlaces.get(id),
      write: (id, text, places) => {
        drafts.set(id, text)
        if (places) chipPlaces.set(id, places)
      },
    })
  })
  afterEach(async () => {
    await act(async () => root.unmount())
    off()
    document.body.innerHTML = ''
    vi.unstubAllGlobals()
  })

  const chat = (id: string, props: Partial<Props> = {}) => (
    <div key={id} data-chat={id}>
      <Composer
        model="openai::gpt-6-astra"
        modelOptions={[]}
        permissionMode="manual"
        thinkingLevel="default"
        onModelChange={vi.fn()}
        onThinkingLevelChange={vi.fn()}
        onPermissionModeChange={vi.fn()}
        onSubmit={onSubmit}
        sessionId={id}
        composerId={`box-${id}`}
        initialText={drafts.get(id) || undefined}
        onTextChange={(text, places) => {
          drafts.set(id, text)
          if (places) chipPlaces.set(id, places)
        }}
        {...props}
      />
    </div>
  )
  const show = (...chats: React.ReactNode[]) =>
    act(async () => root.render(<>{chats}</>))
  const open = async (text: string, props?: Partial<Props>) => {
    drafts.set('one', text)
    await show(chat('one', props))
  }
  const box = (id = 'one') =>
    document.querySelector<HTMLElement>(
      `[data-chat="${id}"] [contenteditable="true"]`,
    ) as HTMLElement
  const later = () => new Promise((resolve) => setTimeout(resolve, 20))
  const run = (what: () => void) =>
    act(async () => {
      what()
      await later()
    })
  const select = (from: number, to = from, id = 'one') =>
    run(() => driver.select(box(id), from, to))
  const type = (text: string, id = 'one') =>
    run(() => driver.type(box(id), text))
  const hold = async (near?: Element): Promise<ComposerPlace> => {
    let place: ComposerPlace | null = null
    await run(() => {
      place = holdComposerPlace(near)
    })
    if (!place) throw new Error('no place')
    return place
  }
  const put = async (place: ComposerPlace, text: string) => {
    let done = false
    await run(() => {
      done = place.insert(text, { heard: text })
    })
    return done
  }
  const draft = (id = 'one') => drafts.get(id)

  describe('where it goes', () => {
    it('DI1: into the sentence, with the caret behind it', async () => {
      await open('Check now')
      await select(6)
      const place = await hold()
      expect(place.around()).toEqual({
        before: 'Check ',
        after: 'now',
        code: false,
      })
      expect(await put(place, 'the log ')).toBe(true)
      expect(draft()).toBe('Check the log now')
      expect(driver.selection(box())).toEqual([14, 14])
    })

    it('DI2: in place of what was selected', async () => {
      await open('Check the disk now')
      await select(6, 14)
      expect(await put(await hold(), 'a log')).toBe(true)
      expect(draft()).toBe('Check a log now')
    })

    it('DI3: behind a draft that is selected whole', async () => {
      await open('Check the disk')
      await select(0, 14)
      const place = await hold()
      expect(place.around().before).toBe('Check the disk')
      await put(place, ' now')
      expect(draft()).toBe('Check the disk now')
    })

    it('DI7, DI8: into its own line', async () => {
      await open('one\n\nthree')
      await select(4)
      const place = await hold()
      expect(place.around()).toMatchObject({
        before: 'one\n',
        after: '\nthree',
      })
      await put(place, 'two')
      expect(draft()).toBe('one\ntwo\nthree')
    })

    it('DI9: several paragraphs stay paragraphs', async () => {
      await open('AB')
      await select(1)
      await put(await hold(), 'one\ntwo')
      expect(draft()).toBe('Aone\ntwoB')
    })

    it('DI23: into the box beside the button, not the one used last', async () => {
      drafts.set('one', 'left ')
      drafts.set('two', 'right ')
      await show(chat('one'), chat('two'))
      await run(() => box('two').focus())
      const button = document.querySelector('[data-chat="one"] button')
      await put(await hold(button as Element), 'here')
      expect([draft('one'), draft('two')]).toEqual(['left here', 'right '])
    })
  })

  describe('while the person goes on', () => {
    it('DI10: moves along with what is typed before it', async () => {
      await open('Check now')
      await select(6)
      const place = await hold()
      await select(0)
      await type('Please ')
      await put(place, 'the log ')
      expect(draft()).toBe('Please Check the log now')
      // DI12, DI13: the caret stays with what they type.
      expect(driver.selection(box())).toEqual([7, 7])
    })

    it('DI11: goes behind what is typed right there', async () => {
      await open('Check now')
      await select(6)
      const place = await hold()
      await type('here ')
      await put(place, 'the log ')
      expect(draft()).toBe('Check here the log now')
    })

    it('DI14: replaces no selection that was changed', async () => {
      await open('Check the disk now')
      await select(6, 14)
      const place = await hold()
      await type('my files')
      await put(place, ' today')
      expect(draft()).toBe('Check my files today now')
    })

    it('DI15: stays where a deleted sentence was', async () => {
      await open('One. Two. Three.')
      await select(7)
      const place = await hold()
      await select(5, 10)
      await type('X')
      await put(place, ' new ')
      expect(draft()).toBe('One. X new Three.')
    })

    it('DI16: becomes the next draft once the message is sent', async () => {
      await open('Check now')
      await select(6)
      const place = await hold()
      await run(() =>
        document
          .querySelector<HTMLElement>('[aria-label="send message"]')
          ?.click(),
      )
      expect(onSubmit).toHaveBeenCalledOnce()
      await put(place, 'the log')
      expect(draft()).toBe('the log')
    })

    it('DI17: leaves the caret in another field', async () => {
      await open('Check ')
      const place = await hold()
      const search = document.body.appendChild(document.createElement('input'))
      search.focus()
      await put(place, 'the log')
      expect(draft()).toBe('Check the log')
      expect(document.activeElement).toBe(search)
    })

    it('DI18: changes nothing when it is given up', async () => {
      await open('Check the disk')
      await select(6, 9)
      const place = await hold()
      await run(() => place.release())
      expect(await put(place, 'x')).toBe(false)
      expect(draft()).toBe('Check the disk')
      expect(driver.selection(box())).toEqual([6, 9])
    })

    it('goes in once', async () => {
      await open('')
      const place = await hold()
      expect(await put(place, 'one')).toBe(true)
      expect(await put(place, 'one')).toBe(false)
      expect(draft()).toBe('one')
    })
  })

  describe('when its chat is not on screen', () => {
    it('DI20: goes into the stored draft, at its place', async () => {
      await open('- Check now\n- then `x`')
      await select(6)
      const place = await hold()
      await show(chat('two'))
      expect(place.around()).toMatchObject({ before: '- Check ', code: false })
      expect(await put(place, 'the log ')).toBe(true)
      expect(draft()).toBe('- Check the log now\n- then `x`')
      expect(box('two').textContent).toBe('')
    })

    it('DI20: in place of what was selected', async () => {
      await open('Check the disk now')
      await select(6, 14)
      const place = await hold()
      await show(chat('two'))
      await put(place, 'a log')
      expect(draft()).toBe('Check a log now')
    })

    it('moves the files behind it along', async () => {
      drafts.set('one', 'Check now see ')
      await show(chat('one', { initialAttachments: [{ ...plan, offset: 14 }] }))
      chipPlaces.set('one', new Map([['a1', 14]]))
      await select(6)
      const place = await hold()
      await show(chat('two'))
      await put(place, 'the log ')
      expect(draft()).toBe('Check the log now see ')
      expect(chipPlaces.get('one')?.get('a1')).toBe(22)
    })

    it('DI21: is taken over by the next editor of the chat', async () => {
      await open('- Check now\n- then `x`')
      await select(6)
      const place = await hold()
      await show(chat('two'))
      await show(chat('one'))
      await put(place, 'the log ')
      expect(draft()).toBe('- Check the log now\n- then `x`')
      expect(box().textContent).toContain('Check the log now')
    })

    it('DI22: says so when the chat is gone', async () => {
      await open('Check ')
      const place = await hold()
      await show(chat('two'))
      drafts.delete('one')
      expect(await put(place, 'the log')).toBe(false)
      expect(drafts.has('one')).toBe(false)
    })
  })

  describe('chips, lists and code', () => {
    it('DI50: beside a file', async () => {
      drafts.set('one', 'see  now')
      await show(chat('one', { initialAttachments: [{ ...plan, offset: 4 }] }))
      await select(5)
      const place = await hold()
      expect(place.around()).toMatchObject({
        before: 'see \uFFFC',
        after: ' now',
      })
      await put(place, ' it')
      expect(draft()).toBe('see  it now')
    })

    it('DI51: stays in its list item', async () => {
      await open('- one\n- two')
      await select(3)
      await put(await hold(), ' more')
      expect(draft()).toBe('- one more\n- two')
    })

    it('DI52: into code as it is', async () => {
      await open('```\nab\n```')
      await select(1)
      const place = await hold()
      expect(place.around().code).toBe(true)
      await put(place, '# x')
      expect(draft()).toBe('```\na# xb\n```')
    })
  })

  describe('undo', () => {
    it('DI60, DI61: takes the whole of it back, and nothing else', async () => {
      await open('Check the disk now')
      await select(18)
      await type('!')
      await select(6, 14)
      const place = await hold()
      await put(place, 'a log')
      await type('s')
      expect(draft()).toBe('Check a logs now!')
      await run(() => driver.undo(box()))
      expect(draft()).toBe('Check a log now!')
      await run(() => driver.undo(box()))
      expect(draft()).toBe('Check the disk now!')
    })
  })

  describe('a queued message in the box', () => {
    const queued = [{ id: 'q1', text: 'queued text', attachments: [] }]
    const editing = {
      queuedForEdit: queued,
      onEditQueued: vi.fn(),
      onReserveQueued: async () => true,
      onReleaseQueued: vi.fn(),
    }

    it('DI26: waits for the draft and spares the message', async () => {
      await open('', editing)
      const place = await hold()
      await show(
        chat('one', { ...editing, editQueuedRequest: { id: 'q1', nonce: 1 } }),
      )
      await run(() => {})
      expect(box().textContent).toBe('queued text')
      expect(place.around()).toEqual({ before: '', after: '', code: false })
      expect(await put(place, 'the log')).toBe(true)
      expect(box().textContent).toBe('queued text')
      // It went to the agent: the box is the draft's again.
      await show(chat('one', { ...editing, queuedForEdit: [] }))
      await run(() => {})
      expect(box().textContent).toBe('the log')
      expect(draft()).toBe('the log')
    })

    it('goes into the message that was being edited', async () => {
      await open('', editing)
      await show(
        chat('one', { ...editing, editQueuedRequest: { id: 'q1', nonce: 1 } }),
      )
      await run(() => {})
      await select(6)
      await put(await hold(), ' good')
      expect(box().textContent).toBe('queued good text')
      expect(draft()).toBe('')
    })
  })
}

// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import type { LinkedItem, LinkedItemCategory } from '@/lib/linked-items'
import { conversationBadges } from './conversation-badges'
import { linkedItemBadges } from './LinkedItemBadges'
import {
  foreignHost,
  overallIssueState,
  overallState,
  previewChains,
  pullRequestChains,
  spokenTitle,
} from './linked-item-badge'
import { SidebarThreadRow } from './thread-row/SidebarThreadRow'
import { base } from './thread-row/thread-row-samples'

function LinkedItemBadges({ items }: { items: LinkedItem[] }) {
  const { pullRequests, issues } = linkedItemBadges(items)
  return (
    <>
      {pullRequests}
      {issues}
    </>
  )
}

function pr(
  number: number,
  category?: LinkedItemCategory,
  extra: Partial<LinkedItem> = {},
): LinkedItem {
  return {
    id: `pull_request:github.com/acme/shop#${number}`,
    kind: 'pull_request',
    provider: 'github',
    host: 'github.com',
    scope: 'acme/shop',
    key: String(number),
    label: `#${number}`,
    url: `https://github.com/acme/shop/pull/${number}`,
    title: `Change ${number}`,
    state: category && { category },
    ...extra,
  }
}

function issue(key: string, extra: Partial<LinkedItem> = {}): LinkedItem {
  return {
    id: `issue:acme.example/shop#${key}`,
    kind: 'issue',
    provider: 'jira',
    host: 'acme.example',
    scope: 'SHOP',
    key,
    label: key,
    url: `https://acme.example/browse/${key}`,
    title: `Ticket ${key}`,
    ...extra,
  }
}

const inStack = (position: number | undefined, of = 3) => ({
  stack: { id: 's1', size: of, position },
})

const html = (items: LinkedItem[]) =>
  renderToStaticMarkup(<LinkedItemBadges items={items} />)

/** Each badge as its text, name, icon and address. */
function badges(items: LinkedItem[]) {
  const box = document.createElement('div')
  box.innerHTML = html(items)
  return [...box.children].map((badge) => ({
    text: badge.textContent,
    label: badge.getAttribute('aria-label'),
    icon: badge.querySelector('svg')?.getAttribute('data-iii-icon'),
    href: badge.getAttribute('href'),
    className: badge.className,
  }))
}

const keys = (items: readonly { key: string }[]) => items.map((i) => i.key)

describe('the pull request badge', () => {
  it('shows one pull request by its number and links to its page', () => {
    expect(badges([pr(482, 'open')])).toMatchObject([
      {
        text: '482',
        label: 'PR #482, open: Change 482',
        icon: 'git-pull-request',
        href: 'https://github.com/acme/shop/pull/482',
      },
    ])
  })

  it('has a symbol and a colour for each state', () => {
    const looks = (['open', 'draft', 'merged', 'closed'] as const).map(
      (state) => badges([pr(1, state)])[0],
    )
    expect(looks.map((look) => look.icon)).toEqual([
      'git-pull-request',
      'git-pull-request-draft',
      'git-merge',
      'git-pull-request-closed',
    ])
    expect(new Set(looks.map((look) => look.className)).size).toBe(4)
  })

  it('says so when the state is unknown, and names a merge request as one', () => {
    expect(badges([pr(7)])[0].label).toBe('PR #7, state unknown: Change 7')
    expect(
      badges([pr(12, 'open', { provider: 'gitlab', label: '!12' })])[0].label,
    ).toBe('MR !12, open: Change 12')
  })

  it('counts several, in the colour of their overall state', () => {
    const [badge, ...rest] = badges([pr(1, 'merged'), pr(2, 'open')])
    expect(rest).toEqual([])
    expect(badge).toMatchObject({
      text: '+2',
      label: 'PR #2, open: Change 2, and 1 more linked; overall open',
      icon: 'git-pull-request',
      href: null,
    })
  })

  it('names the top open layer of a stack beside another one', () => {
    const [badge] = badges([
      pr(9, 'merged'),
      pr(21, 'merged', inStack(1)),
      pr(22, 'open', inStack(2)),
      pr(23, 'open', inStack(3)),
    ])
    expect(badge.label).toBe(
      'PR #23, open: Change 23, and 3 more linked; overall open',
    )
  })

  it('shows a stack by its own symbol with how many of it are linked', () => {
    const stack = [pr(1, 'merged', inStack(1)), pr(2, 'merged', inStack(2))]
    expect(badges(stack)).toMatchObject([
      {
        text: '2',
        label: 'Stack of 3 pull requests, 2 linked, merged',
        icon: 'layers',
        className: expect.stringContaining('text-merged'),
      },
    ])
    expect(
      badges([pr(1, 'open', inStack(1, 2)), pr(2, 'open', inStack(2, 2))])[0]
        .label,
    ).toBe('Stack of 2 pull requests, open')
    // With another one beside it, it is no longer only a stack.
    expect(badges([...stack, pr(9, 'open')])[0]).toMatchObject({
      text: '+3',
      icon: 'git-pull-request',
    })
    // One layer alone reads as the pull request it is.
    expect(badges([pr(1, 'open', inStack(1))])[0].text).toBe('1')
  })
})

/* What the harness writes today: the address and what it names. */
describe('pull requests with no title, state or stack yet', () => {
  const bare = (number: number) => pr(number, undefined, { title: undefined })

  it('shows one by its number in the neutral colour', () => {
    const [badge] = badges([bare(7)])
    expect(badge).toMatchObject({
      text: '7',
      label: 'PR #7, state unknown',
      icon: 'git-pull-request',
      className: expect.stringContaining('text-ink-faint'),
    })
  })

  it('counts several in the neutral colour, and claims no state or stack', () => {
    expect(badges([bare(7), bare(8), bare(9)])).toMatchObject([
      {
        text: '+3',
        label: 'PR #9, state unknown, and 2 more linked',
        icon: 'git-pull-request',
        className: expect.stringContaining('text-ink-faint'),
      },
    ])
    expect(
      badges([
        pr(1, undefined, inStack(1, 2)),
        pr(2, undefined, inStack(2, 2)),
      ])[0].label,
    ).toBe('Stack of 2 pull requests')
  })
})

describe('the issue badge', () => {
  it('shows one issue by its key and links to its page', () => {
    expect(
      badges([
        issue('SHOP-1204', { state: { category: 'open', name: 'In Review' } }),
      ]),
    ).toMatchObject([
      {
        text: 'SHOP-1204',
        label: 'Issue SHOP-1204: Ticket SHOP-1204, in review',
        icon: 'circle-dot',
        href: 'https://acme.example/browse/SHOP-1204',
      },
    ])
    expect(badges([issue('7', { label: '#7' })])[0].text).toBe('7')
  })

  it('counts several, and says items when not all are issues', () => {
    expect(badges([issue('A-1'), issue('A-2')])[0]).toMatchObject({
      text: '+2',
      label: '2 linked issues',
      href: null,
    })
    expect(
      badges([issue('A-1'), issue('A-2', { kind: 'incident' })])[0].label,
    ).toBe('2 linked items')
  })

  it('stands beside the pull requests, and is no link without a page', () => {
    const both = badges([issue('A-1', { url: undefined }), pr(3, 'open')])
    expect(both.map((badge) => badge.text)).toEqual(['3', 'A-1'])
    expect(both[1].href).toBeNull()
  })

  it('draws nothing for a chat without links', () => {
    expect(html([])).toBe('')
  })
})

describe('linkedItemBadges', () => {
  it('has no badge at all for what is not linked, so a row can fold its line', () => {
    expect(linkedItemBadges([])).toEqual({})
    expect(linkedItemBadges([pr(1)]).pullRequests).toBeDefined()
    expect(linkedItemBadges([pr(1)]).issues).toBeUndefined()
    expect(linkedItemBadges([issue('A-1')]).pullRequests).toBeUndefined()
  })
})

describe('overall states', () => {
  it('is draft when all are, open while one is, merged when all are', () => {
    expect(overallState([pr(1, 'draft'), pr(2, 'draft')])).toBe('draft')
    expect(overallState([pr(1, 'draft'), pr(2, 'merged')])).toBe('open')
    expect(overallState([pr(1), pr(2, 'open')])).toBe('open')
    // Unknown is not open: nobody read that one yet.
    for (const known of ['draft', 'merged', 'closed', undefined] as const)
      expect(overallState([pr(1), pr(2, known)])).toBeUndefined()
    expect(overallState([pr(1, 'merged'), pr(2, 'merged')])).toBe('merged')
    expect(overallState([pr(1, 'merged'), pr(2, 'closed')])).toBe('closed')
  })

  it('knows the issues’ only when every one is known, or one is open', () => {
    const closed = issue('A-1', { state: { category: 'closed' } })
    const open = issue('A-2', { state: { category: 'open' } })
    expect(overallIssueState([closed, issue('A-3')])).toBeUndefined()
    expect(overallIssueState([issue('A-3'), open])).toBe('open')
    expect(overallIssueState([closed, closed])).toBe('closed')
  })

  it('tells an issue that was dropped from one that was finished', () => {
    const closed = (key: string, name?: string) =>
      issue(key, { state: { category: 'closed', name } })
    const done = closed('A-1')
    for (const name of ['Not planned', 'Duplicate']) {
      const dropped = closed('A-2', name)
      expect(badges([dropped])[0]).toMatchObject({
        icon: 'ban',
        label: `Issue A-2: Ticket A-2, ${name.toLowerCase()}`,
      })
      expect(overallIssueState([done, dropped])).toBe('dropped')
      expect(overallIssueState([dropped, done])).toBe('dropped')
    }
    expect(badges([done])[0]).toMatchObject({
      icon: 'circle-check',
      className: expect.stringContaining('text-merged'),
    })
    // A tracker's own word for finished work is not one of them.
    expect(overallIssueState([closed('A-3', 'Released')])).toBe('closed')
  })

  it('does not depend on the order of the issues', () => {
    const draft = issue('A-1', { state: { category: 'draft' } })
    const closed = issue('A-2', { state: { category: 'closed' } })
    const merged = issue('A-3', { state: { category: 'merged' } })
    expect(overallIssueState([draft, closed])).toBe('draft')
    expect(overallIssueState([closed, draft])).toBe('draft')
    expect(overallIssueState([closed, merged])).toBe('closed')
    expect(overallIssueState([merged, closed])).toBe('closed')
  })
})

describe('pullRequestChains', () => {
  it('puts open work first, then what was linked last, stacks from the bottom', () => {
    const chains = pullRequestChains([
      pr(1, 'open'),
      pr(23, 'open', inStack(3)),
      pr(21, 'merged', inStack(1)),
      pr(22, 'open', inStack(2)),
      pr(5, 'merged'),
    ])
    expect(chains.map((chain) => keys(chain.items))).toEqual([
      ['21', '22', '23'],
      ['1'],
      ['5'],
    ])
    expect(chains.map((chain) => chain.stackSize)).toEqual([3, 0, 0])
  })

  it('keeps the linked order without positions, and stacks of two repositories apart', () => {
    const chains = pullRequestChains([
      pr(1, 'open', inStack(undefined)),
      pr(2, 'open', inStack(undefined)),
      pr(3, 'open', { ...inStack(1), scope: 'acme/api' }),
    ])
    expect(chains.map((chain) => keys(chain.items))).toEqual([
      ['3'],
      ['1', '2'],
    ])
  })

  it('leaves the list it was given as it is', () => {
    const items = [pr(2, 'open', inStack(2)), pr(1, 'open', inStack(1))]
    pullRequestChains(items)
    expect(keys(items)).toEqual(['2', '1'])
  })
})

describe('a stack nobody could have made', () => {
  it('is counted all the same', () => {
    const many = Array.from({ length: 200_000 }, (_, i) =>
      pr(i, 'open', inStack(i + 1, 7)),
    )
    expect(pullRequestChains(many)[0].stackSize).toBe(200_000)
  })
})

describe('an item that says GitHub and leads elsewhere', () => {
  const elsewhere = { url: 'https://github.example.org/login' }

  it('names the host its address really has', () => {
    const host = (url?: string, provider = 'github') =>
      foreignHost({ provider, url })
    expect(host('https://github.com/acme/shop/pull/1')).toBeUndefined()
    expect(host('https://GitHub.com/acme/shop/pull/1')).toBeUndefined()
    expect(host('https://github.com@evil.example/1')).toBe('evil.example')
    expect(host('https://github.com.evil.example/1')).toBe(
      'github.com.evil.example',
    )
    expect(host('https://github.com:8443/1')).toBe('github.com:8443')
    expect(host('https://[')).toBeUndefined()
    expect(host()).toBeUndefined()
    expect(host('https://git.example.org/1', 'gitlab')).toBeUndefined()
  })

  it('says so in the badge’s name, alone or first of several', () => {
    expect(badges([pr(482, 'open', elsewhere)])[0].label).toBe(
      'PR #482 on github.example.org, open: Change 482',
    )
    expect(
      badges([pr(1, 'open'), pr(2, 'open', elsewhere)])[0].label,
    ).toContain('PR #2 on github.example.org, open')
    expect(
      badges([issue('7', { provider: 'github', ...elsewhere })])[0].label,
    ).toBe('Issue 7 on github.example.org: Ticket 7')
  })
})

describe('a very long title', () => {
  it('is cut in the names, between whole characters', () => {
    expect(spokenTitle('a'.repeat(200))).toBe('a'.repeat(200))
    expect(spokenTitle('a'.repeat(1_000_000))).toBe(`${'a'.repeat(200)}…`)
    // One family, eleven units long: it is there whole or not at all.
    const family = '👨‍👩‍👧‍👦'
    expect(spokenTitle('a'.repeat(195) + family.repeat(9))).toBe(
      `${'a'.repeat(195)}…`,
    )
    const title = 'word '.repeat(200)
    for (const item of [pr(1, 'open', { title }), issue('A-1', { title })])
      expect(badges([item])[0].label?.length).toBeLessThan(230)
  })
})

describe('previewChains', () => {
  it('shows eight rows and counts the rest, cutting a stack where it ends', () => {
    const chains = pullRequestChains([
      ...Array.from({ length: 5 }, (_, i) =>
        pr(i + 1, 'open', inStack(i + 1, 5)),
      ),
      ...Array.from({ length: 6 }, (_, i) => pr(i + 20, 'open')),
    ])
    const { shown, hidden } = previewChains(chains)
    expect(shown.flatMap((chain) => chain.items)).toHaveLength(8)
    expect(shown.at(-1)).toMatchObject({ stackSize: 5, linked: 5 })
    expect(shown.at(-1)?.items).toHaveLength(2)
    expect(hidden).toBe(3)
  })
})

describe('conversationBadges', () => {
  const read = (linked: unknown[]) =>
    conversationBadges({ sessionMetadata: { linked_items: linked } })

  it('reads the metadata again only when it is another', () => {
    const sessionMetadata = { linked_items: [pr(1), { id: 'broken' }] }
    const badges = conversationBadges({ sessionMetadata })
    expect(badges?.label).toBe('PR #1, state unknown: Change 1')
    expect(conversationBadges({ sessionMetadata })).toBe(badges)
    expect(read([pr(1), pr(2)])?.label).toContain('and 1 more linked')
  })

  it('has none without links, from an engine or a worker that knows none', () => {
    expect(conversationBadges({})).toBeUndefined()
    expect(conversationBadges({ sessionMetadata: {} })).toBeUndefined()
    expect(read([])).toBeUndefined()
    expect(read([{ id: 'broken' }])).toBeUndefined()
  })

  it('counts an item named twice once', () => {
    expect(read([pr(1), pr(1)])?.label).toBe('PR #1, state unknown: Change 1')
  })

  it('has a list for the hover card only with a pull request in it', () => {
    expect(read([issue('SHOP-7')])?.pullRequestList).toBeUndefined()
    const box = document.createElement('div')
    box.innerHTML = renderToStaticMarkup(
      read([pr(1, 'open', inStack(1)), pr(2, 'open', inStack(2)), issue('A')])
        ?.pullRequestList,
    )
    expect(box.textContent).toBe(
      'Stack2 of 3 pull requests#1Change 1#2Change 2',
    )
    // The pointer never gets to that card, so nothing in it is a link.
    expect(box.querySelector('a')).toBeNull()
  })
})

describe('the hover list', () => {
  let host: HTMLDivElement
  let root: Root
  const onRow = vi.fn()

  beforeEach(() => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    vi.useFakeTimers()
    onRow.mockClear()
    onRowDrag.mockClear()
    host = document.createElement('div')
    document.body.append(host)
    root = createRoot(host)
  })
  afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  const onRowDrag = vi.fn()

  /** The badge, on a row like the chat's, inside the app's own provider. */
  function render(items: LinkedItem[]) {
    act(() =>
      root.render(
        <TooltipProvider>
          {/* biome-ignore lint/a11y/noStaticElementInteractions lint/a11y/useKeyWithClickEvents: stands in for the chat's row. */}
          <div
            draggable
            onClick={onRow}
            onDoubleClick={onRow}
            onDragStart={onRowDrag}
          >
            <LinkedItemBadges items={items} />
          </div>
        </TooltipProvider>,
      ),
    )
    const badge = host.querySelector<HTMLElement>('[data-slot$="-trigger"]')
    if (!badge) throw new Error('no badge')
    return badge
  }

  const openList = () =>
    document.querySelector(
      '[data-slot="tooltip-content"], [data-slot="popover-content"]',
    )

  const wait = (ms: number) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms)
    })

  async function rest(badge: HTMLElement, ms: number) {
    act(() => {
      badge.dispatchEvent(new MouseEvent('mouseenter'))
      badge.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }))
    })
    await wait(ms)
  }

  async function hover(items: LinkedItem[]) {
    await rest(render(items), 700)
    const list = openList()
    if (!list) throw new Error('the list did not open')
    return list
  }

  const rows = (list: Element) =>
    [...list.querySelectorAll('[data-linked-item]')].map((row) => ({
      text: row.textContent,
      href: row.querySelector('a')?.getAttribute('href'),
    }))

  it('names each pull request, linked to its page, under its stack', async () => {
    const list = await hover([
      pr(1, 'merged', inStack(1)),
      pr(2, 'open', inStack(2)),
      pr(9, 'open'),
    ])
    expect(rows(list)).toEqual([
      { text: '#9Change 9', href: 'https://github.com/acme/shop/pull/9' },
      { text: '#1Change 1', href: 'https://github.com/acme/shop/pull/1' },
      { text: '#2Change 2', href: 'https://github.com/acme/shop/pull/2' },
    ])
    const stack = list.querySelector('[data-linked-stack]')
    expect(stack?.textContent).toContain('Stack2 of 3 pull requests')
    expect(stack?.querySelectorAll('[data-linked-item]')).toHaveLength(2)
    expect(stack?.querySelector('[aria-label="Merged"]')).not.toBeNull()
  })

  it('counts the whole stack also where the list is cut', async () => {
    const list = await hover([
      ...Array.from({ length: 5 }, (_, i) =>
        pr(i + 1, 'open', inStack(i + 1, 5)),
      ),
      ...Array.from({ length: 6 }, (_, i) => pr(i + 20, 'open')),
    ])
    const stack = list.querySelector('[data-linked-stack]')
    expect(stack?.querySelectorAll('[data-linked-item]')).toHaveLength(2)
    expect(stack?.textContent).toContain('Stack5 pull requests')
  })

  it('says where an item is as the Context panel does, with a logo iii has', async () => {
    const list = await hover([
      issue('7', {
        provider: 'github',
        scope: 'acme/shop',
        url: 'https://github.com/acme/shop/issues/7',
      }),
      issue('SHOP-7'),
      issue('SHOP-8', { title: undefined }),
      issue('T-1', { provider: '', scope: '' }),
    ])
    const [onGithub, onJira, untitled, nowhere] =
      list.querySelectorAll('[data-linked-item]')
    expect(onGithub.textContent).toBe('7Ticket 7GitHub · acme/shop')
    expect(onJira.textContent).toBe('SHOP-7Ticket SHOP-7Jira · SHOP')
    // The scope stands in for a title nobody read yet: it is said once.
    expect(untitled.textContent).toBe('SHOP-8SHOPJira')
    expect(nowhere.textContent).toBe('T-1Ticket T-1')
    expect(onGithub.querySelector('[data-provider-icon="mark"]')).not.toBeNull()
    expect(onJira.querySelector('[data-provider-icon]')).toBeNull()
  })

  it('names the real host of an item that only says GitHub, without the logo', async () => {
    const url = 'https://github.example.org/login'
    const [pull] = (
      await hover([pr(1, 'open', { url }), pr(2, 'open')])
    ).querySelectorAll('[data-linked-item*="#1"]')
    expect(pull.textContent).toBe('#1Change 1github.example.org · acme/shop')
    expect(pull.querySelector('[data-provider-icon]')).toBeNull()
  })

  it('reads a title in the direction of most of its words', async () => {
    const title = 'Webhook إعادة المحاولة عند الفشل'
    const list = await hover([pr(1, 'open', { title }), pr(2, 'open')])
    const dirs = [...list.querySelectorAll('[data-linked-item] [dir]')]
    expect(dirs.map((el) => el.getAttribute('dir'))).toEqual(['ltr', 'rtl'])
  })

  it('names the service of a pull request that is not on GitHub', async () => {
    const list = await hover([
      pr(12, 'open', { provider: 'gitlab', label: '!12' }),
      pr(3, 'open'),
    ])
    expect(rows(list).map((row) => row.text)).toEqual([
      '#3Change 3',
      '!12Change 12GitLab · acme/shop',
    ])
  })

  it.each([
    ['one', [pr(1, 'open')]],
    ['several', [pr(1, 'open'), pr(2, 'open')]],
  ])(
    'opens after a rest of 600 ms, not on the way past (%s)',
    async (_, items) => {
      const badge = render(items)
      await rest(badge, 500)
      expect(openList()).toBeNull()
      await wait(200)
      expect(openList()).not.toBeNull()
    },
  )

  it('cuts both lists at eight and says how many are left', async () => {
    for (const items of [
      Array.from({ length: 53 }, (_, i) => pr(i + 1, 'open')),
      Array.from({ length: 53 }, (_, i) => issue(`A-${i + 1}`)),
    ]) {
      const list = await hover(items)
      expect(rows(list)).toHaveLength(8)
      expect(
        list.querySelector('[data-linked-items-hidden]')?.textContent,
      ).toBe('+45 more')
      act(() => root.render(null))
    }
  })

  it('does not open the chat from a link, on the badge or in the list', async () => {
    const list = await hover([pr(1, 'open'), pr(2, 'open')])
    const link = list.querySelector('a')
    link?.addEventListener('click', (event) => event.preventDefault())
    act(() => link?.click())
    act(() => {
      link?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
    })
    expect(onRow).not.toHaveBeenCalled()

    const badge = render([pr(1, 'open')])
    badge.addEventListener('click', (event) => event.preventDefault())
    act(() => badge.click())
    expect(onRow).not.toHaveBeenCalled()
  })

  it.each([
    ['several', [pr(1, 'open'), pr(2, 'open')]],
    ['a stack', [pr(1, 'open', inStack(1)), pr(2, 'open', inStack(2))]],
    ['one without a page', [issue('A-1', { url: undefined })]],
  ])(
    'opens the list at once on a click, not the chat (%s)',
    async (_, items) => {
      const badge = render(items)
      act(() => badge.focus())
      // What Enter and a tap end in, too: a click on a real button.
      expect(badge.tagName).toBe('BUTTON')
      act(() => badge.click())
      // The focus moves in with the next frame.
      await wait(50)
      const list = openList()
      expect(list?.getAttribute('role')).toBe('dialog')
      expect(list?.getAttribute('aria-label')).toBe(
        badge.getAttribute('aria-label'),
      )
      expect(list?.contains(document.activeElement)).toBe(true)
      expect(onRow).not.toHaveBeenCalled()

      act(() => {
        document.activeElement?.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }),
        )
      })
      await wait(300)
      expect(openList()).toBeNull()
      expect(document.activeElement).toBe(badge)
    },
  )

  it('is no part of the row: not its edge, and not for the row’s own card', async () => {
    act(() =>
      root.render(
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger
              delay={600}
              // biome-ignore lint/a11y/noStaticElementInteractions lint/a11y/useKeyWithClickEvents: stands in for the chat's row.
              render={<div onClick={onRow} />}
            >
              <LinkedItemBadges items={[pr(1, 'open'), pr(2, 'open')]} />
            </TooltipTrigger>
            <TooltipContent>The chat’s card</TooltipContent>
          </Tooltip>
        </TooltipProvider>,
      ),
    )
    act(() => host.querySelector<HTMLElement>('button')?.click())
    await wait(50)
    const list = document.querySelector<HTMLElement>(
      '[data-slot="popover-content"]',
    )
    // The popup itself: its padding, beside every row of the list.
    act(() => list?.click())
    expect(onRow).not.toHaveBeenCalled()
    act(() => {
      for (const type of ['pointerover', 'mouseover', 'mousemove'])
        list?.dispatchEvent(new MouseEvent(type, { bubbles: true }))
    })
    await wait(700)
    expect(list?.isConnected).toBe(true)
    expect(document.body.textContent).not.toContain('The chat’s card')
  })

  it('does not drag the chat with a link of the list', async () => {
    const list = await hover([pr(1, 'open'), pr(2, 'open')])
    act(() => {
      list
        .querySelector('a')
        ?.dispatchEvent(new Event('dragstart', { bubbles: true }))
    })
    expect(onRowDrag).not.toHaveBeenCalled()
    // The badge itself is part of the row: a drag from it moves the chat.
    const badge = render([pr(1, 'open')])
    expect(badge.getAttribute('draggable')).toBe('false')
  })

  it('leaves the app its shortcuts, on the badge and in the list', async () => {
    const heard = vi.fn()
    window.addEventListener('keydown', heard)
    const key = () => new KeyboardEvent('keydown', { key: 'k', bubbles: true })
    const list = await hover([pr(1, 'open'), pr(2, 'open')])
    act(() => {
      list.querySelector('a')?.dispatchEvent(key())
    })
    expect(heard).toHaveBeenCalledTimes(1)
    const badge = render([pr(1, 'open')])
    act(() => {
      badge.dispatchEvent(key())
    })
    expect(heard).toHaveBeenCalledTimes(2)
    window.removeEventListener('keydown', heard)
  })
})

describe('the row’s card and a badge’s list', () => {
  let host: HTMLDivElement
  let root: Root
  beforeEach(() => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    vi.useFakeTimers()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
  })
  afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  const wait = (ms: number) =>
    act(async () => void (await vi.advanceTimersByTimeAsync(ms)))
  /** What a pointer sends as it comes to `target`. */
  const moveTo = (target: Element) =>
    act(async () => {
      for (const type of ['mouseenter', 'mouseover', 'mousemove'])
        target.dispatchEvent(
          new MouseEvent(type, { bubbles: type !== 'mouseenter' }),
        )
    })
  const open = () => ({
    card: document.querySelector('[data-thread-hover-card]') !== null,
    list: document.querySelector('[data-linked-item] a') !== null,
  })

  function draw(count: number) {
    const items = Array.from({ length: count }, (_, i) => pr(i + 1, 'open'))
    const { pullRequests } = linkedItemBadges(items)
    act(() =>
      root.render(
        <TooltipProvider>
          <SidebarThreadRow {...base} pullRequestBadge={pullRequests} />
        </TooltipProvider>,
      ),
    )
    return {
      row: host.querySelector('[data-row-variant]') as HTMLElement,
      badge: host.querySelector('[data-linked-badge]') as HTMLElement,
    }
  }

  // Relies on `data-base-ui-tooltip-trigger`, which Base UI may rename.
  it.each([1, 2])(
    'are never open together under a pointer (%i linked)',
    async (count) => {
      const { row, badge } = draw(count)
      await moveTo(row)
      await wait(700)
      expect(open()).toEqual({ card: true, list: false })
      await moveTo(badge)
      expect(open().card).toBe(false)
      await wait(700)
      expect(open()).toEqual({ card: false, list: true })
    },
  )

  it.each([1, 2])(
    'nor does the card come first on the way to a badge (%i linked)',
    async (count) => {
      const { row, badge } = draw(count)
      await moveTo(row)
      await wait(300)
      await moveTo(badge)
      await wait(400)
      expect(open().card).toBe(false)
      await wait(300)
      expect(open()).toEqual({ card: false, list: true })
    },
  )

  it.each([1, 2])(
    'nor when the keyboard opened the card (%i linked)',
    async (count) => {
      const { row, badge } = draw(count)
      await act(async () => row.focus())
      await wait(700)
      expect(open().card).toBe(true)
      await moveTo(badge)
      await wait(700)
      expect(open()).toEqual({ card: false, list: true })
    },
  )
})

# Port of T3 Code's model picker: what it can do

Working list, removed before the pull request. Source: pingdotgg/t3code at 72387102edd (MIT,
Copyright (c) 2026 T3 Tools Inc.), read from its code and tests. A box is ticked when it works in
the console with a test or a try written behind it. Everything in this folder came over unchanged
in the first commit, so `git diff` against it shows every change made to it.

## State of the files
Everything is over: no file imports T3 Code's packages any more. `ModelPickerContent.tsx` became
`lib/picker-rows.ts` (what is listed), `ModelPickerList.tsx`, `ModelPickerSectionRow.tsx`,
`ModelPickerProviderNotices.tsx`, `pickerSearchKeys.ts`, `usePickerShortcuts.ts` and the content;
`ProviderModelPicker.tsx` has its inside in `DockedModelPicker.tsx`, for the phone's sheet too.
Wired into the composer, the phone sheet and worker forms by `use-picker-bridge.tsx`;
`e2e/model-picker.spec.ts` tries it in a browser.
A ticked box has a test of the part, not yet a try in the console.

Left out, and why: several windows (iii has none), ChatGPT's data sharing switch, "needs a newer
version" notices (no harness reports one), translations, "Searching project models" (now "Loading
models…"), default models of two agents that iii does not have.
Different from T3 Code on purpose: empty favorites say "No favorites yet" while any harness has
models, where T3 Code lists the harnesses to sign in to; the numbers are hidden under a finger; the
chat's missing model is named instead of showing the first one; the popup is as wide as a phone.
To decide when it is seen in the console: a star moves its row to the top at once, as in T3 Code,
while #2640 keeps rows in place; favorites are listed by harness, not in an order of one's own.

## Trigger (`ProviderModelPicker`)
- [ ] One button: harness logo, model's short name, effort as word or bars, bolt for Fast, workflow icon for Ultracode, context window
- [x] Its name for screen readers says model and options in full
- [x] "Unavailable" badge while the model is missing; the name stays while its harness is off or locked
- [ ] Account badge only when two instances of one harness look the same
- [ ] Long names are cut, narrow composers drop the logo last
- [ ] A shortcut aimed at the open picker moves inside it instead of closing it

## Popup
- [x] Opens above the composer and slides over it when there is little room; one fixed height with the effort docked
- [x] Stays open after a pick, focus goes to the model's level in use, else its first; closes on Escape or outside
- [ ] The page behind does not scroll, in a pop-out window that window's page
- [ ] Touch opens without the on-screen keyboard; tapping a tab does not raise it either
- [x] On a phone the effort is under the list, the height split between them
- [ ] Models are read again on every opening

## Left rail (`ModelPickerSidebar`)
- [x] Favorites, then each harness; indicator slides to the chosen one; + for a provider pinned at the foot
- [x] Opens on the favorites when one can be picked, but on the chat's harness when it is locked, needs setup or its model is unavailable
- [x] A harness that is not ready says why in its tooltip (disabled, unavailable, limited, not ready, with the message)
- [x] One that can be set up stays reachable; one the chat cannot go to is last and says so
- [x] Up and Down walk it, Right goes to the search; shortcuts for the previous and next harness, announced

## List (`ModelPickerContent`, `ModelListRow`)
- [ ] Drawn in part only (thousands of models), fades at the ends, highlighted row scrolled into view
- [x] Favorites first within a harness, then the harness's own order
- [x] Older models behind "Show more" at the end, open from the start when the chat's model is one; a starred one stays in the list
- [x] Models of several backends under collapsible headings with their count, or why one is unavailable; the chat's is open
- [ ] Row: logo, name (full on hover only when cut), check mark, backend, "New", "Unavailable", star, ⌘ number
- [ ] In the favorites the star shows only under the pointer
- [x] A model that cannot be picked says why and takes neither click, Enter nor number
- [x] Setup notice with a button when a harness needs it; notice when models need a newer version of it
- [x] "No favorites yet", "No models found", "Searching project models..."
- [ ] Shift-click or Shift+Enter picks several models (needs the start of several chats, later)

## Search and keys
- [x] Over all harnesses; name, short name, backend, harness and id; accents; letters left out; exact name first, newest first, favorites raised (`modelSearch.test.ts`)
- [x] The popup keeps its height while searching; the rail hides
- [x] ⌘1 to ⌘9 over the rows that can be picked; not on key repeat, not while composing text, not under the command palette
- [x] Left in the empty search goes to the rail, Right at the end to the effort (picking the marked model first), Shift+Tab to the rail
- [x] Keys of an input method neither pick nor close

## Options (`ComposerModelEffort`, `TraitsPicker`, `lib/model`, `lib/modelTraits`)
- [x] Drawn from a list of choices and switches; the picker knows none of them by name except where they sit
- [x] Effort levels as rows, the default marked, description in a tooltip; a letter jumps to a level; Up and Down
- [ ] Every other choice (agent's mode, context window) as one row with a menu beside it; switches in place
- [x] Footer: speed (Standard, Fast, Ultrafast) and Ultracode
- Footer: permissions. Left out, iii has a permissions picker of its own beside the model
- [ ] Not wired, no worker lists it: "Ultrathink" in the prompt shows as the level and locks the levels when it stands in the text
- [x] An unavailable model shows what was chosen, unchangeable
- [x] "No effort levels"
- [ ] A value the agent reported is shown when nothing was chosen, and never sent
- [ ] Only what was chosen is sent; an old Ultracode effort becomes Extra High with Ultracode
- [ ] Shortcut steps through the levels without opening
- [ ] Effort as word or bars is a setting

## iii's side
- [x] Harness catalogue and each harness's models → `ProviderInstanceEntry` and `modelOptionsByInstance`
- [ ] `option_descriptors` of a model row → descriptors; picks → `options.model_options` (iii-hq/workers#2686); `legacy` → `isLegacy`
- [ ] An agent's mode (`role: "mode"`) goes to the agent through `options::set`, never into `model_options`: that fails the turn (`lib/iii-options.ts` takes it out, not wired yet)
- [ ] A send carries only options the current model lists: iii refuses any other (`modelOptionsForSend`, not wired yet)
- [ ] In a side chat the options are its conversation's, or the send is refused
- [x] Rows without `option_descriptors` (older router): effort and speeds from the old fields
- [x] Favorites with harness and model from `lib/pinned-models` (#2640)
- [ ] Picking another harness runs the handover, said before the click; picked model and options go along
- [ ] Agent profile sets the model: said in the picker; a running turn: said too
- [ ] The context check of a started iii chat: nothing else is taken while it runs
- [x] iii's own providers: setup, xAI's notice, add a provider
- [ ] The Automatic choice of worker forms; quick edit; the new chat dialog; the phone's settings sheet
- [x] "Manage models" removed
- [x] Hiding a model: in the provider's settings, and per harness in Settings › Harnesses
- [ ] MIT notice in `ade/NOTICE`; no name or logo of T3 Code
- [ ] Nothing that changes by itself is read while drawing (React Compiler, #2637)
- [ ] Every file under 500 lines

## Cases found on the picker built before
- [x] Enter right after opening does not move the chat to a model nobody chose
- [ ] The effort comes back after a look at another model
- [ ] A second pick during the context check is not lost without a word
- [x] A slow or broken harness holds back only its own tab
- [x] A provider without a key cannot be picked through a favorite
- [ ] A late answer does not close a picker that was opened again
- [ ] The popup does not slide when the button's label changes

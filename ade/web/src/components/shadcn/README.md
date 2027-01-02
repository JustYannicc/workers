# Shared shadcn components

These components pair the console’s shadcn styles with UI SDK behaviour.
Use them directly in console screens. `components/ui` combines them into page
shells, tree rows and adaptive sheets, and preserves existing worker props.
Worker pages import the shared components from `@iii-dev/console-ui`.

For a missing control, follow a neighbouring component. Import the primitive
from its `@ui-sdk/react` component entry and keep the styles here. Preserve
the existing slots, worker CSS scope and keyboard behaviour. Test the
control in a dialog too if it opens a popup. The shadcn CLI preset in
`components.json` describes the original look. Regenerating a file would
overwrite the console’s adaptations.

- The semantic variables these components read (`--background`,
  `--popover`, `--primary`, `--muted`, `--border`, `--ring`, `--radius`,
  the shadow and tracking scales) ARE the design system: they are defined
  at the top of `src/index.css` in oklch, light on `:root` and dark on
  `.dark` / `[data-theme="dark"]`. Every console token (`--color-ink`,
  `--color-surface`, `--color-edge`, …) is an alias onto one of them.
- Fonts and radius come from the same variables: Inter (`--font-sans`),
  Geist Mono (`--font-mono`), `--radius: 0.9rem` with the sm/md/lg/xl steps
  off it.
- One deliberate difference from stock shadcn: `--color-accent` is the
  console's primary fill (live state, gauges, primary actions), not the
  hover tint. Hover washes use `muted` (`theme-hover-conformance.test.ts`).
- A component that needs a console behaviour (a worker's CSS scope on a
  portal, a panel as the collision boundary) gets it here, in the vendored
  copy, with a comment saying why.

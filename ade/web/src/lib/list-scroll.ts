// Keep the highlighted item in view without scrolling the page or dialog
// around its list. TypeScript's DOM types don't yet include container.
export const revealListItem = {
  block: 'nearest',
  inline: 'nearest',
  container: 'nearest',
} as const

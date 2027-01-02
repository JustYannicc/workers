// jsdom has no scrolling or running CSS transitions. UI SDK checks the
// animations of both the backdrop and the content at dismissal.
if (typeof Element !== 'undefined') {
  Element.prototype.scrollIntoView ??= () => {}
  Element.prototype.getAnimations ??= () => []
}

// Without the Popover API the SDK falls back to document.body, moving
// nested controls out of their dialog and the worker's CSS scope.
if (typeof HTMLElement !== 'undefined') {
  HTMLElement.prototype.showPopover ??= () => {}
  HTMLElement.prototype.hidePopover ??= () => {}
}

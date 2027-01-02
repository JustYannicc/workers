// jsdom has no scrolling or running CSS transitions. UI SDK checks the
// animations of both the backdrop and the content at dismissal.
if (typeof Element !== 'undefined') {
  Element.prototype.scrollIntoView ??= () => {}
  Element.prototype.getAnimations ??= () => []
}

function moveTo(parent: HTMLElement, node: HTMLElement) {
  // Moving a node takes the focus out of it.
  const focused = node.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
  parent.appendChild(node);
  focused?.focus({ preventScroll: true });
  return { destroy() { node.remove(); } };
}

/** Moves a node to `document.body`, so a fixed overlay is never clipped or offset by a transformed ancestor. */
export function portal(node: HTMLElement) {
  return moveTo(node.ownerDocument.body, node);
}

/**
 * Moves a dialog to the window's root element, which carries the theme's colors and fonts. Opened from a panel with
 * `backdrop-filter` or `transform`, as Settings is, a fixed dialog would cover the panel instead of the window.
 */
export function windowPortal(node: HTMLElement) {
  return moveTo(node.closest<HTMLElement>("[data-appearance]") ?? node.ownerDocument.body, node);
}

/**
 * Computes the next open pane list (up to 3 side-by-side panes) when opening `targetId`
 * alongside `sourceId` without replacing the pane where the user triggered the action.
 */
export function openPaneAlongside(
  paneIds: readonly string[],
  targetId: string,
  sourceId?: string | null,
): string[] {
  const unique = paneIds.filter((id, index) => Boolean(id) && paneIds.indexOf(id) === index).slice(0, 3);
  if (!targetId) return unique;
  if (unique.includes(targetId)) return unique;
  if (unique.length === 0) return [targetId];

  const sourceIndex = sourceId ? unique.indexOf(sourceId) : -1;
  if (unique.length < 3) {
    const insertAt = sourceIndex >= 0 ? sourceIndex + 1 : unique.length;
    const next = [...unique];
    next.splice(insertAt, 0, targetId);
    return next;
  }

  // Already at the 3-pane cap: preserve the source pane and open target immediately beside it.
  const next = [...unique];
  if (sourceIndex === 0) next[1] = targetId;
  else if (sourceIndex === 1) next[2] = targetId;
  else if (sourceIndex === 2) next[1] = targetId;
  else next[2] = targetId;
  return next;
}

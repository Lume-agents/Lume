/** What Android's back button closes before the screens themselves: the last sheet opened comes first. */
const open: (() => void)[] = [];

/** Registers how to close something; returns how to forget it. */
export function onBack(close: () => void): () => void {
  open.push(close);
  return () => {
    const index = open.lastIndexOf(close);
    if (index >= 0) open.splice(index, 1);
  };
}

/** Closes the last thing opened. False when there is nothing over the screen. */
export function goBack(): boolean {
  const close = open.at(-1);
  close?.();
  return Boolean(close);
}

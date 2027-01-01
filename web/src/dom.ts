export function byId<T extends HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}

/** Writes text to the page only when it changes. */
export function setText(element: HTMLElement, text: string): void {
  if (element.textContent !== text) element.textContent = text;
}

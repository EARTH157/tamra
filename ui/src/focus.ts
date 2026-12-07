/** Put the cursor in the question box; false when there is none to focus (Settings, first run). */
export function focusComposer(): boolean {
  const box = document.querySelector<HTMLTextAreaElement>(".composer-card textarea");
  if (!box || box.disabled) return false;
  box.focus();
  return true;
}

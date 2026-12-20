<script module lang="ts">
  /** Open dialogs, the topmost last. */
  const stack: HTMLDialogElement[] = [];
  let toasts: Element | null | undefined;

  // A modal dialog covers the rest of the page and makes it inert, toasts
  // included, so the toasts move into the topmost dialog while one is open.
  function placeToasts() {
    const home = document.getElementById("toasts");
    toasts ??= home?.firstElementChild;
    const parent = stack.at(-1) ?? home;
    if (toasts && parent) parent.append(toasts);
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLDialogAttributes } from "svelte/elements";
  import { overlay } from "$lib/motion";

  let {
    onClose,
    closeOnBackdrop = true,
    class: layout = "",
    children,
    ...attributes
  }: HTMLDialogAttributes & {
    /** Escape, a click on the scrim, or a control in the panel asks to close. */
    onClose: () => void;
    closeOnBackdrop?: boolean;
    /** Lays the panel out on the scrim; a `bg-` class recolours the scrim. */
    class?: string;
    children: Snippet;
  } = $props();

  let dialog: HTMLDialogElement | undefined;
  let opener: Element | null = null;

  function show(node: HTMLDialogElement) {
    dialog = node;
    opener = document.activeElement;
    node.showModal();
    stack.push(node);
    placeToasts();
    return hide;
  }

  /** Hands the page back, and focus to the control that opened the dialog. */
  function hide() {
    if (!dialog || !stack.includes(dialog)) return;
    stack.splice(stack.indexOf(dialog), 1);
    dialog.close();
    placeToasts();
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
  }

  // The page answers again as soon as the fade-out starts.
  function fadeOut(node: Element) {
    hide();
    return overlay(node);
  }
</script>

<dialog
  class="fixed inset-0 z-50 block size-full max-h-none max-w-none bg-transparent text-ink backdrop:bg-transparent"
  {...attributes}
  {@attach show}
  onkeydown={(event) => {
    // Escape belongs to the dialog, not to window handlers behind it.
    if (event.key === "Escape") event.stopPropagation();
  }}
  oncancel={(event) => {
    event.preventDefault();
    onClose();
  }}
>
  <div
    class="scrim flex size-full {layout}"
    role="presentation"
    onclick={(event) => closeOnBackdrop && event.target === event.currentTarget && onClose()}
    in:overlay
    out:fadeOut
  >
    {@render children()}
  </div>
</dialog>

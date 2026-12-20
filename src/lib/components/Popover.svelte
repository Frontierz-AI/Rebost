<script lang="ts">
  import type { Snippet } from "svelte";
  import Modal from "./Modal.svelte";

  let {
    onClose,
    children,
    ...attributes
  }: { id?: string; "aria-label": string; onClose: () => void; children: Snippet } = $props();

  // The dialog leaves the page's layout, so the panel is laid out on a copy of
  // the box of the element the popover is written in, as if it were still there.
  function overParent(box: HTMLElement) {
    const parent = box.closest("dialog")!.parentElement!;
    function place() {
      const { top, left, width, height } = parent.getBoundingClientRect();
      Object.assign(box.style, {
        top: `${top}px`,
        left: `${left}px`,
        width: `${width}px`,
        height: `${height}px`,
      });
    }
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }
</script>

<Modal class="bg-transparent" {onClose} {...attributes}>
  <div class="absolute" {@attach overParent}>
    {@render children()}
  </div>
</Modal>

/** @vitest-environment jsdom */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import Modal from "./components/Modal.svelte";

const children = createRawSnippet(() => ({ render: () => "<button>Inside</button>" }));

beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({ matches: true }));
});
afterEach(() => {
  document.body.replaceChildren();
  vi.unstubAllGlobals();
});

function open() {
  const opener = document.body.appendChild(document.createElement("button"));
  opener.focus();
  const onClose = vi.fn();
  const modal = mount(Modal, {
    target: document.body,
    props: { onClose, children, "aria-label": "Test" },
  });
  flushSync();
  return { opener, onClose, modal, dialog: document.querySelector("dialog")! };
}

it("closes on Escape through the cancel event, which window handlers do not see", () => {
  const { onClose, modal, dialog } = open();
  expect(dialog.hasAttribute("open")).toBe(true);
  const onWindowKey = vi.fn();
  window.addEventListener("keydown", onWindowKey);
  dialog
    .querySelector("button")!
    .dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  window.removeEventListener("keydown", onWindowKey);
  expect(onWindowKey).not.toHaveBeenCalled();
  const cancel = new Event("cancel", { cancelable: true });
  dialog.dispatchEvent(cancel);
  expect(cancel.defaultPrevented).toBe(true);
  expect(onClose).toHaveBeenCalledOnce();
  unmount(modal);
});

it("closes on a click on the scrim, not in the panel", () => {
  const { onClose, modal, dialog } = open();
  dialog.querySelector("button")!.click();
  expect(onClose).not.toHaveBeenCalled();
  dialog.querySelector<HTMLElement>(".scrim")!.click();
  expect(onClose).toHaveBeenCalledOnce();
  unmount(modal);
});

it("returns focus to the control that opened it", () => {
  const { opener, modal, dialog } = open();
  dialog.querySelector("button")!.focus();
  unmount(modal);
  expect(dialog.hasAttribute("open")).toBe(false);
  expect(document.activeElement).toBe(opener);
});

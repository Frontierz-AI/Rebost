// jsdom has no modal dialogs: opening and closing one only sets its attribute.
if (typeof HTMLDialogElement !== "undefined") {
  HTMLDialogElement.prototype.showModal = function () {
    this.toggleAttribute("open", true);
  };
  HTMLDialogElement.prototype.close = function () {
    this.toggleAttribute("open", false);
  };
}

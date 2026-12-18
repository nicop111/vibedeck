let el: HTMLElement | null = null;

/** Tooltip on hover and keyboard focus. */
export function tip(node: HTMLElement | SVGElement, text: string) {
  const show = () => {
    hide();
    if (!text) return;
    el = document.createElement("div");
    el.className = "vd-tip";
    el.textContent = text;
    el.setAttribute("role", "tooltip");
    Object.assign(el.style, {
      position: "fixed",
      zIndex: "100",
      padding: "5px 9px",
      borderRadius: "6px",
      background: "var(--ink)",
      color: "var(--page)",
      fontSize: "12.5px",
      pointerEvents: "none",
      maxWidth: "320px",
      whiteSpace: "pre-line",
    });
    // Inside an open dialog, or it would be hidden behind it.
    (node.closest("dialog") ?? document.body).append(el);
    const r = node.getBoundingClientRect();
    const t = el.getBoundingClientRect();
    el.style.left = `${Math.max(6, Math.min(innerWidth - t.width - 6, r.left + r.width / 2 - t.width / 2))}px`;
    el.style.top = r.top > t.height + 12 ? `${r.top - t.height - 6}px` : `${r.bottom + 6}px`;
  };
  const hide = () => {
    el?.remove();
    el = null;
  };
  node.addEventListener("pointerenter", show as EventListener);
  node.addEventListener("pointerleave", hide);
  node.addEventListener("focus", show as EventListener);
  node.addEventListener("blur", hide);
  node.addEventListener("click", hide);
  return {
    update(t: string) {
      text = t;
    },
    destroy: hide,
  };
}

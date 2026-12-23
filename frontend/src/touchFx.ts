import type React from "react";

/**
 * Zero-reflow tactile feedback: CSS `.glass-press:active` handles compositor-only
 * spring compression at 60-120fps without DOM creation or synchronous layout reads.
 */
export function triggerGlassRipple(_e?: React.PointerEvent<HTMLElement>) {
  // No-op on DOM to avoid forced reflows (`getBoundingClientRect` + `appendChild`) on mobile taps.
}

let glareRaf = 0;

/**
 * Updates optical surface glare coordinates strictly for desktop mouse hover,
 * throttled to 1 rAF per frame and skipped completely on touch devices.
 */
export function updateGlassGlare(e: React.PointerEvent<HTMLElement>) {
  if (e.pointerType !== "mouse") return;
  const el = e.currentTarget;
  if (!el || glareRaf) return;
  const clientX = e.clientX;
  const clientY = e.clientY;
  glareRaf = window.requestAnimationFrame(() => {
    glareRaf = 0;
    const rect = el.getBoundingClientRect();
    el.style.setProperty("--mx", `${Math.round(clientX - rect.left)}px`);
    el.style.setProperty("--my", `${Math.round(clientY - rect.top)}px`);
  });
}

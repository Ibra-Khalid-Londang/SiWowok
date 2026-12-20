import type React from "react";

const REDUCED_MOTION_QUERY =
  typeof window !== "undefined" && window.matchMedia
    ? window.matchMedia("(prefers-reduced-motion: reduce)")
    : null;

/**
 * Emits a tactile translucent liquid ripple wave at the exact tap/click coordinate,
 * paired with a subtle micro-haptic vibration on supported mobile devices.
 */
export function triggerGlassRipple(e: React.PointerEvent<HTMLElement>) {
  const el = e.currentTarget;
  if (!el) return;

  try {
    if (typeof navigator !== "undefined" && "vibrate" in navigator) {
      navigator.vibrate(8);
    }
  } catch {
    // Ignore unsupported or blocked haptics
  }

  if (REDUCED_MOTION_QUERY?.matches) return;

  const rect = el.getBoundingClientRect();
  const size = Math.max(rect.width, rect.height) * 1.6;
  const x = e.clientX - rect.left;
  const y = e.clientY - rect.top;

  const wave = document.createElement("span");
  wave.className = "glass-ripple-wave";
  wave.style.width = `${size}px`;
  wave.style.height = `${size}px`;
  wave.style.left = `${x - size / 2}px`;
  wave.style.top = `${y - size / 2}px`;
  el.appendChild(wave);

  window.setTimeout(() => {
    wave.remove();
  }, 520);
}

/**
 * Updates optical surface glare coordinates directly via CSS variables
 * without triggering React re-renders.
 */
export function updateGlassGlare(e: React.PointerEvent<HTMLElement>) {
  const el = e.currentTarget;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  const x = Math.round(e.clientX - rect.left);
  const y = Math.round(e.clientY - rect.top);
  el.style.setProperty("--mx", `${x}px`);
  el.style.setProperty("--my", `${y}px`);
}

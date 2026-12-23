import React, { useEffect, useId, useMemo, useRef, useState } from "react";
import { triggerGlassRipple } from "./touchFx";

export interface GlassDockItem<T extends string = string> {
  key: T;
  label: string;
  icon: React.ReactNode;
}

/**
 * Computes a smooth sculpted concave-notch capsule path in exact pixels
 * matching the dock's measured width so the cradle never distorts or drifts.
 */
function buildNotchPath(width: number, activeIdx: number): { path: string; cx: number } {
  const W = Math.max(220, Math.round(width));
  const top = 18;
  const bot = 70;
  const R = 24;
  const padX = 16;
  const usable = W - padX * 2;
  const colW = usable / 4;
  const cx = padX + colW * activeIdx + colW / 2;
  const hw = Math.min(34, colW * 0.44);
  const depth = 46;

  const lx = Math.max(R, cx - hw);
  const rx = Math.min(W - R, cx + hw);

  const path =
    `M ${R},${top} ` +
    `L ${lx.toFixed(2)},${top} ` +
    `C ${(lx + hw * 0.38).toFixed(2)},${top} ${(cx - hw * 0.64).toFixed(2)},${depth} ${cx.toFixed(2)},${depth} ` +
    `C ${(cx + hw * 0.64).toFixed(2)},${depth} ${(rx - hw * 0.38).toFixed(2)},${top} ${rx.toFixed(2)},${top} ` +
    `L ${W - R},${top} ` +
    `A ${R},${R} 0 0 1 ${W - R},${bot} ` +
    `L ${R},${bot} ` +
    `A ${R},${R} 0 0 1 ${R},${top} Z`;

  return { path, cx };
}

function GlassDockInner<T extends string>({
  activeTab,
  onSelect,
  items,
}: {
  activeTab: T;
  onSelect: (key: T) => void;
  items: GlassDockItem<T>[];
}) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const [width, setWidth] = useState(350);
  const rimId = useId().replace(/:/g, "");
  const glowId = useId().replace(/:/g, "");

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const update = () => {
      const next = Math.round(el.getBoundingClientRect().width);
      if (next > 0) setWidth(next);
    };
    update();
    if (typeof ResizeObserver !== "undefined") {
      const ro = new ResizeObserver(update);
      ro.observe(el);
      return () => ro.disconnect();
    }
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  const activeIdx = Math.max(
    0,
    items.findIndex((i) => i.key === activeTab)
  );

  const { path, cx } = useMemo(() => buildNotchPath(width, activeIdx), [width, activeIdx]);

  return (
    <nav
      aria-label="Navigasi utama"
      style={{ paddingBottom: "calc(var(--safe-bottom) + 8px)" }}
      className="glass-dock-root md:hidden fixed bottom-0 inset-x-0 z-30 px-3 pointer-events-none"
    >
      {/* Standard optical curved-notch floating dock */}
      <div
        ref={wrapRef}
        className="glass-dock-inner relative mx-auto max-w-[420px] h-[74px] pointer-events-auto"
      >
        {/* Layer 1: Live backdrop refraction clipped cleanly to the concave notch */}
        <div
          className="glass-dock-blur absolute inset-0"
          style={{
            clipPath: `path('${path}')`,
            WebkitClipPath: `path('${path}')`,
          }}
        />

        {/* Layer 2: Optical glass rim stroke & subtle cradle reflection */}
        <svg
          className="absolute inset-0 w-full h-full pointer-events-none overflow-visible"
          viewBox={`0 0 ${width} 74`}
          aria-hidden="true"
        >
          <defs>
            <linearGradient id={rimId} x1="0%" y1="0%" x2="0%" y2="100%">
              <stop offset="0%" stopColor="var(--dock-rim-top)" />
              <stop offset="50%" stopColor="var(--dock-rim-mid)" />
              <stop offset="100%" stopColor="var(--dock-rim-bot)" />
            </linearGradient>
            <radialGradient id={glowId} cx="50%" cy="50%" r="50%">
              <stop offset="0%" stopColor="var(--dock-cradle-glow)" />
              <stop offset="100%" stopColor="transparent" />
            </radialGradient>
          </defs>
          <ellipse cx={cx} cy={38} rx={36} ry={16} fill={`url(#${glowId})`} />
          <path
            d={path}
            fill="none"
            stroke={`url(#${rimId})`}
            strokeWidth="1.25"
          />
        </svg>

        {/* Layer 3: Floating illuminated Liquid Glass orb with GPU transform glide */}
        <div
          className="glass-dock-orb absolute top-[-4px] w-[46px] h-[46px] rounded-full flex items-center justify-center pointer-events-none overflow-hidden"
          style={{ transform: `translate3d(${cx}px, 0, 0) translateX(-50%)` }}
          aria-hidden="true"
        >
          <span className="absolute top-[2px] inset-x-[6px] h-[15px] rounded-full bg-gradient-to-b from-white/55 to-transparent pointer-events-none" />
          <span className="relative z-10">{items[activeIdx]?.icon}</span>
        </div>

        {/* Layer 4: 4 accessible touch buttons */}
        <div className="absolute left-0 right-0 top-[15px] h-[48px] px-4 grid grid-cols-4 items-center">
          {items.map((item, idx) => {
            const isActive = idx === activeIdx;
            return (
              <button
                key={item.key}
                type="button"
                aria-label={item.label}
                aria-current={isActive ? "page" : undefined}
                onPointerDown={triggerGlassRipple}
                onClick={() => onSelect(item.key)}
                className={`glass-press glass-dock-btn h-full min-h-[48px] rounded-2xl flex flex-col items-center justify-center cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-400 ${
                  isActive ? "is-active" : ""
                }`}
              >
                <span className={isActive ? "opacity-0 scale-75 transition-[opacity,transform] duration-150" : "opacity-90 transition-[opacity,transform] duration-150"}>
                  {item.icon}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Ultra-compact fallback for smartwatches (<= 280px) */}
      <div className="glass-dock-watch hidden pointer-events-auto glass-card rounded-2xl px-1 py-1 grid-cols-4 gap-0.5">
        {items.map((item) => {
          const isActive = item.key === activeTab;
          return (
            <button
              key={item.key}
              type="button"
              aria-label={item.label}
              onClick={() => onSelect(item.key)}
              className={`h-10 rounded-xl flex items-center justify-center ${
                isActive ? "glass-btn-primary text-white" : "text-zinc-400"
              }`}
            >
              {item.icon}
            </button>
          );
        })}
      </div>
    </nav>
  );
}

export const GlassDock = React.memo(GlassDockInner) as typeof GlassDockInner;

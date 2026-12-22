import React, { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  Calendar,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Search,
  X,
} from "lucide-react";
import { triggerGlassRipple } from "./touchFx";

export interface LiquidSelectOption {
  value: string;
  label: string;
  subtitle?: string;
  icon?: React.ReactNode;
  badge?: string;
  accentColor?: string;
}

export interface LiquidGlassSelectProps {
  value: string;
  onChange: (value: string) => void;
  options: LiquidSelectOption[];
  placeholder?: string;
  sheetTitle: string;
  compact?: boolean;
  searchable?: boolean;
  ariaLabel?: string;
  className?: string;
  disabled?: boolean;
}

export function LiquidGlassSelect({
  value,
  onChange,
  options,
  placeholder = "Pilih opsi...",
  sheetTitle,
  compact = false,
  searchable,
  ariaLabel,
  className = "",
  disabled = false,
}: LiquidGlassSelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const selected = useMemo(
    () => options.find((opt) => opt.value === value) || null,
    [options, value]
  );

  const shouldSearch = searchable ?? options.length > 6;

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (opt) =>
        opt.label.toLowerCase().includes(q) ||
        (opt.subtitle && opt.subtitle.toLowerCase().includes(q)) ||
        (opt.badge && opt.badge.toLowerCase().includes(q))
    );
  }, [options, query]);

  const filteredRef = useRef(filtered);
  filteredRef.current = filtered;
  const activeIdxRef = useRef(activeIdx);
  activeIdxRef.current = activeIdx;
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  // Open-only initialization (scroll lock + initial selection index + focus)
  useEffect(() => {
    if (!open) {
      setQuery("");
      return;
    }
    const idx = Math.max(
      0,
      options.findIndex((o) => o.value === value)
    );
    setActiveIdx(idx);
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const t = window.setTimeout(() => {
      if (shouldSearch) searchInputRef.current?.focus();
    }, 60);

    return () => {
      window.clearTimeout(t);
      document.body.style.overflow = prevOverflow;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // Separate capture-phase keyboard listener so Escape NEVER closes parent modal
  // and arrow keys / Enter always operate cleanly on current filtered list.
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(false);
        return;
      }
      const list = filteredRef.current;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIdx((i) => (list.length ? (i + 1) % list.length : 0));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIdx((i) =>
          list.length ? (i - 1 + list.length) % list.length : 0
        );
      } else if (e.key === "Enter") {
        const tag = (document.activeElement?.tagName || "").toUpperCase();
        // Biarkan tombol (mis. tombol Tutup X atau row option) menangani Enter sendiri
        if (tag === "BUTTON") return;
        const chosen = list[activeIdxRef.current] ?? list[0];
        if (chosen) {
          e.preventDefault();
          onChangeRef.current(chosen.value);
          setOpen(false);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open]);

  const handleSelect = (val: string) => {
    onChange(val);
    setOpen(false);
  };

  return (
    <>
      <button
        type="button"
        disabled={disabled}
        aria-label={ariaLabel || sheetTitle}
        aria-haspopup="listbox"
        aria-expanded={open}
        onPointerDown={triggerGlassRipple}
        onClick={() => !disabled && setOpen(true)}
        className={`glass-press glass-inset w-full flex items-center justify-between gap-2 text-left cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:opacity-50 disabled:cursor-not-allowed ${
          compact
            ? "px-3 py-2 rounded-xl min-h-[40px] text-xs sm:text-sm"
            : "px-3.5 py-2.5 rounded-2xl min-h-[46px] text-sm"
        } ${className}`}
      >
        <span className="flex items-center gap-2.5 min-w-0 flex-1">
          {selected?.icon && (
            <span className="shrink-0 flex items-center justify-center">
              {selected.icon}
            </span>
          )}
          <span className="min-w-0 flex-1 flex items-center gap-2">
            <span
              className={`truncate font-semibold ${
                selected
                  ? "text-[#0B0E14] dark:text-[#F4F6FA]"
                  : "text-slate-500 dark:text-slate-400"
              }`}
            >
              {selected ? selected.label : placeholder}
            </span>
            {selected?.badge && !compact && (
              <span className="shrink-0 text-[10px] font-bold px-2 py-0.5 rounded-full bg-blue-500/15 text-blue-600 dark:text-blue-300 border border-blue-500/25">
                {selected.badge}
              </span>
            )}
          </span>
        </span>
        <span className="shrink-0 flex items-center gap-2">
          {selected?.subtitle && !compact && (
            <span className="hidden xs:inline sm:inline text-[11px] font-semibold text-slate-500 dark:text-slate-300 tabular-nums">
              {selected.subtitle}
            </span>
          )}
          <ChevronDown
            className={`w-4 h-4 text-slate-500 dark:text-slate-300 transition-transform duration-200 ${
              open ? "rotate-180" : ""
            }`}
          />
        </span>
      </button>

      {open &&
        createPortal(
          <div
            onClick={() => setOpen(false)}
            className="fixed inset-0 z-[95] bg-slate-950/55 backdrop-blur-md flex items-end sm:items-center justify-center sm:p-4 liquid-backdrop-enter"
            role="presentation"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              role="dialog"
              aria-modal="true"
              aria-label={sheetTitle}
              className="glass-sheet liquid-sheet-enter w-full sm:max-w-md max-h-[82dvh] rounded-t-[30px] sm:rounded-[28px] p-4 sm:p-5 flex flex-col gap-3 overflow-hidden"
            >
              {/* Mobile drag handle */}
              <div
                aria-hidden="true"
                className="sm:hidden w-10 h-1 rounded-full bg-slate-400/50 dark:bg-white/25 mx-auto -mt-1 mb-0.5"
              />

              {/* Header */}
              <div className="flex items-center justify-between gap-3">
                <h3 className="text-base font-bold text-[#0B0E14] dark:text-[#F4F6FA] tracking-tight truncate">
                  {sheetTitle}
                </h3>
                <button
                  type="button"
                  aria-label="Tutup pilihan"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => setOpen(false)}
                  className="glass-press glass-btn w-9 h-9 rounded-full flex items-center justify-center text-slate-600 dark:text-slate-200 shrink-0 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              {/* Optional Search */}
              {shouldSearch && (
                <div className="relative">
                  <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={query}
                    onChange={(e) => {
                      setQuery(e.target.value);
                      setActiveIdx(0);
                    }}
                    placeholder="Cari pilihan..."
                    className="w-full pl-9 pr-3.5 py-2.5 rounded-2xl glass-inset text-sm text-[#0B0E14] dark:text-[#F4F6FA] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                  />
                </div>
              )}

              {/* Option List */}
              <div
                role="listbox"
                aria-label={sheetTitle}
                className="overflow-y-auto overscroll-contain space-y-2 pr-0.5 pb-1"
                style={{ maxHeight: "56dvh" }}
              >
                {filtered.length === 0 ? (
                  <div className="py-8 text-center text-xs text-slate-500 dark:text-slate-400">
                    Tidak ada pilihan yang cocok.
                  </div>
                ) : (
                  filtered.map((opt, idx) => {
                    const isSelected = opt.value === value;
                    const isFocused = idx === activeIdx;
                    return (
                      <button
                        key={opt.value || `empty-${idx}`}
                        type="button"
                        role="option"
                        aria-selected={isSelected}
                        onPointerDown={triggerGlassRipple}
                        onClick={() => handleSelect(opt.value)}
                        className={`glass-press w-full min-h-[54px] px-3.5 py-2.5 rounded-2xl flex items-center justify-between gap-3 text-left cursor-pointer border transition-[transform,background-color,border-color,box-shadow] duration-200 ${
                          isSelected
                            ? "bg-blue-500/16 dark:bg-blue-500/22 border-blue-500/45 shadow-[0_6px_20px_-6px_rgba(37,99,235,0.42),inset_0_1px_0_rgba(255,255,255,0.35)]"
                            : isFocused
                            ? "glass-tile border-white/40 dark:border-white/25"
                            : "glass-tile"
                        }`}
                      >
                        <div className="flex items-center gap-3 min-w-0 flex-1">
                          {opt.icon && (
                            <span className="shrink-0 flex items-center justify-center">
                              {opt.icon}
                            </span>
                          )}
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2 min-w-0">
                              <span className="text-sm font-semibold text-[#0B0E14] dark:text-[#F4F6FA] truncate">
                                {opt.label}
                              </span>
                              {opt.badge && (
                                <span className="shrink-0 text-[10px] font-bold px-2 py-0.5 rounded-full bg-blue-500/15 text-blue-600 dark:text-blue-300 border border-blue-500/25">
                                  {opt.badge}
                                </span>
                              )}
                            </div>
                            {opt.subtitle && (
                              <div className="text-xs text-slate-500 dark:text-slate-300/80 tabular-nums truncate mt-0.5">
                                {opt.subtitle}
                              </div>
                            )}
                          </div>
                        </div>
                        <span
                          className={`shrink-0 w-6 h-6 rounded-full flex items-center justify-center transition-[transform,background-color,border-color] duration-200 ${
                            isSelected
                              ? "glass-btn-primary scale-100"
                              : "border border-slate-400/40 dark:border-white/25 scale-90 opacity-60"
                          }`}
                        >
                          {isSelected && <Check className="w-3.5 h-3.5 text-white" />}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>
            </div>
          </div>,
          document.body
        )}
    </>
  );
}

const MONTH_NAMES_ID = [
  "Januari",
  "Februari",
  "Maret",
  "April",
  "Mei",
  "Juni",
  "Juli",
  "Agustus",
  "September",
  "Oktober",
  "November",
  "Desember",
];

const SHORT_MONTHS_ID = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "Mei",
  "Jun",
  "Jul",
  "Agu",
  "Sep",
  "Okt",
  "Nov",
  "Des",
];

const DAY_HEADERS_ID = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

function formatIsoDate(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function parseIsoDate(iso: string): Date {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso || "");
  if (!match) return new Date();
  return new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
}

function formatDateLabelId(iso: string): string {
  const d = parseIsoDate(iso);
  return `${d.getDate()} ${SHORT_MONTHS_ID[d.getMonth()]} ${d.getFullYear()}`;
}

export function LiquidGlassDatePicker({
  value,
  onChange,
  sheetTitle = "Pilih Tanggal",
  ariaLabel = "Tanggal transaksi",
}: {
  value: string;
  onChange: (isoDate: string) => void;
  sheetTitle?: string;
  ariaLabel?: string;
}) {
  const [open, setOpen] = useState(false);
  const selectedDate = useMemo(() => parseIsoDate(value), [value]);
  const [viewYear, setViewYear] = useState(selectedDate.getFullYear());
  const [viewMonth, setViewMonth] = useState(selectedDate.getMonth());

  useEffect(() => {
    if (!open) return;
    const d = parseIsoDate(value);
    setViewYear(d.getFullYear());
    setViewMonth(d.getMonth());
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      document.body.style.overflow = prevOverflow;
    };
  }, [open, value]);

  const calendarCells = useMemo(() => {
    const first = new Date(viewYear, viewMonth, 1);
    const startWeekday = (first.getDay() + 6) % 7; // Monday = 0
    const daysInMonth = new Date(viewYear, viewMonth + 1, 0).getDate();
    const cells: Array<number | null> = [];
    for (let i = 0; i < startWeekday; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) cells.push(d);
    return cells;
  }, [viewYear, viewMonth]);

  const todayIso = formatIsoDate(new Date());
  const yesterday = new Date();
  yesterday.setDate(yesterday.getDate() - 1);
  const yesterdayIso = formatIsoDate(yesterday);

  const shiftMonth = (delta: number) => {
    const next = new Date(viewYear, viewMonth + delta, 1);
    setViewYear(next.getFullYear());
    setViewMonth(next.getMonth());
  };

  const pickDay = (day: number) => {
    onChange(formatIsoDate(new Date(viewYear, viewMonth, day)));
    setOpen(false);
  };

  return (
    <>
      <button
        type="button"
        aria-label={ariaLabel}
        onPointerDown={triggerGlassRipple}
        onClick={() => setOpen(true)}
        className="glass-press glass-inset w-full px-3.5 py-2.5 rounded-2xl min-h-[46px] flex items-center justify-between gap-2 text-sm font-semibold text-[#0B0E14] dark:text-[#F4F6FA] tabular-nums cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
      >
        <span className="truncate">{formatDateLabelId(value)}</span>
        <Calendar className="w-4 h-4 text-slate-500 dark:text-slate-300 shrink-0" />
      </button>

      {open &&
        createPortal(
          <div
            onClick={() => setOpen(false)}
            className="fixed inset-0 z-[95] bg-slate-950/55 backdrop-blur-md flex items-end sm:items-center justify-center sm:p-4 liquid-backdrop-enter"
            role="presentation"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              role="dialog"
              aria-modal="true"
              aria-label={sheetTitle}
              className="glass-sheet liquid-sheet-enter w-full sm:max-w-sm rounded-t-[30px] sm:rounded-[28px] p-4 sm:p-5 space-y-3.5"
            >
              <div
                aria-hidden="true"
                className="sm:hidden w-10 h-1 rounded-full bg-slate-400/50 dark:bg-white/25 mx-auto -mt-1"
              />

              <div className="flex items-center justify-between gap-2">
                <h3 className="text-base font-bold text-[#0B0E14] dark:text-[#F4F6FA]">
                  {sheetTitle}
                </h3>
                <button
                  type="button"
                  aria-label="Tutup kalender"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => setOpen(false)}
                  className="glass-press glass-btn w-9 h-9 rounded-full flex items-center justify-center text-slate-600 dark:text-slate-200 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              {/* Quick pills */}
              <div className="flex gap-2">
                {[
                  { label: "Hari Ini", iso: todayIso },
                  { label: "Kemarin", iso: yesterdayIso },
                ].map((preset) => {
                  const active = value === preset.iso;
                  return (
                    <button
                      key={preset.iso}
                      type="button"
                      onPointerDown={triggerGlassRipple}
                      onClick={() => {
                        onChange(preset.iso);
                        setOpen(false);
                      }}
                      className={`glass-press flex-1 min-h-[38px] rounded-xl text-xs font-bold cursor-pointer ${
                        active
                          ? "glass-btn-primary"
                          : "glass-btn text-[#0B0E14] dark:text-slate-200"
                      }`}
                    >
                      {preset.label}
                    </button>
                  );
                })}
              </div>

              {/* Month nav */}
              <div className="flex items-center justify-between gap-2 px-1">
                <button
                  type="button"
                  aria-label="Bulan sebelumnya"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => shiftMonth(-1)}
                  className="glass-press glass-btn w-9 h-9 rounded-xl flex items-center justify-center text-[#0B0E14] dark:text-slate-200 cursor-pointer"
                >
                  <ChevronLeft className="w-4 h-4" />
                </button>
                <div className="text-sm font-bold text-[#0B0E14] dark:text-[#F4F6FA] tabular-nums">
                  {MONTH_NAMES_ID[viewMonth]} {viewYear}
                </div>
                <button
                  type="button"
                  aria-label="Bulan berikutnya"
                  onPointerDown={triggerGlassRipple}
                  onClick={() => shiftMonth(1)}
                  className="glass-press glass-btn w-9 h-9 rounded-xl flex items-center justify-center text-[#0B0E14] dark:text-slate-200 cursor-pointer"
                >
                  <ChevronRight className="w-4 h-4" />
                </button>
              </div>

              {/* Calendar grid */}
              <div className="grid grid-cols-7 gap-1 text-center">
                {DAY_HEADERS_ID.map((dh) => (
                  <div
                    key={dh}
                    className="text-[11px] font-bold text-slate-500 dark:text-slate-400 py-1"
                  >
                    {dh}
                  </div>
                ))}
                {calendarCells.map((day, idx) => {
                  if (day === null) {
                    return <div key={`blank-${idx}`} className="h-9" />;
                  }
                  const iso = formatIsoDate(new Date(viewYear, viewMonth, day));
                  const isSelected = iso === value;
                  const isToday = iso === todayIso;
                  return (
                    <button
                      key={iso}
                      type="button"
                      onPointerDown={triggerGlassRipple}
                      onClick={() => pickDay(day)}
                      className={`glass-press h-9 rounded-xl text-xs font-bold tabular-nums flex items-center justify-center cursor-pointer transition-[transform,background-color,color] duration-150 ${
                        isSelected
                          ? "glass-btn-primary text-white"
                          : isToday
                          ? "border border-blue-500/50 text-blue-600 dark:text-blue-300 bg-blue-500/10"
                          : "text-[#0B0E14] dark:text-slate-200 hover:bg-white/40 dark:hover:bg-white/10"
                      }`}
                    >
                      {day}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>,
          document.body
        )}
    </>
  );
}

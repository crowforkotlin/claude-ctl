import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";
import { IconButton, Input, Spinner } from "../ui";
import { cn } from "../../lib/cn";
import type { DiscoveredModel, ModelList } from "../../lib/config";

export type ModelSuggestions = { kind: "idle" | "loading" }
  | { kind: "ready"; result: ModelList }
  | { kind: "error"; message: string };

const MENU_HEIGHT = 300;

function position(anchor: HTMLElement): CSSProperties {
  const rect = anchor.getBoundingClientRect();
  const margin = 8;
  const gap = 6;
  const before = rect.top - gap - margin;
  const after = window.innerHeight - rect.bottom - gap - margin;
  const above = after < Math.min(before, MENU_HEIGHT);
  const width = Math.min(Math.max(rect.width, 260), window.innerWidth - 2 * margin);
  return {
    left: Math.max(margin, Math.min(rect.left, window.innerWidth - width - margin)), width,
    maxHeight: Math.max(0, Math.min(MENU_HEIGHT, above ? before : after)),
    ...(above ? { bottom: window.innerHeight - rect.top + gap, transformOrigin: "bottom left" } : { top: rect.bottom + gap }),
  };
}

export function ModelIdInput({ value, open, suggestions, canDiscover, taken, onOpen, onClose, onChange, onPick, disabled, zh, hint }: {
  value: string;
  open: boolean;
  suggestions: ModelSuggestions;
  canDiscover: boolean;
  taken: ReadonlySet<string>;
  onOpen: () => void;
  onClose: () => void;
  onChange: (value: string) => void;
  onPick: (model: DiscoveredModel) => void;
  disabled: boolean;
  zh: boolean;
  hint?: string;
}) {
  const id = useId();
  const wrapper = useRef<HTMLDivElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const [filter, setFilter] = useState("");
  const [active, setActive] = useState<string>();
  const [placement, setPlacement] = useState<CSSProperties>();
  const options = useMemo(() => {
    if (suggestions.kind !== "ready") return [];
    const term = filter.trim().toLowerCase();
    return suggestions.result.models.filter((model) =>
      !term || model.id.toLowerCase().includes(term) || model.displayName?.toLowerCase().includes(term));
  }, [filter, suggestions]);
  const activeIndex = options.findIndex((option) => active === option.id && !taken.has(option.id));
  const index = activeIndex >= 0 ? activeIndex : options.findIndex((option) => !taken.has(option.id));
  const optionId = (i: number) => `${id}-option-${i}`;
  const expanded = open && !disabled;

  useLayoutEffect(() => {
    if (expanded && wrapper.current) setPlacement(position(wrapper.current));
  }, [expanded]);

  useEffect(() => {
    if (!expanded) return;
    const outside = (event: Event) => {
      if (event.target instanceof Node && (wrapper.current?.contains(event.target) || popup.current?.contains(event.target))) return;
      onClose();
    };
    const scrolled = (event: Event) => {
      if (event.target instanceof Node && popup.current?.contains(event.target)) return;
      onClose();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("focusin", outside);
    window.addEventListener("scroll", scrolled, true);
    window.addEventListener("resize", scrolled);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("focusin", outside);
      window.removeEventListener("scroll", scrolled, true);
      window.removeEventListener("resize", scrolled);
    };
  }, [expanded, onClose]);

  function show() {
    if (disabled || open) return;
    setFilter("");
    setActive(undefined);
    onOpen();
  }

  function pick(option: DiscoveredModel) {
    if (taken.has(option.id)) return;
    onPick(option);
    onClose();
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!expanded) { show(); return; }
      const step = event.key === "ArrowDown" ? 1 : -1;
      let i = index < 0 ? (step > 0 ? -1 : options.length) : index;
      for (let n = 0; n < options.length; n++) {
        i = (i + step + options.length) % options.length;
        if (taken.has(options[i].id)) continue;
        setActive(options[i].id);
        const item = document.getElementById(optionId(i));
        const menu = popup.current;
        if (item && menu) {
          const bounds = menu.getBoundingClientRect();
          const row = item.getBoundingClientRect();
          if (row.bottom > bounds.bottom) menu.scrollTop += row.bottom - bounds.bottom;
          else if (row.top < bounds.top) menu.scrollTop += row.top - bounds.top;
        }
        return;
      }
    } else if (expanded && event.key === "Enter") {
      event.preventDefault();
      if (index >= 0) pick(options[index]);
      else onClose();
    } else if (expanded && event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    }
  }

  const hintText = hint ?? (zh ? "点开获取网关建议，或直接输入模型 ID。" : "Open for gateway suggestions, or enter a model ID.");
  return (
    <>
      <div ref={wrapper} className="relative">
        <Input mono role="combobox" aria-label={zh ? "模型 ID" : "Model ID"} aria-autocomplete="list" aria-haspopup="listbox"
          aria-expanded={expanded} aria-controls={expanded && placement ? `${id}-list` : undefined}
          aria-activedescendant={expanded && index >= 0 ? optionId(index) : undefined} aria-describedby={`${id}-hint`}
          value={value} disabled={disabled} placeholder={zh ? "输入或选择模型 ID" : "Enter or choose a model ID"}
          maxLength={256} autoComplete="off" spellCheck={false} className="pr-10"
          onFocus={show} onClick={show} onKeyDown={onKeyDown}
          onChange={(event) => {
            show();
            setFilter(event.target.value);
            setActive(undefined);
            onChange(event.target.value);
          }} />
        <IconButton label={expanded ? (zh ? "收起模型建议" : "Close model suggestions") : (zh ? "展开模型建议" : "Open model suggestions")}
          tabIndex={-1} disabled={disabled} className="absolute right-1.5 top-1/2 h-8 w-8 -translate-y-1/2"
          onPointerDown={(event) => event.preventDefault()} onMouseDown={(event) => event.preventDefault()}
          onClick={() => {
            if (expanded) onClose();
            else { show(); wrapper.current?.querySelector("input")?.focus({ preventScroll: true }); }
          }}>
          <ChevronDown size={14} aria-hidden className={cn("transition-transform motion-reduce:transition-none", expanded && "rotate-180")} />
        </IconButton>
      </div>
      <span id={`${id}-hint`} className="text-[11px] leading-snug text-[var(--color-fg-subtle)]">{hintText}</span>
      {expanded && placement && createPortal(
        <div ref={popup} style={placement} className="menu-in glass-strong fixed z-[60] overflow-y-auto overscroll-contain rounded-[var(--radius-md)] p-1.5">
          {suggestions.kind === "loading" && <p role="status" className="flex min-h-10 items-center gap-2 px-3 py-2 text-[12px] text-[var(--color-fg-muted)]">
            <Spinner />{zh ? "正在获取网关模型…" : "Loading gateway models…"}
          </p>}
          {suggestions.kind === "idle" && <p className="px-3 py-2 text-[12px] text-[var(--color-fg-muted)]">{canDiscover ? (zh
            ? "重新打开可获取网关建议。" : "Reopen to request gateway suggestions.") : (zh
            ? "填写网关地址和凭据可加载建议。也可直接输入模型 ID。" : "Set a gateway URL and credential for suggestions, or enter an ID here.")}</p>}
          {suggestions.kind === "error" && <p role="alert" className="px-3 py-2 text-[12px] [overflow-wrap:anywhere] text-[var(--color-fg-muted)]">
            {suggestions.message} {zh ? "可以继续输入，或重新打开重试。" : "Keep typing, or reopen to retry."}
          </p>}
          {suggestions.kind === "ready" && options.length === 0 && <p role="status" className="px-3 py-2 text-[12px] text-[var(--color-fg-muted)]">
            {suggestions.result.models.length ? (zh ? "无匹配建议，可保留输入的 ID。" : "No matches. You can keep the entered ID.")
              : (zh ? "网关未返回可选模型，可直接输入 ID。" : "No models returned. You can enter an ID.")}
          </p>}
          <div id={`${id}-list`} role="listbox" aria-label={zh ? "网关模型建议" : "Gateway model suggestions"} aria-busy={suggestions.kind === "loading"}>
            {options.map((option, i) => {
              const unavailable = taken.has(option.id);
              const selected = option.id === value.trim();
              return (
                <button key={option.id} id={optionId(i)} type="button" tabIndex={-1} role="option" aria-selected={selected} disabled={unavailable}
                  className={cn("flex w-full min-w-0 items-center gap-2 rounded-[var(--radius-sm)] px-3 py-2 text-left text-[12px] transition-colors duration-[var(--dur-short)]",
                    unavailable ? "cursor-not-allowed opacity-40" : "hover:bg-[var(--color-hover)]", i === index && "bg-[var(--color-hover)]", selected && "text-[var(--color-accent)]")}
                  onPointerDown={(event) => event.preventDefault()} onMouseDown={(event) => event.preventDefault()}
                  onPointerMove={() => { if (!unavailable) setActive(option.id); }} onClick={() => pick(option)}>
                  <span className="flex w-4 shrink-0 justify-center">{selected && <Check size={15} aria-hidden />}</span>
                  <span className="min-w-0 flex-1 truncate font-mono" title={option.id}>{option.id}</span>
                  {option.displayName && option.displayName !== option.id && <span className="max-w-[40%] shrink-0 truncate text-[11px] text-[var(--color-fg-subtle)]" title={option.displayName}>{option.displayName}</span>}
                  {unavailable && <span className="shrink-0 text-[11px] text-[var(--color-fg-subtle)]">{zh ? "已添加" : "Added"}</span>}
                </button>
              );
            })}
          </div>
          {suggestions.kind === "ready" && suggestions.result.partial && <p className="px-3 py-2 text-[11px] text-[var(--color-fg-subtle)]">
            {zh ? "仅显示本次返回的部分结果。" : "Partial results from this request."}
          </p>}
        </div>, document.body,
      )}
    </>
  );
}

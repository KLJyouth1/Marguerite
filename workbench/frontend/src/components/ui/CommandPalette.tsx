import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { Icon, type IconName } from './icons';

export interface PaletteItem {
  id: string;
  label: string;
  description: string;
  icon: IconName;
}

interface CommandPaletteProps {
  open: boolean;
  items: PaletteItem[];
  onClose: () => void;
  onSelect: (id: string) => void;
}

/**
 * Spotlight-style command palette (Ctrl/Cmd+K): filter the workbench
 * sections and jump without touching the sidebar. Keyboard first.
 */
export function CommandPalette({ open, items, onClose, onSelect }: CommandPaletteProps): JSX.Element | null {
  const [query, setQuery] = useState('');
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  const filtered = items.filter((item) => {
    const needle = query.trim().toLowerCase();
    if (!needle) return true;
    return `${item.label} ${item.description} ${item.id}`.toLowerCase().includes(needle);
  });

  useEffect(() => {
    if (!open) return;
    setQuery('');
    setActiveIndex(0);
    const timer = window.setTimeout(() => inputRef.current?.focus(), 20);
    return () => window.clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  useEffect(() => {
    const active = listRef.current?.querySelector('.palette__item.is-active');
    active?.scrollIntoView({ block: 'nearest' });
  }, [activeIndex, open]);

  if (!open) return null;

  const choose = (id: string) => {
    onSelect(id);
    onClose();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      onClose();
      return;
    }
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setActiveIndex((index) => (filtered.length === 0 ? 0 : (index + 1) % filtered.length));
      return;
    }
    if (event.key === 'ArrowUp') {
      event.preventDefault();
      setActiveIndex((index) => (filtered.length === 0 ? 0 : (index - 1 + filtered.length) % filtered.length));
      return;
    }
    if (event.key === 'Enter' && filtered.length > 0) {
      event.preventDefault();
      choose(filtered[Math.min(activeIndex, filtered.length - 1)].id);
    }
  };

  const stop = (event: MouseEvent<HTMLDivElement>) => event.stopPropagation();

  return (
    <div className="palette" role="presentation" onMouseDown={onClose}>
      <div
        className="palette__panel"
        role="dialog"
        aria-modal="true"
        aria-label="命令面板"
        onMouseDown={stop}
      >
        <div className="palette__search">
          <Icon name="search" size={17} />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="跳转到工作区…"
            aria-label="搜索工作区"
            spellCheck={false}
          />
          <kbd>Esc</kbd>
        </div>

        <div className="palette__list" ref={listRef} role="listbox" aria-label="工作区">
          {filtered.length === 0 ? (
            <p className="palette__empty">没有匹配的工作区</p>
          ) : (
            filtered.map((item, index) => (
              <button
                key={item.id}
                type="button"
                role="option"
                aria-selected={index === activeIndex}
                className={`palette__item ${index === activeIndex ? 'is-active' : ''}`}
                onMouseEnter={() => setActiveIndex(index)}
                onClick={() => choose(item.id)}
              >
                <span className="palette__icon">
                  <Icon name={item.icon} size={17} />
                </span>
                <span className="palette__text">
                  <strong>{item.label}</strong>
                  <small>{item.description}</small>
                </span>
                <span className="palette__go">{index === activeIndex ? '↵' : ''}</span>
              </button>
            ))
          )}
        </div>

        <div className="palette__foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> 移动</span>
          <span><kbd>↵</kbd> 打开</span>
          <span className="palette__foot-brand">Marguerite Workbench</span>
        </div>
      </div>
    </div>
  );
}

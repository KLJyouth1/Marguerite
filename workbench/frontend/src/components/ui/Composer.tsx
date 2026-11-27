import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Icon } from './icons';

export interface MentionOption {
  token: string;
  label: string;
  hint?: string;
}

interface ComposerProps {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  mentions?: MentionOption[];
  loading?: boolean;
  disabled?: boolean;
  placeholder?: string;
  hint?: string;
  toolbar?: ReactNode;
}

interface MentionState {
  /** Index where the inserted token starts (the `@` when typed, the caret when triggered). */
  start: number;
  /** Caret position at detection time; text between start/end is replaced. */
  end: number;
  query: string;
}

const MAX_HEIGHT = 184;

/**
 * Desktop-style composer: auto-growing prompt, `@` mention completion,
 * Enter to send / Shift+Enter for a newline, and a docked toolbar.
 * Visual language follows the workbench tokens (no glass, no glow).
 */
export function Composer({
  value,
  onChange,
  onSubmit,
  mentions = [],
  loading = false,
  disabled = false,
  placeholder = '描述你要完成的事…',
  hint = 'Enter 发送 · Shift+Enter 换行',
  toolbar,
}: ComposerProps): JSX.Element {
  const areaRef = useRef<HTMLTextAreaElement | null>(null);
  const [mention, setMention] = useState<MentionState | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);

  const query = mention?.query ?? null;
  const options = mention
    ? mentions.filter((option) => {
        const needle = (query ?? '').toLowerCase();
        return (
          needle.length === 0 ||
          option.token.toLowerCase().includes(needle) ||
          option.label.toLowerCase().includes(needle)
        );
      })
    : [];

  useEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    area.style.height = '0px';
    area.style.height = `${Math.min(MAX_HEIGHT, Math.max(28, area.scrollHeight))}px`;
  }, [value]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  const detectMention = (text: string, caret: number): MentionState | null => {
    const before = text.slice(0, caret);
    const at = before.lastIndexOf('@');
    if (at < 0) return null;
    if (at > 0 && !/[\s\n]/.test(before[at - 1])) return null;
    const fragment = before.slice(at + 1);
    if (/[\s\n]/.test(fragment)) return null;
    return { start: at, end: caret, query: fragment };
  };

  const handleChange = (next: string, caret: number) => {
    onChange(next);
    setMention(detectMention(next, caret));
  };

  const applyMention = (option: MentionOption) => {
    if (!mention) return;
    const next = `${value.slice(0, mention.start)}@${option.token} ${value.slice(mention.end)}`;
    onChange(next);
    setMention(null);
    const caret = mention.start + option.token.length + 2;
    requestAnimationFrame(() => {
      const area = areaRef.current;
      if (!area) return;
      area.focus();
      area.setSelectionRange(caret, caret);
    });
  };

  const openMentions = () => {
    const area = areaRef.current;
    const caret = area?.selectionStart ?? value.length;
    setMention({ start: caret, end: caret, query: '' });
    area?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return;

    if (mention && options.length > 0) {
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        setActiveIndex((index) => (index + 1) % options.length);
        return;
      }
      if (event.key === 'ArrowUp') {
        event.preventDefault();
        setActiveIndex((index) => (index - 1 + options.length) % options.length);
        return;
      }
      if (event.key === 'Enter' || event.key === 'Tab') {
        event.preventDefault();
        applyMention(options[Math.min(activeIndex, options.length - 1)]);
        return;
      }
      if (event.key === 'Escape') {
        event.preventDefault();
        setMention(null);
        return;
      }
    }

    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      if (!disabled && !loading) onSubmit();
    }
  };

  const canSend = value.trim().length > 0 && !disabled && !loading;

  return (
    <div
      className={`composer ${loading ? 'composer--busy' : ''}`}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setMention(null);
      }}
    >
      {mention && options.length > 0 ? (
        <div className="composer__mentions" role="listbox" aria-label="引用专家团">
          <div className="composer__mentions-head">引用专家团</div>
          {options.map((option, index) => (
            <button
              key={option.token}
              type="button"
              role="option"
              aria-selected={index === activeIndex}
              className={`composer__mention ${index === activeIndex ? 'is-active' : ''}`}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => applyMention(option)}
            >
              <span className="composer__mention-mark">@</span>
              <span className="composer__mention-text">
                <strong>{option.label}</strong>
                {option.hint ? <small>{option.hint}</small> : null}
              </span>
              <kbd>{option.token}</kbd>
            </button>
          ))}
          <div className="composer__mentions-foot">
            <kbd>↑</kbd>
            <kbd>↓</kbd>
            <span>选择</span>
            <kbd>Enter</kbd>
            <span>插入</span>
          </div>
        </div>
      ) : null}

      <textarea
        ref={areaRef}
        className="composer__input"
        value={value}
        rows={1}
        placeholder={placeholder}
        aria-label="输入消息"
        spellCheck={false}
        onChange={(event) => handleChange(event.currentTarget.value, event.currentTarget.selectionStart ?? 0)}
        onKeyDown={handleKeyDown}
      />

      <div className="composer__bar">
        <div className="composer__tools">
          {toolbar}
          <button
            type="button"
            className="composer__tool"
            onMouseDown={(event) => event.preventDefault()}
            onClick={openMentions}
            disabled={mentions.length === 0}
            title="引用专家团"
          >
            <Icon name="at" size={14} />
            <span>引用</span>
          </button>
        </div>
        <div className="composer__actions">
          <span className="composer__hint">{hint}</span>
          <button
            type="button"
            className="composer__submit"
            onClick={onSubmit}
            disabled={!canSend}
            aria-label={loading ? '正在分析' : '发送'}
            title={loading ? '正在分析，请稍候' : '发送'}
          >
            <Icon name="arrowUp" size={17} />
          </button>
        </div>
      </div>
    </div>
  );
}

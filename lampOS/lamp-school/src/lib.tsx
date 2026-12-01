// The small pieces every part of the page is built from: its icons, its buttons, and the lamp's words shown as written.

import type { ButtonHTMLAttributes, ReactNode } from 'react';

// ------------------------------------------------------------------ icons
// Drawn on a 20-unit square with one stroke weight, so they sit with the type.
const paths: Record<string, ReactNode> = {
  plus: <path d="M10 4v12M4 10h12" />,
  send: <path d="M4 10h11M11 5l5 5-5 5" />,
  chat: <path d="M4 5.5h12v8H9l-3.5 3v-3H4z" />,
  play: <path d="M7 5l8 5-8 5z" />,
  check: <path d="M4.5 10.5l3.5 3.5 7.5-8" />,
  x: <path d="M5 5l10 10M15 5L5 15" />,
  warn: <><path d="M10 3.5l7 12.5H3z" /><path d="M10 8.5v3.5M10 14.2v.3" /></>,
  speaker: <><path d="M4 8h3l4-3.5v11L7 12H4z" /><path d="M14 7.5a3.5 3.5 0 0 1 0 5M16 5.5a6.5 6.5 0 0 1 0 9" /></>,
  quiet: <><path d="M4 8h3l4-3.5v11L7 12H4z" /><path d="M14 8l4 4M18 8l-4 4" /></>,
  down: <path d="M10 4.5v11M5.5 11l4.5 4.5 4.5-4.5" />,
  download: <path d="M10 3.5v9M6 8.5l4 4 4-4M4.5 16h11" />,
  trash: <path d="M4.5 6h11M8 6V4.5h4V6M6 6l.6 10h6.8L14 6M8.5 9v4.5M11.5 9v4.5" />,
  search: <><circle cx="9" cy="9" r="5" /><path d="M13 13l3.5 3.5" /></>,
  chevron: <path d="M5.5 8l4.5 4.5L14.5 8" />,
};

export function Icon({ name, size = 18, className }: { name: string; size?: number; className?: string }) {
  return (
    <svg className={className ? `icon ${className}` : 'icon'} width={size} height={size} viewBox="0 0 20 20" fill="none"
      stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {paths[name]}
    </svg>
  );
}

// ------------------------------------------------------------------ buttons
type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { kind?: 'primary' | 'plain' | 'quiet'; small?: boolean; icon?: string; busy?: boolean };
export function Button({ kind = 'plain', small, icon, busy, children, className, disabled, ...rest }: ButtonProps) {
  return (
    <button {...rest} disabled={disabled || busy} aria-busy={busy || undefined}
      className={`button button-${kind}${small ? ' button-small' : ''}${className ? ' ' + className : ''}`}>
      {busy ? <span className="spinner" aria-hidden="true" /> : icon ? <Icon name={icon} size={small ? 15 : 17} /> : null}
      {children && <span>{children}</span>}
    </button>
  );
}

// ------------------------------------------------------------------ the lamp's words, shown as written
// The lamp writes a little Markdown at most: paragraphs, bold, `code`, a list. Nothing it writes is ever put on the
// page as HTML: every piece becomes an element here.
function inline(text: string, key: string): ReactNode[] {
  const out: ReactNode[] = [];
  const pattern = /(\*\*[^*]+\*\*|`[^`]+`)/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(text))) {
    if (match.index > last) out.push(text.slice(last, match.index));
    const piece = match[0];
    out.push(piece.startsWith('**') ? <strong key={`${key}-${match.index}`}>{piece.slice(2, -2)}</strong>
      : <code key={`${key}-${match.index}`}>{piece.slice(1, -1)}</code>);
    last = match.index + piece.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function Words({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let list: { ordered: boolean; items: string[] } | null = null;
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length) {
      blocks.push(<p key={blocks.length}>{inline(paragraph.join(' '), `p${blocks.length}`)}</p>);
      paragraph = [];
    }
    if (list) {
      const items = list.items.map((item, i) => <li key={i}>{inline(item, `l${blocks.length}-${i}`)}</li>);
      blocks.push(list.ordered ? <ol key={blocks.length}>{items}</ol> : <ul key={blocks.length}>{items}</ul>);
      list = null;
    }
  };
  for (const line of text.split('\n')) {
    const bullet = line.match(/^\s*[-*]\s+(.*)/);
    const numbered = line.match(/^\s*\d+[.)]\s+(.*)/);
    const heading = line.match(/^#{1,4}\s+(.*)/);
    if (bullet || numbered) {
      if (paragraph.length) flush();
      const ordered = Boolean(numbered);
      if (!list || list.ordered !== ordered) {
        flush();
        list = { ordered, items: [] };
      }
      list.items.push((bullet || numbered)![1]);
    } else if (heading) {
      flush();
      blocks.push(<p key={blocks.length} className="words-heading">{inline(heading[1], `h${blocks.length}`)}</p>);
    } else if (!line.trim()) {
      flush();
    } else {
      if (list) flush();
      paragraph.push(line.trim());
    }
  }
  flush();
  return <div className="words">{blocks}</div>;
}

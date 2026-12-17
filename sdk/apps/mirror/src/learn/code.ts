// Colour for the short Python and JavaScript programs Learn shows (Moments' starter code uses it too: keep
// paintCode and the code-* class names stable). It only wraps the text in spans, so copying the
// code (its textContent) gives back exactly what was shown.

const KEYWORDS = new Set([
  'import', 'from', 'as', 'with', 'for', 'in', 'if', 'else', 'elif', 'while', 'def', 'return', 'break', 'continue',
  'not', 'and', 'or', 'True', 'False', 'None', 'lambda', 'const', 'let', 'var', 'await', 'async', 'of', 'function',
  'new', 'true', 'false', 'null', 'try', 'finally', 'catch',
]);

// A comment, a string, a number, a name; everything else stays plain.
const TOKEN = /(#.*|\/\/.*)|("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`(?:[^`\\]|\\.)*`)|(\b\d+(?:\.\d+)?\b)|([A-Za-z_]\w*)/g;

export type Language = 'Python' | 'JavaScript' | 'CLI';

/** Fill `pre` with `source`, coloured. `//` starts a comment in JavaScript, `#` in Python and the shell. */
export function paintCode(pre: HTMLElement, source: string, language: Language) {
  const out = document.createDocumentFragment();
  let at = 0;
  const plain = (end: number) => { if (end > at) out.append(source.slice(at, end)); };
  for (const match of source.matchAll(TOKEN)) {
    const [text, comment, string, number, name] = match;
    const start = match.index!;
    let kind = '';
    if (comment) kind = (comment.startsWith('#') ? language !== 'JavaScript' : language === 'JavaScript') ? 'comment' : '';
    else if (string) kind = 'string';
    else if (number) kind = 'number';
    else if (name && KEYWORDS.has(name)) kind = 'keyword';
    else if (name && source[start + name.length] === '(') kind = 'call';
    if (!kind) continue;
    plain(start);
    const span = document.createElement('span');
    span.className = `code-${kind}`;
    span.textContent = text;
    out.append(span);
    at = start + text.length;
  }
  plain(source.length);
  pre.replaceChildren(out);
}

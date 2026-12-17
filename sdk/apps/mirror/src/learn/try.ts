import { snippets, type Example } from './catalog.ts';
import { button, el } from './ui.ts';
import type { Link } from '../link.ts';

export function preview(value: unknown) {
  // Never stringify entire media frames in a card.
  const compact = JSON.stringify(value, (key, item) =>
    key === 'data' && typeof item === 'string' ? '[' + item.length + ' characters]' :
    typeof item === 'string' ? item.slice(0, 120) : Array.isArray(item) ? item.slice(0, 10) : item);
  return (compact ?? '').slice(0, 200);
}

export function tryExample(link: Link, example: Example, cleanup: (() => void)[]) {
  const box = el('div', '', 'learn-example');
  const status = el('output');
  const {name, request} = example;
  const run = button('Try · ' + example.label, async () => {
    run.disabled = true;
    status.textContent = 'Waiting for ' + name + '…';
    try {
      if (request) {
        status.textContent = preview(await link.call(name, request));
      } else {
        status.textContent = await new Promise<string>((resolve) => {
          const finish = (text: string) => {
            clearTimeout(timer);
            stop();
            resolve(text);
          };
          const timer = setTimeout(() => finish(link.refusalOf(name)?.why ?? 'No message in five seconds.'), 5000);
          const stop = link.subscribe(name, value => finish(preview(value)));
          cleanup.push(() => finish(''));
        });
      }
    } catch (error) {
      status.textContent = error instanceof Error ? error.message : String(error);
    } finally {
      run.disabled = false;
    }
  }, 'learn-try');
  const code = el('pre');
  const languages = el('div', '', 'learn-tabs');
  for (const [language, text] of Object.entries(snippets(example))) {
    const tab = button(language, () => {
      for (const child of languages.children) child.setAttribute('aria-pressed', String(child === tab));
      code.textContent = text;
    });
    languages.append(tab);
    if (!code.textContent) tab.click();
  }
  const copy = button('Copy', async () => {
    try {
      await navigator.clipboard.writeText(code.textContent!);
      status.textContent = 'Copied';
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
      status.textContent = 'Code selected. Press Ctrl+C or ⌘C.';
    }
  });
  if (name === 'body/mood') box.append(el('small', 'On a real robot, clear space for movement first.'));
  box.append(run, status, languages, code, copy);
  return box;
}

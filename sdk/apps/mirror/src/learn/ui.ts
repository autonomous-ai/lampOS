export function el<K extends keyof HTMLElementTagNameMap>(tag: K, text = '', cls = '') {
  const node = document.createElement(tag);
  node.className = cls;
  node.textContent = text;
  return node;
}

export function button(text: string, action: () => void, cls = '') {
  const node = el('button', text, cls);
  node.type = 'button';
  node.onclick = action;
  return node;
}

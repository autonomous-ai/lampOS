// The twin's command line: `--name value` pairs, and these names are flags that take no value (a flag before another option must not swallow it).
export const FLAGS = ['fake', 'lan', 'real', 'camera', 'microphone', 'screen-camera', 'stand-in', 'no-key'];

export function parse(args) {
  const out = {};
  for (let i = 0; i < args.length; i++) {
    const key = args[i].replace(/^--/, '');
    if (FLAGS.includes(key)) out[key] = true;
    else out[key] = args[++i];
  }
  return out;
}

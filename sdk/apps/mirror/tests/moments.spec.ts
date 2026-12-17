import { expect, test } from '@playwright/test';

test('the morning player follows the simulator and sends only explicit commands', async ({ page }) => {
  await page.goto('/');
  const player = page.locator('#moments');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(player).toBeHidden();
  const result = await page.evaluate(async () => {
    const link = window.mirror!.link;
    const messages = new Map<string, (data: unknown) => void>();
    const calls: unknown[] = [];
    const subscribe = link.subscribe.bind(link);
    link.subscribe = (topic, read) => {
      if (!topic.startsWith('sim/')) return subscribe(topic, read);
      messages.set(topic, data => read(data, 1, 1n));
      return () => messages.delete(topic);
    };
    let release!: () => void;
    link.call = async (service, request) => {
      calls.push([service, request]);
      await new Promise<void>(resolve => { release = resolve; });
    };
    link.services.set(-1, { id: -1, type: 'json', name: 'sim/play' });
    link.onServices();
    const scene = 'home-office-morning';
    messages.get('sim/scene')!({ name: scene, moments: [
      { name: 'rubber-duck', title: 'Rubber duck' }, { name: 'focus-timer', title: 'Focus timer' },
      { name: 'build-light', title: 'Build light' }, { name: 'other', title: 'Other' },
    ] });
    const stage = { scene, moment: null as string | null, run: 0, speed: 1, playing: false, paused: false,
      elapsed_s: 0, duration_s: 46, goals: [{ say: 'Stay quiet', status: 'pending' }] };
    const send = () => messages.get('sim/stage')!({ ...stage });
    send();
    const root = document.querySelector('#moments')!;
    const pill = root.querySelector('button')!;
    const controls = root.querySelector('fieldset')!;
    const [choice, speed] = controls.querySelectorAll('select');
    const [play, restart, fold] = controls.querySelectorAll('button');
    const change = (select: HTMLSelectElement, value: string) => {
      select.value = value;
      select.dispatchEvent(new Event('change'));
    };
    async function reply(next: Partial<typeof stage>) {
      Object.assign(stage, next);
      send();
      release();
      await Promise.resolve();
      await Promise.resolve();
    }
    pill.click();
    const options = [...choice.options].map(o => o.text);
    change(speed, '2');
    change(choice, 'focus-timer');
    const busy = controls.disabled;
    await reply({ moment: 'focus-timer', run: 1, playing: true, speed: 2 });
    play.click();
    await reply({ paused: true, elapsed_s: 18, goals: [{ say: 'Stay quiet', status: 'met' }] });
    const paused = [play.title, root.querySelector('span')!.textContent, root.querySelector('li')!.textContent];
    play.click();
    await reply({ paused: false });
    restart.click();
    await reply({ run: 2, elapsed_s: 0 });
    fold.click();
    send();
    const folded = controls.hidden;
    pill.click();
    change(choice, '');
    await reply({ run: 3, moment: null, playing: false });
    const stopped = controls.hidden;
    Object.assign(stage, { run: 4, moment: 'rubber-duck', playing: true });
    send();
    const external = choice.value;
    link.services.delete(-1);
    link.onServices();
    return { options, calls, busy, paused, folded, stopped, external, subscriptions: messages.size };
  });
  expect(result).toEqual({
    options: ['None: just the room', 'Focus timer', 'Build light', 'Rubber duck'],
    calls: [{ moment: 'focus-timer', speed: 2 }, { pause: true }, { pause: false },
      { moment: 'focus-timer', speed: 2 }, { stop: true }].map(request => ['sim/play', request]),
    busy: true, paused: ['Resume', '0:18 / 0:46', '✓ Stay quiet'], folded: true, stopped: true,
    external: 'rubber-duck', subscriptions: 0,
  });
  await expect(player).toBeHidden();
});

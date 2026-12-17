import { test, expect } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';

// Each lesson as a learner does it: open it, copy its program, run that program on pai sim, press the room change
// it asks for, and see Learn tick the lesson off. Python first, then the same lessons in JavaScript.
const LESSONS = ['Make it nod', 'React to a clap', 'Follow a face', 'Light a mood'];

test('every lesson ticks itself off when its own program runs on the simulator', async ({ page }, info) => {
  test.setTimeout(240_000);
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      async getUserMedia() { throw new DOMException('Test card only', 'NotAllowedError'); },
    } });
    try { localStorage.setItem('mirror.tour.1', 'seen'); } catch { /* the tour shows instead */ }
  });
  const home = info.outputPath('home');
  const python = resolve('../../python/src');
  const sim = spawn('.venv/bin/python', ['-m', 'pai', 'sim', '--json', '--port', '0', '--mirror', 'dist'], {
    env: { ...process.env, PYTHONPATH: python, XDG_CONFIG_HOME: home, XDG_STATE_HOME: home },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  // A folder where `import "@autonomous-ai/physical-ai"` finds this checkout's JavaScript kit.
  const project = info.outputPath('node');
  mkdirSync(resolve(project, 'node_modules/@autonomous-ai'), { recursive: true });
  writeFileSync(resolve(project, 'package.json'), '{"type": "module"}\n');
  symlinkSync(resolve('../../js'), resolve(project, 'node_modules/@autonomous-ai/physical-ai'), 'dir');
  const programs: ChildProcess[] = [];
  try {
    const first = await createInterface({ input: sim.stdout })[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('pai sim did not start');
    const robot = JSON.parse(first.value).robot as string;
    await page.goto(`http://${robot}/?quality=low`);
    const box = page.locator('#learn-body');
    await box.getByRole('button', { name: 'Lessons' }).click();
    await expect(box).toContainText('0 of 4 done');
    for (const language of ['Python', 'JavaScript'] as const) {
      for (const [i, title] of LESSONS.entries()) {
        if (title === 'Light a mood') {
          // As after the light ring's Try · Light blue: the room's light is blue before the lesson opens.
          await page.evaluate(() => window.mirror!.link.call('actions/call', { name: 'light_colour', args: { colour: 'blue' } }));
          await page.waitForTimeout(1500);
        }
        if (i === 0) {
          await box.getByRole('button', { name: 'Lessons' }).click();
          await box.getByRole('button', { name: new RegExp(title) }).click();
        } else {
          await box.getByRole('button', { name: 'Next lesson →' }).click();
        }
        await expect(box.locator('h3')).toHaveText(title);
        await box.getByRole('button', { name: language, exact: true }).click();
        if (title === 'Light a mood') {
          // The light is already blue from a Try: its repeats alone must not tick the lesson off.
          await page.waitForTimeout(3000);
          await expect(box.locator('.learn-check')).not.toContainText('Lesson done');
        }
        const source = await box.locator('pre').innerText();
        const file = resolve(project, `lesson-${i}.${language === 'Python' ? 'py' : 'mjs'}`);
        writeFileSync(file, source + '\n');
        const program = spawn(language === 'Python' ? resolve('.venv/bin/python') : 'node', [file], {
          cwd: project, env: { ...process.env, PYTHONPATH: python, ROBOT: robot }, stdio: ['ignore', 'pipe', 'inherit'],
        });
        programs.push(program);
        const trigger = box.getByText('With your program running, press:');
        if (await trigger.count()) {
          // The program says when it listens; then the learner makes the room change.
          await createInterface({ input: program.stdout! })[Symbol.asyncIterator]().next();
          await box.locator('.learn-row').last().getByRole('button').click();
        }
        await expect(box.locator('.learn-check')).toContainText('Lesson done', { timeout: 20_000 });
        program.kill();
        if (i === LESSONS.length - 1) {
          // After the last lesson, the next step is the room's moments.
          await expect(box.getByRole('button', { name: 'Try a moment →' })).toBeVisible();
          await box.getByRole('button', { name: '← All lessons' }).click();
          await expect(box).toContainText('All 4 lessons done');
          if (language === 'Python') await page.reload();
          else {
            await box.getByRole('button', { name: 'Open Moments →' }).click();
            await expect(page.getByLabel('Moment', { exact: true })).toBeVisible();
          }
        }
      }
    }
  } finally {
    for (const program of programs) program.kill();
    sim.kill('SIGINT');
  }
});

test('the lesson tabs fit a narrow pane and a prompt gesture counts immediately', async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 700 });
  await page.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  await page.goto('/?quality=low');
  const box = page.locator('#learn-body');
  await box.getByRole('button', { name: 'Lessons' }).click();
  expect(await box.evaluate(node => node.scrollWidth - node.clientWidth)).toBe(0);
  // Moments that arrive after the list was drawn are offered at once, and go when the room has none.
  const moments = page.locator('#moments');
  await moments.evaluate(node => { (node as HTMLElement).hidden = true; });
  await expect(box.getByRole('button', { name: 'Open Moments →' })).toHaveCount(0);
  // A keyboard user on a lesson keeps their place when the moments come.
  await box.getByRole('button', { name: /React to a clap/ }).focus();
  await moments.evaluate(node => { (node as HTMLElement).hidden = false; });
  await expect(box.getByRole('button', { name: 'Open Moments →' })).toBeVisible();
  await expect(box.getByRole('button', { name: /React to a clap/ })).toBeFocused();
  // Supply an event as soon as the lesson starts listening, independent of process startup time.
  await page.evaluate(() => {
    const link = window.mirror!.link;
    const subscribe = link.subscribe.bind(link);
    link.subscribe = (topic, hear) => {
      const stop = subscribe(topic, hear);
      if (topic === 'body/gesture') queueMicrotask(() => hear({ state: 'began', name: 'nod' }, 0, 0n));
      return stop;
    };
  });
  await box.getByRole('button', { name: /Make it nod/ }).click();
  await expect(box.locator('.learn-check')).toContainText('Lesson done');
  // The program is coloured, and its text is still exactly the program.
  const code = box.locator('pre.learn-code');
  await expect(code.locator('.code-keyword').first()).toHaveText('import');
  await expect(code.locator('.code-comment')).toHaveText('# a small yes');
  await expect(code.locator('.code-call')).toHaveText(['connect', 'gesture']);
  expect(await code.evaluate(node => node.textContent)).toBe('import pai\n\nwith pai.connect():\n    # a small yes\n    pai.gesture("nod")');
  // A first program needs the kit: the note links to setting it up, in the language on show.
  await expect(box.getByRole('link', { name: 'New here? Set up Python ↗' })).toHaveAttribute('href', /#set-up-your-robot$/);
  await box.getByRole('button', { name: 'JavaScript' }).click();
  await expect(box.getByRole('link', { name: 'New here? Set up JavaScript ↗' })).toHaveAttribute('href', /js\/README\.md#set-up$/);
});

test('no lesson ticks itself off without the learner\'s program, even after the room changes', async ({ page }, info) => {
  test.setTimeout(120_000);
  await page.addInitScript(() => { try { localStorage.setItem('mirror.tour.1', 'seen'); } catch { /* the tour shows instead */ } });
  const home = info.outputPath('home');
  const sim = spawn('.venv/bin/python', ['-m', 'pai', 'sim', '--json', '--port', '0', '--mirror', 'dist'], {
    env: { ...process.env, PYTHONPATH: resolve('../../python/src'), XDG_CONFIG_HOME: home, XDG_STATE_HOME: home },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  try {
    const first = await createInterface({ input: sim.stdout })[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('pai sim did not start');
    await page.goto(`http://${JSON.parse(first.value).robot}/?quality=low`);
    const box = page.locator('#learn-body');
    await box.getByRole('button', { name: 'Lessons' }).click();
    for (const title of LESSONS) {
      await box.getByRole('button', { name: new RegExp(title) }).click();
      // The robot's own reactions to a clap or a visitor, and its light's repeats, are not the learner's program.
      for (let i = 0; i < 2; i++) {
        if (await box.getByText('With your program running, press:').count()) await box.locator('.learn-row').last().getByRole('button').click();
        await page.waitForTimeout(2500);
        if (title === 'Follow a face') await page.evaluate(() => window.mirror!.link.call('sim/sense', { sense: 'people', value: '0' }));
      }
      await expect(box.locator('.learn-check')).not.toContainText('Lesson done');
      await box.getByRole('button', { name: '← All lessons' }).click();
    }
    await expect(box).toContainText('0 of 4 done');
  } finally {
    sim.kill('SIGINT');
  }
});

test('the lesson list marks the next lesson, fills a bar and, with all done and no moments, points to the tutorials', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('mirror.tour.1', 'seen');
    if (!sessionStorage.getItem('again')) localStorage.setItem('mirror.lessons.1', JSON.stringify(['nod']));
  });
  await page.goto('/?quality=low');
  const box = page.locator('#learn-body');
  await box.getByRole('button', { name: 'Lessons' }).click();
  await expect(box.locator('.learn-progress-done')).toHaveCount(1);
  await expect(box.locator('[data-next=true]')).toContainText('React to a clap');
  await expect(box.locator('.learn-next')).toHaveText('Next');
  await expect(box.getByRole('link', { name: /tutorials/ })).toHaveCount(0);
  await page.evaluate(() => {
    sessionStorage.setItem('again', '1');
    localStorage.setItem('mirror.lessons.1', JSON.stringify(['nod', 'react-to-a-clap', 'follow-a-face', 'light-a-mood']));
  });
  await page.reload();
  await box.getByRole('button', { name: 'Lessons' }).click();
  await expect(box).toContainText('All 4 lessons done. Nice work!');
  await expect(box.locator('.learn-progress-done')).toHaveCount(4);
  await expect(box.locator('[data-next=true]')).toHaveCount(0);
  await expect(box.getByRole('link', { name: 'Go further: the tutorials ↗' }))
    .toHaveAttribute('href', 'https://github.com/autonomous-ai/physical-ai/blob/main/sdk/guide/tutorials/README.md');
});

test('on a 1280×720 laptop, a lesson shows all its steps without scrolling, with Copy in the code\'s corner', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  await page.goto('/?quality=low');
  const box = page.locator('#learn-body');
  await box.getByRole('button', { name: 'Lessons' }).click();
  // Make it nod has all three steps: Watch it, Your program and Try it.
  await box.getByRole('button', { name: /Make it nod/ }).click();
  const step = box.getByText('3. Try it');
  expect(await step.evaluate(node => node.getBoundingClientRect().bottom <= document.getElementById('learn-body')!.getBoundingClientRect().bottom)).toBe(true);
  await expect(box.locator('.learn-codebox .learn-copy')).toHaveText('Copy');
});

import { expect, test, type Page } from '@playwright/test';

type Fake = {
  stage: (next: object) => void;
  said: (text: string) => void;
  send: (topic: string, data: unknown) => void;
  release: (result?: object) => void;
  calls: unknown[];
  clips: unknown[];
  claim: boolean;
  listening: Record<string, number>;
  speech: unknown[];
  holdSpeech?: boolean;
  answerSpeech?: (reply: unknown) => void;
  mouths: unknown[];
  spoken: string[];
  subscriptions: () => number;
  remove: () => void;
};
declare global { interface Window { fake: Fake } }

const scene = 'home-office-morning';
const goals = [
  { say: 'Show red', group: 'Turn red when the build breaks', hint: 'Call pai.light("red", 3) when work/build says failed.', topic: 'light/drawn' },
  { say: 'React', group: 'Turn red when the build breaks', topic: 'body/gesture' },
  { say: 'Restore the light', at: 45, same: ['light/drawn', 'light/state'] },
];

// Stand in for the simulator's three sim topics and its sim/play service.
async function fake(page: Page) {
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(page.locator('#moments')).toBeHidden();
  const tour = page.locator('#learn-tour');
  if (await tour.isVisible()) await tour.getByText('Skip').click();
  await page.evaluate(({ scene, goals }) => {
    const link = window.mirror!.link;
    const messages = new Map<string, (data: unknown) => void>();
    const calls: unknown[] = [];
    const clips: unknown[] = [];
    const subscribe = link.subscribe.bind(link);
    link.subscribe = (topic, read) => {
      if (!topic.startsWith('sim/') && !['voice/said', 'light/drawn', 'body/gesture'].includes(topic)) return subscribe(topic, read);
      messages.set(topic, data => read(data, 1, 1n));
      return () => messages.delete(topic);
    };
    let release: (result?: object) => void = () => {};
    link.call = async (service, request) => {
      // The info call: who listens. A program is connected unless the test says otherwise.
      if (service === 'sim/play' && !Object.keys(request ?? {}).length) return { listening: window.fake.listening };
      // The simulator renders a person's line in the voice asked for, and says which.
      if (service === 'sim/speech') {
        window.fake.speech.push(request);
        // A test can hold the reply and answer later, as a slow or older simulator would.
        if (window.fake.holdSpeech) return new Promise(resolve => { window.fake.answerSpeech = resolve; });
        return { pcm: btoa('\0\0'.repeat(2400)), rate: 24000, voice: (request as { voice?: string }).voice };
      }
      calls.push([service, request]);
      return new Promise(resolve => { release = resolve as typeof release; });
    };
    window.addEventListener('mirror:clip', event => {
      clips.push((event as CustomEvent).detail);
      if (window.fake.claim) event.preventDefault();
    });
    link.services.set(-1, { id: -1, type: 'json', name: 'sim/play' });
    link.services.set(-2, { id: -2, type: 'json', name: 'sim/speech' });
    speechSynthesis.getVoices = () => [{ name: 'Daniel', lang: 'en-GB', localService: true }] as SpeechSynthesisVoice[];
    speechSynthesis.speak = utterance => { window.fake.spoken.push(utterance.text); };
    window.addEventListener('mirror:say', event => window.fake.mouths.push((event as CustomEvent).detail));
    link.onServices();
    messages.get('sim/scene')!({ name: scene, place: { people: [{ id: 'you', name: 'You' }] }, moments: [
      { name: 'build-light', title: 'Build light', level: 'normal', lasts: 45, example: 'build-light', goals,
        story: 'Your tests fail, then pass. Teach your robot to react.',
        starter: ['import pai', 'pai.listen("work/build")'], starter_js: ['import * as pai from "@autonomous-ai/physical-ai";'],
        answer: ['import pai', '# the whole program'],
        steps: [{ at: 33.5, do: 'say', who: 'you', text: 'Yes!', takes: 0.6 }] },
      { name: 'plain', title: 'Plain', level: 'easy', lasts: 10, goals: [{ say: 'Wave', topic: 'body/gesture' }] },
    ] });
    const stage = { scene, moment: null, run: 0, step: 0, speed: 1, playing: false, paused: false,
      elapsed_s: 0, duration_s: 0, caption: '', goals: [] };
    const send = (next: object) => messages.get('sim/stage')!(Object.assign(stage, next) && { ...stage });
    send({});
    window.fake = {
      stage: send, calls, clips, claim: true, listening: { 'work/build': 1 }, speech: [], mouths: [], spoken: [],
      said: (text: string) => messages.get('voice/said')!({ text, finished: true }),
      send: (topic: string, data: unknown) => messages.get(topic)!(data),
      release: result => release(result),
      subscriptions: () => messages.size,
      remove: () => { link.services.delete(-1); link.services.delete(-2); link.onServices(); },
    };
  }, { scene, goals });
}

const pending = goals.map(goal => ({ say: goal.say, status: 'pending' }));

test('a first-timer reads the card, watches the example, tries a program and sees one hint per miss', async ({ page }) => {
  await fake(page);
  const player = page.locator('#moments');
  const card = player.locator('.card');
  // A first visit marks the way in until it is used once.
  await expect(player.getByRole('button', { name: /Moments/ })).toHaveClass(/new/);
  await player.getByRole('button', { name: /Moments/ }).click();
  await expect(player.getByLabel('Moment', { exact: true }).locator('option'))
    .toHaveText(['None: just the room', 'Plain · Easy', 'Build light · Normal']);
  // Opening Moments with nothing chosen lists this room's moments, easiest first.
  await expect(card.locator('h2')).toHaveText('Moments in this room');
  await expect(card.locator('.actions .moment b')).toHaveText(['Plain Easy', 'Build light Normal']);

  // Choosing a moment opens its card and starts nothing.
  await player.getByLabel('Moment', { exact: true }).selectOption('build-light');
  await expect(card.locator('h2')).toHaveText('Build light Normal');
  await expect(card.locator('h2 .level')).toHaveText('Normal');
  await expect(card.locator('.story')).toHaveText('Your tests fail, then pass. Teach your robot to react.');
  await expect(card.locator('.goals li')).toHaveText(['Turn red when the build breaks', 'Restore the light']);
  await expect(card.locator('.actions button')).toHaveText(['▶ Watch the example', '▶ Try my program', '</> Starter code']);
  // One place for each action: the bar has no play or restart button before a run.
  await expect(player.locator('.bar .play')).toBeHidden();
  await expect(player.getByRole('button', { name: 'Restart' })).toBeHidden();
  await card.getByRole('button', { name: 'Starter code' }).click();
  await expect(card.locator('pre')).toHaveText('import pai\npai.listen("work/build")\n');
  // Copy sits in the code box's corner and copies again any time.
  await card.locator('.starter .copy').click();
  await expect(card.locator('.starter .copy')).toHaveText(/Copied|Select to copy/);
  await card.getByRole('radio', { name: 'JavaScript' }).click();
  await expect(card.locator('pre')).toHaveText('import * as pai from "@autonomous-ai/physical-ai";\n');
  await expect(card.locator('.starter .note')).toContainText('build-light.mjs');
  await card.getByRole('radio', { name: 'Python' }).click();
  await expect(card.locator('pre')).toHaveText('import pai\npai.listen("work/build")\n');
  expect(await page.evaluate(() => window.fake.calls)).toEqual([]);

  // With nothing but Mirror listening, Try my program says so before playing anything.
  await page.evaluate(() => { window.fake.listening = {}; });
  await card.getByRole('button', { name: 'Try my program' }).click();
  await expect(card.locator(':scope > .note')).toHaveText(/No program is listening yet/);
  await expect(card.getByRole('button', { name: 'Try anyway' })).toBeVisible();
  expect(await page.evaluate(() => window.fake.calls)).toEqual([]);
  await page.evaluate(() => { window.fake.listening = { 'work/build': 1 }; });

  // Watch the example: the story as a caption, the checklist ticks, and a miss is not red mid-play.
  await card.getByRole('button', { name: 'Watch the example' }).click();
  await page.evaluate(g => {
    window.fake.stage({ moment: 'build-light', run: 1, playing: true, duration_s: 45, goals: g });
    window.fake.release({ run: 1 });
  }, pending);
  await expect(card).toBeHidden();
  await expect(player.locator('.caption')).toHaveText('Example · Your tests fail, then pass. Teach your robot to react.');
  await page.evaluate(() => window.fake.stage({ step: 4, elapsed_s: 10, caption: 'The build failed: 3 tests' }));
  await expect(player.locator('.caption')).toHaveText('Example · The build failed: 3 tests');
  await page.evaluate(() => window.fake.stage({ step: 5, caption: 'screen' }));
  await page.evaluate(() => window.fake.stage({ step: 6, caption: 'You types' }));
  await expect(player.locator('.caption')).toHaveText('Example · You type');
  // A person's line is heard in blue and the robot's reply follows in amber, then the story returns.
  await page.evaluate(() => window.fake.stage({ step: 7, elapsed_s: 33.5, caption: 'You says: Yes!',
    people: [{ id: 'you', name: 'You', speaking: true, request: 1 }] }));
  await expect(player.locator('.caption .heard')).toHaveText('Example · You: Yes!');
  // The line is the simulator's rendering in the person's own voice, so a clip hears it; no browser speech.
  await expect.poll(() => page.evaluate(() => window.fake.mouths)).toContainEqual({ who: 'you', text: 'Yes!', seconds: 0.1 });
  expect(await page.evaluate(() => [window.fake.speech, window.fake.spoken]))
    .toEqual([[{ text: 'Yes!', voice: 'Daniel' }], []]);
  await page.evaluate(() => window.fake.said('Great job!'));
  await expect(player.locator('.caption .said')).toHaveText('Lamp: Great job!');
  await page.evaluate(() => window.fake.stage({}));
  await expect(player.locator('.caption .heard')).toHaveText('Example · You: Yes!');
  await expect(player.locator('.caption')).toHaveText('Example · You type', { timeout: 8_000 });
  await page.evaluate(() => window.fake.stage({ elapsed_s: 13, goals: [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'missed' }, { say: 'Restore the light', status: 'pending' }] }));
  await expect(player.locator('.live li')).toHaveText(['○ Turn red when the build breaks', '○ Restore the light']);
  await expect(player.locator('.live [data-status=missed]')).toHaveCount(0);
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  await expect(card.locator('.lead')).toHaveText('The example: 2 of 2 ✓ Nice!');
  await expect(card.locator('.lead')).toHaveClass(/perfect/);
  await expect(card.locator('.actions button').first()).toHaveText('▶ Try my program');
  // Replay finishes capturing the example and offers it; the learner leaves that clip alone.
  await page.evaluate(() => {
    document.body.dataset.runClip = 'ready';
    window.dispatchEvent(new CustomEvent('mirror:clip-ready', { detail: { ready: true } }));
  });
  await expect(card.getByRole('button', { name: '🎬 Clip' })).toBeVisible();

  // The walkthrough asks the learner to copy the program after a perfect example.
  await card.getByRole('button', { name: 'Starter code' }).click();
  await expect(card.locator('pre')).toBeVisible();
  await expect(card.locator('pre')).toHaveText('import pai\npai.listen("work/build")\n');

  // Try my program, then a result with one hint per miss, Try again and Clip.
  await card.getByRole('button', { name: 'Try my program' }).click();
  await page.evaluate(g => {
    window.fake.stage({ run: 2, playing: true, elapsed_s: 0, step: 0, caption: '', goals: g });
    window.fake.release({ run: 2 });
  }, pending);
  await expect(player.locator('.caption')).toHaveText('Your tests fail, then pass. Teach your robot to react.');
  // What the robot does during the run is kept for the result card.
  await page.evaluate(() => {
    window.fake.stage({ elapsed_s: 11 });
    window.fake.send('body/gesture', { state: 'began', name: 'shy' });
    window.fake.send('light/drawn', { on: true, colour: 'warm', level: 1 });
  });
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
    { say: 'Show red', status: 'missed' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  await expect(card.locator('.lead')).toHaveText('1 of 2 ✓');
  await expect(card.locator('.lead')).not.toHaveClass(/perfect/);
  await expect(card.locator(':scope > .note')).toHaveText('');
  await expect(card.locator('.goals li').first()).toHaveText(
    '○ Turn red when the build breaksCall pai.light("red", 3) when work/build says failed.');
  await expect(card.locator('.goals small')).toHaveCount(1);
  // A learner on the JavaScript starter reads the hint in the JS kit's calls.
  await card.getByRole('button', { name: 'Starter code' }).click();
  await card.getByRole('radio', { name: 'JavaScript' }).click();
  await expect(card.locator('.goals small')).toHaveText('Call robot.light("red", 3) when work/build says failed.');
  await card.getByRole('radio', { name: 'Python' }).click();
  await expect(card.locator('.goals small')).toHaveText('Call pai.light("red", 3) when work/build says failed.');
  await expect(card.locator('.did summary')).toHaveText('What your robot did (2)');
  await card.locator('.did summary').click();
  await expect(card.locator('.did li')).toHaveText(['0:11 gesture shy', '0:11 light warm · 1']);
  // Clip waits for replay to finish capturing this run (the example's offer is still up), and its
  // arrival leaves an open code box alone.
  await expect(card.getByRole('button', { name: '🎬 Clip' })).toHaveCount(0);
  await card.getByRole('button', { name: 'Starter code' }).click();
  await page.evaluate(() => {
    document.body.dataset.runClip = 'ready';
    window.dispatchEvent(new CustomEvent('mirror:clip-ready', { detail: { ready: true } }));
  });
  await expect(card.locator('pre')).toBeVisible();
  await card.getByRole('button', { name: '🎬 Clip' }).click();
  expect(await page.evaluate(() => window.fake.clips)).toMatchObject([{ moment: 'build-light', title: 'Build light', score: '1/2' }]);
  // With no captured run to claim it, the card says so instead of keeping a dead button.
  await page.evaluate(() => { window.fake.claim = false; });
  await card.getByRole('button', { name: '🎬 Clip' }).click();
  await expect(card.locator(':scope > .note')).toHaveText('This run was not captured, so there is no clip of it.');
  await expect(card.getByRole('button', { name: '🎬 Clip' })).toHaveCount(0);
  // A later announcement for this run brings Clip back.
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('mirror:clip-ready', { detail: { ready: true } })));
  await expect(card.getByRole('button', { name: '🎬 Clip' })).toBeVisible();
  await card.getByRole('button', { name: 'Try again' }).click();
  await page.evaluate(() => window.fake.release({ run: 3 }));
  // Picking a finished moment again opens its card rather than the old result.
  await player.getByLabel('Moment', { exact: true }).selectOption('plain');
  await player.getByLabel('Moment', { exact: true }).selectOption('build-light');
  await expect(card.locator('.lead')).toHaveText('Your robot should:');

  // After three runs of their own program that miss something, the card offers the answer.
  await expect(card.getByRole('button', { name: 'Show me the answer' })).toHaveCount(0);
  for (const run of [10, 11]) {
    await page.evaluate(({ run, g }) => window.fake.stage({ run, playing: true, elapsed_s: 0, goals: g, example: false }), { run, g: pending });
    await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
      { say: 'Show red', status: 'missed' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  }
  await card.getByRole('button', { name: 'Show me the answer' }).click();
  await expect(card.locator('pre')).toHaveText('import pai\n# the whole program\n');
  await expect(card.locator('.starter .note')).toContainText('One answer that earns every goal.');

  // None stops the room and folds to the pill. A run started elsewhere opens its moment here.
  await player.getByLabel('Moment', { exact: true }).selectOption('');
  await page.evaluate(() => window.fake.release());
  await expect(player.getByRole('button', { name: /Moments/ })).toBeVisible();
  await page.evaluate(() => window.fake.stage({ run: 4, moment: 'plain', playing: true, duration_s: 10, example: false, goals: [{ say: 'Wave', status: 'pending' }] }));
  await expect(player.getByLabel('Moment', { exact: true })).toHaveValue('plain');
  await expect(player.locator('.live li')).toHaveText(['○ Wave']);
  // A goal met mid-run pops once.
  await page.evaluate(() => window.fake.stage({ elapsed_s: 5, goals: [{ say: 'Wave', status: 'met' }] }));
  await expect(player.locator('.live li.just')).toHaveText('✓ Wave');
  // A perfect run of their own program points to the next moment.
  await page.evaluate(() => window.fake.stage({ elapsed_s: 10, playing: false, goals: [{ say: 'Wave', status: 'met' }] }));
  await expect(card.locator('.lead')).toHaveText('1 of 1 ✓ Nice!');
  await card.getByRole('button', { name: 'Next: Build light →' }).click();
  await expect(card.locator('.lead')).toHaveText('Your robot should:');
  // A moment completed with the learner's own program is marked done in the picker and the chooser.
  await expect(player.getByLabel('Moment', { exact: true }).locator('option')).toHaveText(
    ['None: just the room', 'Plain · Easy ✓', 'Build light · Normal']);
  // An example this tab didn't start (another tab, or before a reload) never counts as the learner's.
  await page.evaluate(g => window.fake.stage({ run: 6, moment: 'build-light', playing: true, elapsed_s: 0, duration_s: 45, example: true, goals: g }), pending);
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  await expect(card.locator('.lead')).toHaveText('The example: 2 of 2 ✓ Nice!');
  await expect(player.getByLabel('Moment', { exact: true }).locator('option')).toHaveText(
    ['None: just the room', 'Plain · Easy ✓', 'Build light · Normal']);
  await player.getByLabel('Moment', { exact: true }).selectOption('');
  await page.evaluate(() => window.fake.release());
  await player.getByRole('button', { name: /Moments/ }).click();
  await expect(card.locator('.actions .moment b').first()).toHaveText('Plain Easy ✓ Done');
  // The chooser carries nothing over from the last result.
  await expect(card.locator('.did')).toBeHidden();
  expect(await page.evaluate(() => window.fake.calls)).toEqual([
    { moment: 'build-light', speed: 1, example: true },
    { moment: 'build-light', speed: 1 },
    { moment: 'build-light', speed: 1 },
    { stop: true },
    { stop: true },
  ].map(request => ['sim/play', request]));
  await page.evaluate(() => window.fake.remove());
  await expect(player).toBeHidden();
  expect(await page.evaluate(() => window.fake.subscriptions())).toBe(0);
});

test('a late speech reply never speaks after its run stopped, and an unechoed one falls back while it plays', async ({ page }) => {
  await fake(page);
  const player = page.locator('#moments');
  const card = player.locator('.card');
  await player.getByRole('button', { name: /Moments/ }).click();
  await player.getByLabel('Moment', { exact: true }).selectOption('build-light');
  await card.getByRole('button', { name: 'Watch the example' }).click();
  const say = { step: 7, elapsed_s: 33.5, caption: 'You says: Yes!' };
  // An older simulator answers without the voice echo while the run still plays: browser speech speaks it.
  await page.evaluate(([g, say]) => {
    window.fake.holdSpeech = true;
    window.fake.stage({ moment: 'build-light', run: 1, playing: true, duration_s: 45, goals: g });
    window.fake.release({ run: 1 });
    window.fake.stage({ ...say, people: [{ id: 'you', name: 'You', speaking: true, request: 1 }] });
  }, [pending, say] as const);
  await expect.poll(() => page.evaluate(() => !!window.fake.answerSpeech)).toBe(true);
  await page.evaluate(() => window.fake.answerSpeech!({ pcm: 'AAAA', rate: 24000 }));
  await expect.poll(() => page.evaluate(() => window.fake.spoken)).toEqual(['Yes!']);
  // The next line's reply comes only after the run has ended: neither the simulator's audio nor browser speech plays.
  await page.evaluate(() => {
    window.fake.answerSpeech = undefined;
    window.fake.stage({ step: 8, elapsed_s: 36, people: [{ id: 'you', name: 'You', speaking: true, request: 2 }] });
  });
  await expect.poll(() => page.evaluate(() => !!window.fake.answerSpeech)).toBe(true);
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, people: [] }));
  await page.evaluate(() => window.fake.answerSpeech!({ pcm: 'AAAA', rate: 24000 }));
  // Replaced by a new run: the same.
  await page.evaluate(([g]) => {
    window.fake.answerSpeech = undefined;
    window.fake.stage({ run: 2, playing: true, elapsed_s: 33.5, step: 9, goals: g, people: [{ id: 'you', name: 'You', speaking: true, request: 3 }] });
  }, [pending] as const);
  await expect.poll(() => page.evaluate(() => !!window.fake.answerSpeech)).toBe(true);
  await page.evaluate(() => window.fake.stage({ run: 3, playing: true, elapsed_s: 0, step: 0, people: [] }));
  await page.evaluate(() => window.fake.answerSpeech!({ pcm: 'AAAA', rate: 24000, voice: 'Daniel' }));
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => window.fake.spoken)).toEqual(['Yes!']);
  expect(await page.evaluate(() => window.fake.mouths.filter(m => (m as { text: unknown }).text))).toEqual([]);
});

test('M opens and folds the player, and P pauses and resumes a run', async ({ page }) => {
  await fake(page);
  const player = page.locator('#moments');
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('m');
  await expect(player.locator('.card h2')).toHaveText('Moments in this room');
  await page.keyboard.press('m');
  await expect(player.getByRole('button', { name: /Moments/ })).toBeVisible();
  // Learn opens it with a window event.
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('mirror:moments')));
  await expect(player.locator('.card h2')).toHaveText('Moments in this room');
  await page.keyboard.press('m');
  await page.keyboard.press('m');
  await player.getByLabel('Moment', { exact: true }).selectOption('build-light');
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('p');
  expect(await page.evaluate(() => window.fake.calls)).toEqual([]);
  await page.evaluate(g => {
    window.fake.stage({ moment: 'build-light', run: 1, playing: true, duration_s: 45, goals: g });
  }, pending);
  await expect(player.getByRole('button', { name: 'Pause' })).toHaveAttribute('title', 'Pause (P)');
  await page.keyboard.press('p');
  expect(await page.evaluate(() => window.fake.calls)).toEqual([['sim/play', { pause: true }]]);
});

test('keyboard focus stays in the player when the card rebuilds or hides', async ({ page }) => {
  await fake(page);
  const player = page.locator('#moments');
  await player.getByRole('button', { name: /Moments/ }).focus();
  await page.keyboard.press('Enter');
  await expect(player.locator('.actions .moment').first()).toBeFocused();
  // Picking a moment rebuilds the card: focus lands on its main action.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(player.getByRole('button', { name: 'Try my program' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(player.getByRole('button', { name: 'Watch the example' })).toBeFocused();
  await page.keyboard.press('Enter');
  // The card hides while the run plays: focus moves to Pause.
  await page.evaluate(g => {
    window.fake.stage({ moment: 'build-light', run: 1, playing: true, duration_s: 45, goals: g });
    window.fake.release({ run: 1 });
  }, pending);
  await expect(player.getByRole('button', { name: 'Pause' })).toBeFocused();
  // When it ends, focus goes to the result card's main action.
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  await expect(player.getByRole('button', { name: 'Try my program' })).toBeFocused();
  // After a click elsewhere, the player never takes focus back.
  await page.mouse.click(5, 300);
  await page.evaluate(g => window.fake.stage({ run: 2, playing: true, elapsed_s: 0, goals: g }), pending);
  await expect(player.getByRole('button', { name: 'Pause' })).not.toBeFocused();
});

test('a program run that misses at 4× suggests a slower speed', async ({ page }) => {
  await fake(page);
  const player = page.locator('#moments');
  const card = player.locator('.card');
  await player.getByRole('button', { name: /Moments/ }).click();
  await player.getByLabel('Moment', { exact: true }).selectOption('build-light');
  await page.evaluate(g => window.fake.stage({ moment: 'build-light', run: 1, speed: 4, playing: true, duration_s: 45, example: false, goals: g }), pending);
  await page.evaluate(() => window.fake.stage({ elapsed_s: 45, playing: false, goals: [
    { say: 'Show red', status: 'missed' }, { say: 'React', status: 'met' }, { say: 'Restore the light', status: 'met' }] }));
  await expect(card.locator(':scope > .note')).toHaveText(
    'This ran at 4×, but your robot speaks and moves in real time. Try 1× or 2× before changing your program.');
});

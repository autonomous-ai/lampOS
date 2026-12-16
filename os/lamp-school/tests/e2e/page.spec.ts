// The page, used as a person uses it, in a real browser: the row of moves, the search that fills it, the plus that
// opens a chat, a try played and kept. The backend is stood in for here (its answers written out below), so that these
// run with no model: the chat with the real lamp is tried by scripts/try-agent.mjs.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// (every move a visitor starts with: the lamp's 21 own gestures and the ones taught at the school)
const EVERY = 21 + (JSON.parse(readFileSync(new URL('../../src/lamp/taught.json', import.meta.url), 'utf8')) as unknown[]).length;

// (a small motion, in degrees from standing: the head down and up again, 1.52 s)
const frames = Array.from({ length: 39 }, (_, i) => {
  const u = Math.sin((i / 38) * Math.PI);
  return [Math.round(-16 * u * 100) / 100 || 0, 0, 0, 0, 0];
});
const motion = { fps: 25, frames, light: [{ t: 0, color: '#ffb347', effect: 'breathing', speed: 0.5 }], sounds: [] };
const report = { ok: true, problems: [], notes: [], seconds: 1.52, lean: 3.6, asked: 40, reads: [] };
const stream = (events: unknown[]) => events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join('');

// The AIs a backend with a free one offers; the last is one the person has not signed in for.
const AIS = [
  { id: 'deepseek', name: 'DeepSeek', note: 'free', ready: true },
  { id: 'claude:claude-opus-5-5', name: 'Opus 5.5', note: 'your Claude plan', ready: true },
  { id: 'claude:claude-sonnet-5-5', name: 'Sonnet 5.5', note: 'your Claude plan', ready: false, why: 'To use Claude, sign in to Claude Code on this computer once.' },
];

async function open(page: Page, more: { ais?: unknown[]; ai?: string; heard?: (body: { text: string; ai?: string }) => void } = {}) {
  await page.route('**/api/health', (route) => route.fulfill({ json: { ok: true, ready: true, model: 'test', effort: 'low', ...(more.ais ? { ais: more.ais, ai: more.ai } : {}) } }));
  await page.route('**/api/chats', (route) => route.fulfill({ json: { id: 'chat1' } }));
  let turn = 0;
  await page.route('**/api/chats/chat1/say', async (route) => {
    turn += 1;
    more.heard?.(route.request().postDataJSON() as { text: string; ai?: string });
    const said = (route.request().postDataJSON() as { text: string }).text.toLowerCase();
    const events = /good lamp|keep/.test(said)
      ? [{ type: 'kept', n: 1, name: 'sneaky_peek', label: 'Sneaky', title: 'A sneaky peek', mark: 'peek' }, { type: 'text', text: 'Kept. Press it any time.' }, { type: 'done' }]
      : [{ type: 'doing', what: 'trying it' }, { type: 'attempt', n: turn, motion, report }, { type: 'text', text: 'Like this?' }, { type: 'done' }];
    await route.fulfill({ status: 200, headers: { 'Content-Type': 'text/event-stream' }, body: stream(events) });
  });
  await page.goto('/');
  await expect(page.locator('.mrow-slots')).toBeVisible();
}
const slot = (page: Page, n: number) => page.locator(`.mrow-slot[data-slot="${n}"]`);

test('a new row holds eight of the lamp\'s own, the ninth free, then the search and the plus', async ({ page }) => {
  await open(page);
  await expect(page.locator('.mrow-slot[data-slot]')).toHaveCount(9);
  for (const [n, name] of [[1, 'Hello'], [2, 'Yes'], [3, 'No'], [4, 'Curious'], [5, 'Big sneeze'], [6, 'Peekaboo'], [7, 'Double take'], [8, 'Disco']] as const) {
    await expect(slot(page, n).locator('.mrow-name')).toHaveText(name);
  }
  await expect(slot(page, 9)).toHaveClass(/mrow-empty/);
  await expect(page.getByRole('button', { name: 'Your moves (E)' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Teach a new move (T)' })).toBeVisible();
  await expect(page.locator('h1')).toHaveText('Lamp School');
});

test('a press on a slot, or its number, and the lamp does it: that slot alone is lit, and the line says what it is', async ({ page }) => {
  await open(page);
  await expect(page.locator('.cpage-up')).toBeVisible({ timeout: 60_000 });      // (the lamp is on its desk)
  await slot(page, 2).click();
  await expect(slot(page, 2)).toHaveClass(/mrow-on/);
  await expect(page.locator('.mrow-line')).toHaveText('Yes · Nods');
  await page.keyboard.press('3');
  await expect(slot(page, 3)).toHaveClass(/mrow-on/);
  await expect(page.locator('.mrow-on')).toHaveCount(1);
  // (it ends by itself, and nothing is lit)
  await expect(page.locator('.mrow-on')).toHaveCount(0, { timeout: 20_000 });
  // (and with nothing pointed at and nothing playing, the line says nothing: never the name of what was pressed before)
  await page.mouse.move(720, 300);
  await expect(page.locator('.mrow-line')).toHaveText('');
});

test('the search shows every move; one is put into a slot by pressing it and a number, or by dragging it there, and is kept', async ({ page }) => {
  await open(page);
  await page.keyboard.press('e');
  const list = page.getByRole('dialog', { name: 'Your moves' });
  await expect(list.locator('.mrow-chip')).toHaveCount(EVERY);
  await expect(list.locator('.mrow-chip-in')).toHaveCount(8);
  await page.getByPlaceholder('Search your moves').fill('waltz');
  await expect(list.locator('.mrow-chip')).toHaveCount(1);
  await page.getByPlaceholder('Search your moves').press('Enter');
  await expect(page.locator('.mrow-line')).toHaveText('Waltz · press a slot or a number to put it there');
  await page.keyboard.press('9');
  await expect(list).toBeHidden();
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Waltz');
  // (dragged: Caring onto the first slot, in Hello's place)
  await page.getByRole('button', { name: 'Your moves (E)' }).click();
  // (the list stands in the row's middle from the moment it opens: it never comes in from the side)
  const middle = async () => { const place = await list.boundingBox(); return place && Math.round(place.x + place.width / 2); };
  expect(await middle()).toBe(720);
  await list.locator('.mrow-chip', { hasText: 'Caring' }).dragTo(slot(page, 1));
  await expect(slot(page, 1).locator('.mrow-name')).toHaveText('Caring');
  await page.reload();
  await expect(slot(page, 1).locator('.mrow-name')).toHaveText('Caring');
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Waltz');
  // (a press anywhere else closes the list)
  await page.keyboard.press('e');
  await expect(list).toBeVisible();
  await page.locator('h1').click({ force: true });
  await expect(list).toBeHidden();
});

test('the plus opens a new chat; the lamp tries what it is told, and what is liked is kept in the row', async ({ page }) => {
  await open(page);
  await page.getByRole('button', { name: 'Teach a new move (T)' }).click();
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a move' });
  await expect(chat).toBeVisible();
  await expect(chat.locator('.cchat-robot').first()).toContainText('What should I learn?');
  const box = chat.getByRole('textbox');
  await expect(box).toBeFocused();
  await box.fill('a sneaky peek');
  await box.press('Enter');
  await expect(chat.locator('.msg-you')).toHaveText('a sneaky peek');
  await expect(chat.locator('[data-try="1"]')).toContainText('Try 1');
  await expect(chat.locator('.cchat-robot').last()).toHaveText('Like this?');
  // (the move being taught has the free slot at once)
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('New move');
  await expect(slot(page, 9)).toHaveClass(/mrow-learning/);
  await box.fill('good lamp');
  await box.press('Enter');
  await expect(chat.locator('.cchat-kept')).toContainText('Kept as Sneaky');
  await expect(chat.locator('.cchat-kept')).toContainText('slot 9');
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Sneaky');
  await expect(slot(page, 9)).not.toHaveClass(/mrow-learning/);
  // (kept in this browser: there after a reload, and among every move as the player's own)
  await page.reload();
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Sneaky');
  await page.keyboard.press('e');
  await expect(page.locator('.mrow-chip', { hasText: 'Sneaky' }).locator('.mrow-chip-own')).toHaveText('yours');
});

test('Esc puts the chat away with what was written kept, T brings it back, and the plus starts another', async ({ page }) => {
  await open(page);
  await page.keyboard.press('t');
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a move' });
  const box = chat.getByRole('textbox');
  await box.fill('half a thought');
  await page.keyboard.press('Escape');
  await expect(chat).toBeHidden();
  await expect(page.getByRole('button', { name: 'Open the chat (T)' })).toBeVisible();
  await page.keyboard.press('t');
  await expect(box).toHaveValue('half a thought');
  await box.fill('nod slowly');
  await box.press('Enter');
  await expect(chat.locator('[data-try="1"]')).toBeVisible();
  await page.getByRole('button', { name: 'Teach a new move (T)' }).click();
  await expect(page.locator('[data-try]')).toHaveCount(0);
  await expect(page.getByRole('complementary', { name: 'Teach your lamp a move' }).getByRole('textbox')).toHaveValue('');
  // (the move that was being taught is not kept, and its slot is free again)
  await expect(slot(page, 9)).toHaveClass(/mrow-empty/);
});

test('a move of one\'s own can be forgotten, on a second press', async ({ page }) => {
  await open(page);
  await page.keyboard.press('t');
  const box = page.getByRole('complementary', { name: 'Teach your lamp a move' }).getByRole('textbox');
  await box.fill('a sneaky peek');
  await box.press('Enter');
  await expect(page.locator('[data-try="1"]')).toBeVisible();
  await box.fill('keep it');
  await box.press('Enter');
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Sneaky');
  await page.keyboard.press('Escape');
  await page.keyboard.press('e');
  await page.locator('.mrow-chip', { hasText: 'Sneaky' }).click();
  await expect(page.getByRole('button', { name: 'Get its file' })).toBeVisible();
  // (its file is the move as a lamp takes one: counts from standing, 40 ms apart, from nothing to nothing; the head
  // tipped 16 degrees down is 182 counts more)
  const got = async () => {
    const [file] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Get its file' }).click()]);
    return { name: file.suggestedFilename(), move: JSON.parse(readFileSync(await file.path(), 'utf8')) as { name: string; step_ms: number; frames: number[][] } };
  };
  const mine = await got();
  expect(mine.name).toBe('sneaky_peek.json');
  expect(mine.move).toMatchObject({ name: 'sneaky_peek', step_ms: 40 });
  expect(mine.move.frames).toHaveLength(39);
  expect(mine.move.frames[0]).toEqual([0, 0, 0, 0, 0]);
  expect(mine.move.frames[38]).toEqual([0, 0, 0, 0, 0]);
  expect(Math.max(...mine.move.frames.map((frame) => frame[0]))).toBe(182);
  // (one that goes further than any lamp takes today goes out smaller, and its file's name says how much of it is kept;
  // one of the lamp's own gestures goes out under a name a move may have)
  await page.locator('.mrow-chip', { hasText: 'Spy peek' }).click();
  const fitted = await got();
  expect(fitted.name).toMatch(/^spy_peek-\d{1,2}-percent\.json$/);
  for (const frame of fitted.move.frames) frame.forEach((count, i) => expect(Math.abs(count)).toBeLessThanOrEqual([200, 200, 250, 350, 350][i]));
  await page.locator('.mrow-chip', { hasText: 'Yes' }).click();
  expect((await got()).name).toBe('school_nod.json');
  await page.locator('.mrow-chip', { hasText: 'Sneaky' }).click();
  await page.getByRole('button', { name: 'Forget it' }).click();
  await expect(page.locator('.mrow-chip', { hasText: 'Sneaky' })).toHaveCount(1);
  await page.getByRole('button', { name: 'Forget it for good' }).click();
  await expect(page.locator('.mrow-chip', { hasText: 'Sneaky' })).toHaveCount(0);
  await expect(slot(page, 9)).toHaveClass(/mrow-empty/);
});

test('on a phone the row scrolls with its two tools in reach, and the chat is a sheet over the foot', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page);
  const tools = page.getByRole('button', { name: 'Teach a new move (T)' });
  await expect(tools).toBeInViewport();
  await expect(page.getByRole('button', { name: 'Your moves (E)' })).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await tools.click();
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a move' });
  // (once it has come up: across the whole width, its foot at the screen's foot)
  await expect.poll(async () => { const place = await chat.boundingBox(); return place && Math.round(place.y + place.height); }).toBe(844);
  const place = await chat.boundingBox();
  expect(place!.x).toBe(0);
  expect(Math.round(place!.width)).toBe(390);
  expect(place!.height).toBeGreaterThan(400);
});

test('the slot the lamp is at keeps its orange edge while the pointer is still on it', async ({ page }) => {
  await open(page);
  await expect(page.locator('.cpage-up')).toBeVisible({ timeout: 60_000 });
  await slot(page, 5).click();
  await expect(slot(page, 5)).toHaveClass(/mrow-on/);
  // (the pointer has not moved off the slot it pressed)
  await expect.poll(() => slot(page, 5).evaluate((el) => getComputedStyle(el).borderTopColor)).toBe('rgb(255, 106, 43)');
});

test('the AI is picked in the chat\'s head: the free one first, another from the next message on, remembered, and one that is not ready says what it needs', async ({ page }) => {
  const asked: (string | undefined)[] = [];
  await open(page, { ais: AIS, ai: 'deepseek', heard: (body) => asked.push(body.ai) });
  await page.getByRole('button', { name: 'Teach a new move (T)' }).click();
  const box = page.getByLabel('Tell your lamp what to try');
  const pick = page.locator('.aipick-button');
  await expect(pick).toHaveText('DeepSeek');
  await expect(pick).toHaveAccessibleName('The AI: DeepSeek, free. Change it');
  await box.fill('a peek');
  await box.press('Enter');
  await expect(page.locator('[data-try="1"]')).toBeVisible();
  // (its menu: every AI and whose it is, the chosen one ticked, whole on the screen though the pane is a short one)
  await pick.click();
  const menu = page.getByRole('menu', { name: 'The AI your lamp thinks with' });
  await expect(menu.getByRole('menuitemradio')).toHaveText(['DeepSeekfree', 'Opus 5.5your Claude plan', 'Sonnet 5.5your Claude plan']);
  await expect(menu.getByRole('menuitemradio', { checked: true })).toHaveText('DeepSeekfree');
  await expect(menu).toContainText('It answers from your next message.');
  const place = (await menu.boundingBox())!;
  expect(place.y).toBeGreaterThanOrEqual(0);
  expect(place.y + place.height).toBeLessThanOrEqual(900);
  expect(place.x + place.width).toBeLessThanOrEqual(1440);
  // (Escape closes the menu alone: the chat stays)
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(page.getByRole('complementary', { name: 'Teach your lamp a move' })).toBeVisible();
  await pick.click();
  await menu.getByRole('menuitemradio', { name: /Opus 5\.5/ }).click();
  await expect(menu).toBeHidden();
  await expect(pick).toHaveText('Opus 5.5');
  await expect(pick).toHaveAccessibleName('The AI: Opus 5.5. Change it');
  await box.fill('slower');
  await box.press('Enter');
  await expect(page.locator('[data-try="2"]')).toBeVisible();
  expect(asked).toEqual(['deepseek', 'claude:claude-opus-5-5']);
  // (remembered in this browser)
  await page.reload();
  await page.getByRole('button', { name: 'Teach a new move (T)' }).click();
  await expect(pick).toHaveText('Opus 5.5');
  // (one the person has not signed in for: what it needs is said over the box, and nothing can be sent to it)
  await pick.click();
  await menu.getByRole('menuitemradio', { name: /Sonnet 5\.5/ }).click();
  await expect(page.getByRole('alert')).toHaveText('To use Claude, sign in to Claude Code on this computer once.');
  await box.fill('a wave');
  await expect(page.getByRole('button', { name: 'Send' })).toBeDisabled();
});

test('a browser that kept moves under the old names starts with a fresh row and no error, and what it kept before is left as it was', async ({ page }) => {
  const faults: string[] = [];
  page.on('pageerror', (error) => faults.push(error.message));
  page.on('console', (line) => { if (line.type() === 'error') faults.push(line.text()); });
  // (as the page kept them for the first lamp software's body: a move of its own in slot 9, its poses in that body's units)
  const before = {
    'lampschool.skills.v1': JSON.stringify([{ id: 'own:old1', name: 'strict_no', label: 'Strict no', title: 'A firm no', mark: 'shake', own: true,
      move: { fps: 30, frames: [[-2.4, 29.8, 27.1, -26.3, 8.2], [40, 29.8, 27.1, -26.3, 8.2], [-2.4, 29.8, 27.1, -26.3, 8.2]], light: [{ t: 0, color: '#ff4d3d', effect: 'solid', speed: 1 }], sounds: [] } }]),
    'lampschool.row.v1': JSON.stringify({ slots: ['own:old1', 'lamp:nod', 'lamp:music_groove', null, null, null, null, null, null], seen: ['own:old1', 'lamp:nod', 'lamp:music_groove'] }),
  };
  await page.addInitScript((kept) => { for (const [key, value] of Object.entries(kept)) if (window.localStorage.getItem(key) === null) window.localStorage.setItem(key, value); }, before);
  await open(page);
  for (const [n, name] of [[1, 'Hello'], [2, 'Yes'], [3, 'No'], [4, 'Curious'], [5, 'Big sneeze'], [6, 'Peekaboo'], [7, 'Double take'], [8, 'Disco']] as const) {
    await expect(slot(page, n).locator('.mrow-name')).toHaveText(name);
  }
  await expect(slot(page, 9)).toHaveClass(/mrow-empty/);
  await page.keyboard.press('e');
  await expect(page.getByRole('dialog', { name: 'Your moves' }).locator('.mrow-chip')).toHaveCount(EVERY);
  await expect(page.locator('.mrow-chip', { hasText: 'Strict no' })).toHaveCount(0);
  // (a move put into the row is kept under the new names, and the old ones are as they were)
  await page.getByPlaceholder('Search your moves').fill('waltz');
  await page.getByPlaceholder('Search your moves').press('Enter');
  await page.keyboard.press('9');
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Waltz');
  const now = await page.evaluate(() => Object.fromEntries(Object.keys(window.localStorage).map((key) => [key, window.localStorage.getItem(key)])));
  expect(now['lampschool.skills.v1']).toBe(before['lampschool.skills.v1']);
  expect(now['lampschool.row.v1']).toBe(before['lampschool.row.v1']);
  expect(JSON.parse(now['lampschool.row.v2']!).slots[8]).toBe('lamp:dance_waltz');
  await page.reload();
  await expect(slot(page, 9).locator('.mrow-name')).toHaveText('Waltz');
  await expect(slot(page, 1).locator('.mrow-name')).toHaveText('Hello');
  expect(faults).toEqual([]);
});

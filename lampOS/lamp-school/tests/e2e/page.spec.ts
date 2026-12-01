// The page, used as a person uses it, in a real browser: the row of skills, the search that fills it, the plus that
// opens a chat, a try played and kept. The backend is stood in for here (its answers written out below), so that these
// run with no model: the chat with the real lamp is tried by scripts/try-agent.mjs.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';

// (every skill a visitor starts with: the lamp's 28 recorded moves and the ones taught at the school)
const EVERY = 28 + (JSON.parse(readFileSync(new URL('../../src/lamp/taught.json', import.meta.url), 'utf8')) as unknown[]).length;

const HOME = [-2.4, 29.8, 27.1, -26.3, 8.2];
// (a small move: the head down and up again, 1.2 s)
const frames = Array.from({ length: 37 }, (_, i) => {
  const u = Math.sin((i / 36) * Math.PI);
  return [HOME[0], HOME[1], HOME[2], Math.round((HOME[3] + 22 * u) * 100) / 100, HOME[4]];
});
const move = { fps: 30, frames, light: [{ t: 0, color: '#ffb347', effect: 'breathing', speed: 0.5 }], sounds: [] };
const report = { ok: true, problems: [], notes: [], seconds: 1.2, lean: 9.1, asked: 60, reads: [] };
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
      : [{ type: 'doing', what: 'trying it' }, { type: 'attempt', n: turn, move, report }, { type: 'text', text: 'Like this?' }, { type: 'done' }];
    await route.fulfill({ status: 200, headers: { 'Content-Type': 'text/event-stream' }, body: stream(events) });
  });
  await page.goto('/');
  await expect(page.locator('.srow-slots')).toBeVisible();
}
const slot = (page: Page, n: number) => page.locator(`.srow-slot[data-slot="${n}"]`);

test('a new row holds eight of the lamp\'s own, the ninth free, then the search and the plus', async ({ page }) => {
  await open(page);
  await expect(page.locator('.srow-slot[data-slot]')).toHaveCount(9);
  for (const [n, name] of [[1, 'Hello'], [2, 'Yes'], [3, 'No'], [4, 'Curious'], [5, 'Big sneeze'], [6, 'Peekaboo'], [7, 'Double take'], [8, 'Disco']] as const) {
    await expect(slot(page, n).locator('.srow-name')).toHaveText(name);
  }
  await expect(slot(page, 9)).toHaveClass(/srow-empty/);
  await expect(page.getByRole('button', { name: 'Your skills (E)' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Teach a new skill (T)' })).toBeVisible();
  await expect(page.locator('h1')).toHaveText('Lamp School');
});

test('a press on a slot, or its number, and the lamp does it: that slot alone is lit, and the line says what it is', async ({ page }) => {
  await open(page);
  await expect(page.locator('.cpage-up')).toBeVisible({ timeout: 60_000 });      // (the lamp is on its desk)
  await slot(page, 2).click();
  await expect(slot(page, 2)).toHaveClass(/srow-on/);
  await expect(page.locator('.srow-line')).toHaveText('Yes · Nods');
  await page.keyboard.press('3');
  await expect(slot(page, 3)).toHaveClass(/srow-on/);
  await expect(page.locator('.srow-on')).toHaveCount(1);
  // (it ends by itself, and nothing is lit)
  await expect(page.locator('.srow-on')).toHaveCount(0, { timeout: 20_000 });
  // (and with nothing pointed at and nothing playing, the line says nothing: never the name of what was pressed before)
  await page.mouse.move(720, 300);
  await expect(page.locator('.srow-line')).toHaveText('');
});

test('the search shows every skill; one is put into a slot by pressing it and a number, or by dragging it there, and is kept', async ({ page }) => {
  await open(page);
  await page.keyboard.press('e');
  const list = page.getByRole('dialog', { name: 'Your skills' });
  await expect(list.locator('.srow-chip')).toHaveCount(EVERY);
  await expect(list.locator('.srow-chip-in')).toHaveCount(8);
  await page.getByPlaceholder('Search your skills').fill('waltz');
  await expect(list.locator('.srow-chip')).toHaveCount(1);
  await page.getByPlaceholder('Search your skills').press('Enter');
  await expect(page.locator('.srow-line')).toHaveText('Waltz · press a slot or a number to put it there');
  await page.keyboard.press('9');
  await expect(list).toBeHidden();
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('Waltz');
  // (dragged: Sad onto the first slot, in Hello's place)
  await page.getByRole('button', { name: 'Your skills (E)' }).click();
  // (the list stands in the row's middle from the moment it opens: it never comes in from the side)
  const middle = async () => { const place = await list.boundingBox(); return place && Math.round(place.x + place.width / 2); };
  expect(await middle()).toBe(720);
  await list.locator('.srow-chip', { hasText: 'Sad' }).dragTo(slot(page, 1));
  await expect(slot(page, 1).locator('.srow-name')).toHaveText('Sad');
  await page.reload();
  await expect(slot(page, 1).locator('.srow-name')).toHaveText('Sad');
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('Waltz');
  // (a press anywhere else closes the list)
  await page.keyboard.press('e');
  await expect(list).toBeVisible();
  await page.locator('h1').click({ force: true });
  await expect(list).toBeHidden();
});

test('the plus opens a new chat; the lamp tries what it is told, and what is liked is kept in the row', async ({ page }) => {
  await open(page);
  await page.getByRole('button', { name: 'Teach a new skill (T)' }).click();
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a skill' });
  await expect(chat).toBeVisible();
  await expect(chat.locator('.cchat-robot').first()).toContainText('What should I learn?');
  const box = chat.getByRole('textbox');
  await expect(box).toBeFocused();
  await box.fill('a sneaky peek');
  await box.press('Enter');
  await expect(chat.locator('.msg-you')).toHaveText('a sneaky peek');
  await expect(chat.locator('[data-try="1"]')).toContainText('Try 1');
  await expect(chat.locator('.cchat-robot').last()).toHaveText('Like this?');
  // (the skill being taught has the free slot at once)
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('New skill');
  await expect(slot(page, 9)).toHaveClass(/srow-learning/);
  await box.fill('good lamp');
  await box.press('Enter');
  await expect(chat.locator('.cchat-kept')).toContainText('Kept as Sneaky');
  await expect(chat.locator('.cchat-kept')).toContainText('slot 9');
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('Sneaky');
  await expect(slot(page, 9)).not.toHaveClass(/srow-learning/);
  // (kept in this browser: there after a reload, and among every skill as the player's own)
  await page.reload();
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('Sneaky');
  await page.keyboard.press('e');
  await expect(page.locator('.srow-chip', { hasText: 'Sneaky' }).locator('.srow-chip-own')).toHaveText('yours');
});

test('Esc puts the chat away with what was written kept, T brings it back, and the plus starts another', async ({ page }) => {
  await open(page);
  await page.keyboard.press('t');
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a skill' });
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
  await page.getByRole('button', { name: 'Teach a new skill (T)' }).click();
  await expect(page.locator('[data-try]')).toHaveCount(0);
  await expect(page.getByRole('complementary', { name: 'Teach your lamp a skill' }).getByRole('textbox')).toHaveValue('');
  // (the skill that was being taught is not kept, and its slot is free again)
  await expect(slot(page, 9)).toHaveClass(/srow-empty/);
});

test('a skill of one\'s own can be forgotten, on a second press', async ({ page }) => {
  await open(page);
  await page.keyboard.press('t');
  const box = page.getByRole('complementary', { name: 'Teach your lamp a skill' }).getByRole('textbox');
  await box.fill('a sneaky peek');
  await box.press('Enter');
  await expect(page.locator('[data-try="1"]')).toBeVisible();
  await box.fill('keep it');
  await box.press('Enter');
  await expect(slot(page, 9).locator('.srow-name')).toHaveText('Sneaky');
  await page.keyboard.press('Escape');
  await page.keyboard.press('e');
  await page.locator('.srow-chip', { hasText: 'Sneaky' }).click();
  await expect(page.getByRole('button', { name: 'Get its file' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Send to my lamp' })).toBeVisible();
  await page.getByRole('button', { name: 'Forget it' }).click();
  await expect(page.locator('.srow-chip', { hasText: 'Sneaky' })).toHaveCount(1);
  await page.getByRole('button', { name: 'Forget it for good' }).click();
  await expect(page.locator('.srow-chip', { hasText: 'Sneaky' })).toHaveCount(0);
  await expect(slot(page, 9)).toHaveClass(/srow-empty/);
});

test('on a phone the row scrolls with its two tools in reach, and the chat is a sheet over the foot', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page);
  const tools = page.getByRole('button', { name: 'Teach a new skill (T)' });
  await expect(tools).toBeInViewport();
  await expect(page.getByRole('button', { name: 'Your skills (E)' })).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await tools.click();
  const chat = page.getByRole('complementary', { name: 'Teach your lamp a skill' });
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
  await expect(slot(page, 5)).toHaveClass(/srow-on/);
  // (the pointer has not moved off the slot it pressed)
  await expect.poll(() => slot(page, 5).evaluate((el) => getComputedStyle(el).borderTopColor)).toBe('rgb(255, 106, 43)');
});

test('the AI is picked in the chat\'s head: the free one first, another from the next message on, remembered, and one that is not ready says what it needs', async ({ page }) => {
  const asked: (string | undefined)[] = [];
  await open(page, { ais: AIS, ai: 'deepseek', heard: (body) => asked.push(body.ai) });
  await page.getByRole('button', { name: 'Teach a new skill (T)' }).click();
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
  await expect(page.getByRole('complementary', { name: 'Teach your lamp a skill' })).toBeVisible();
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
  await page.getByRole('button', { name: 'Teach a new skill (T)' }).click();
  await expect(pick).toHaveText('Opus 5.5');
  // (one the person has not signed in for: what it needs is said over the box, and nothing can be sent to it)
  await pick.click();
  await menu.getByRole('menuitemradio', { name: /Sonnet 5\.5/ }).click();
  await expect(page.getByRole('alert')).toHaveText('To use Claude, sign in to Claude Code on this computer once.');
  await box.fill('a wave');
  await expect(page.getByRole('button', { name: 'Send' })).toBeDisabled();
});

test('a skill is sent to a real lamp: with none connected the lamp\'s panel asks for one, and the skill goes as soon as it is', async ({ page }) => {
  const sent: { lamp: { address: string; token?: string }; skill: { id: string; name: string }; move: { frames: number[][] } }[] = [];
  await page.route('**/api/lamp/connect', async (route) => {
    const asked = route.request().postDataJSON() as { address: string; password: string };
    if (asked.password !== 'right') { await route.fulfill({ status: 401, json: { error: 'That password was not taken.' } }); return; }
    await route.fulfill({ json: { lamp: { address: asked.address, kind: 'lamp', token: 'a-session' }, recordings: 29 } });
  });
  await page.route('**/api/lamp/send', async (route) => {
    sent.push(route.request().postDataJSON());
    await route.fulfill({ json: { as: 'school_big_sneeze', seconds: 5.8, uploaded: true } });
  });
  await open(page);
  // (the lamp's own button, by the sound: nothing connected yet)
  const lamp = page.getByRole('button', { name: 'Your lamp' });
  await expect(lamp).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('e');
  const list = page.getByRole('dialog', { name: 'Your skills' });
  await list.getByRole('button', { name: /^Big sneeze/ }).click();
  await list.getByRole('button', { name: 'Send to my lamp' }).click();
  const panel = page.getByRole('dialog', { name: 'Your lamp' });
  await expect(panel).toContainText('Big sneeze goes to it as soon as it is connected.');
  await panel.getByLabel('Your lamp\'s address').fill('lamp-52e6.local');
  await panel.getByLabel('Its password').fill('wrong');
  await panel.getByRole('button', { name: 'Connect' }).click();
  await expect(panel.getByRole('alert')).toHaveText('That password was not taken.');
  expect(sent).toHaveLength(0);
  await panel.getByLabel('Its password').fill('right');
  await panel.getByRole('button', { name: 'Connect' }).click();
  await expect(panel).toContainText('lamp-52e6.local');
  await expect(panel).toContainText('Connected');
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0].lamp).toMatchObject({ address: 'lamp-52e6.local', token: 'a-session' });
  expect(sent[0].skill).toMatchObject({ id: 'lamp:big_sneeze', name: 'big_sneeze' });
  expect(sent[0].move.frames.length).toBeGreaterThan(60);
  // (the lamp is remembered in this browser, its password never: what is kept is where it is and the session it gave)
  const kept = await page.evaluate(() => window.localStorage.getItem('lampschool.lamp.v1'));
  expect(JSON.parse(kept!)).toEqual({ address: 'lamp-52e6.local', kind: 'lamp', token: 'a-session' });
  expect(kept).not.toContain('right');
  await page.reload();
  await page.getByRole('button', { name: 'Your lamp' }).click();
  await expect(page.getByRole('dialog', { name: 'Your lamp' })).toContainText('Connected');
  await page.getByRole('dialog', { name: 'Your lamp' }).getByRole('button', { name: 'Disconnect' }).click();
  expect(await page.evaluate(() => window.localStorage.getItem('lampschool.lamp.v1'))).toBeNull();
});

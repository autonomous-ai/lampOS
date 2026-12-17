import { expect, test } from '@playwright/test';

test('the moving robot opens Customize, the room and orbit drags do not', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', e => { if (e.type() === 'error') errors.push(e.text()); });
  await page.addInitScript(() => {
    document.addEventListener('mirror:model', e => {
      const { model, camera } = (e as CustomEvent).detail;
      if (model.isGroup && camera.isCamera) document.body.dataset.hasModel = 'true';
    }, true);
  });
  await page.goto('/');
  const field = page.getByLabel('Display name', { exact: true });
  await page.evaluate(() => window.mirror!.ready);
  await expect(page.locator('body')).toHaveAttribute('data-has-model', 'true');
  await expect(page.locator('#side #fold-learn + #fold-customize:not([open])')).toBeInViewport();
  await expect(field).toBeHidden();
  await page.click('#lamp-name');
  await expect(field).toBeVisible();
  await page.click('#menu');
  await page.getByRole('checkbox', {name:'Customize',exact:true}).uncheck();
  await page.click('#menu');
  await page.mouse.click(740, 200);
  await expect(field).toBeHidden();
  // Stationary base at 1280 × 860.
  await page.locator('#stage').evaluate(canvas => {
    canvas.addEventListener('mirror:lamp-pick', event => event.preventDefault(), { once: true });
  });
  await page.mouse.click(586, 534);
  await expect(field).toBeHidden();
  await page.mouse.click(586, 534);
  await expect(field).toBeFocused();
  await field.fill('<b>Lotus</b>');
  const badge = page.locator('#lamp-name');
  await expect(badge).toHaveText('<b>Lotus</b>');
  await expect(badge.locator('b')).toHaveCount(0);
  const finish = (name: string) => page.getByRole('button', { name, exact: true });
  await expect(finish('Terrazzo')).toBeHidden();
  await page.getByRole('button', { name: /^Pattern/ }).click();
  await finish('Terrazzo').click();
  await expect(finish('Terrazzo')).toHaveAttribute('aria-pressed', 'true');
  await finish('Match').click();
  const title = page.locator('#fold-customize summary');
  await title.click();
  await expect(field).toBeHidden();
  await title.press('Alt+ArrowRight');
  await expect(page.locator('#messages #fold-customize:not([open])')).toBeVisible();
  await page.reload();
  await expect(page.locator('#messages #fold-customize:not([open])')).toBeVisible();
  await page.evaluate(() => window.mirror!.ready);
  // (The pane is folded, so find the button by its title, not its role.)
  await expect(page.locator('#customize-body .rings button[aria-label="Match"]')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#customize-body .rings button[aria-label="Match"]')).toHaveAttribute('title', /follows the robot/);
  const [r,g,b] = await page.evaluate(() => window.mirror!.ring());
  expect(g/r).toBeCloseTo(0x66/0xe4);
  expect(b/r).toBeCloseTo(0x4f/0xe4);
  await expect(badge).toHaveText('<b>Lotus</b>', { timeout: 45000 });
  await badge.click();
  await expect(field).toHaveValue('<b>Lotus</b>');
  await expect(finish('Terrazzo')).toHaveAttribute('aria-pressed', 'true');
  // A colour replaces the pattern and comes in satin; a finish keeps the colour; the ring follows the colour.
  await finish('Midnight blue').click();
  await expect(finish('Terrazzo')).toHaveAttribute('aria-pressed', 'false');
  await expect(finish('Satin')).toHaveAttribute('aria-pressed', 'true');
  await finish('Chrome').click();
  await expect(finish('Midnight blue')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#picked-finish')).toHaveText('Chrome');
  const [r2, g2, b2] = await page.evaluate(() => window.mirror!.ring());
  expect(r2/b2).toBeCloseTo(0x1d/0x4f, 1);
  expect(g2/b2).toBeCloseTo(0x2b/0x4f, 1);
  await page.reload();
  await page.evaluate(() => window.mirror!.ready);
  await expect(finish('Chrome')).toHaveAttribute('aria-pressed', 'true');
  await expect(finish('Midnight blue')).toHaveAttribute('aria-pressed', 'true');
  await finish('Original').click();
  await expect(finish('Original')).toHaveAttribute('aria-pressed', 'true');
  await expect(finish('Chrome')).toHaveAttribute('aria-pressed', 'false');
  await expect(finish('Live')).toHaveAttribute('aria-pressed', 'true');
  // A gradient goes around the ring: its lights differ.
  await finish('Sunset').click();
  const lights = await page.evaluate(() => window.mirror!.ringAll());
  expect(new Set(lights.map(l => l.map(v => v.toFixed(2)).join())).size).toBeGreaterThan(8);
  await page.keyboard.press('Escape');
  await expect(field).toBeHidden();
  await page.mouse.move(586, 534);
  await page.mouse.down();
  await page.mouse.move(610, 534);
  await page.mouse.move(586, 534);
  await page.mouse.up();
  await expect(field).toBeHidden();
  expect(errors).toEqual([]);
});

test('the panel remains usable when browser storage is blocked', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(window, 'localStorage', { get() { throw new Error('blocked'); } }));
  await page.goto('/');
  await expect(page.locator('#display-name')).toBeAttached({ timeout: 45000 });
  await page.locator('#menu').click();
  const toggle = page.locator('#panel-menu').getByRole('checkbox', { name: 'Customize' });
  await toggle.uncheck();
  await expect(page.locator('#fold-customize')).toBeHidden();
  await toggle.check();
  await expect(page.getByText(/Storage unavailable/)).toBeVisible();
  await page.locator('#display-name').fill('Mango');
  await expect(page.locator('#lamp-name')).toHaveText('Mango');
});

test('on a phone, tapping the name opens Customize without raising the keyboard', async ({ browser, baseURL }) => {
  const phone = await browser.newContext({ baseURL, viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await phone.newPage();
  await page.goto('/');
  await expect(page.locator('#display-name')).toBeAttached({ timeout: 45000 });
  await page.locator('#lamp-name').tap();
  await expect(page.locator('#display-name')).toBeVisible();
  await expect(page.locator('#display-name')).not.toBeFocused();
  await phone.close();
});

test('each row of swatches is one Tab stop, and arrow keys move and pick within it', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#display-name')).toBeAttached({ timeout: 45000 });
  await page.locator('#lamp-name').click();
  const colours = page.getByRole('group', { name: 'Robot colour' });
  const finishes = page.getByRole('group', { name: 'Robot finish' });
  await expect(colours.locator('button[tabindex="0"]')).toHaveCount(1);
  await colours.getByRole('button').first().focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  const third = colours.getByRole('button').nth(2);
  await expect(third).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(third).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('End');
  await expect(colours.getByRole('button').last()).toBeFocused();
  // Tab leaves the row for the next row's chosen swatch, not the next colour.
  await page.keyboard.press('Tab');
  await expect(finishes.locator('button[aria-pressed="true"]')).toBeFocused();
  // Coming back, the row keeps the swatch last reached.
  await page.keyboard.press('Shift+Tab');
  await expect(colours.getByRole('button').last()).toBeFocused();
});

test('make a skin, share it by link to a fresh browser, and open a photo as a skin', async ({ browser, baseURL }) => {
  test.setTimeout(480_000);   // (two pages draw the room in software here)
  const context = await browser.newContext({ permissions: ['clipboard-read', 'clipboard-write'] });
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(baseURL!);
  await page.evaluate(() => window.mirror!.ready);
  const button = (name: string) => page.locator('#customize-body').getByRole('button', { name, exact: true });
  await page.click('#lamp-name');   // (Customize starts folded)
  await page.getByRole('button', { name: /^Pattern/ }).click();
  await button('Make your own').click();
  const maker = page.locator('#customize-body .maker');
  await maker.getByLabel('Name').fill('Night Sky');
  await maker.getByLabel('Pattern').selectOption('stars');
  await maker.getByLabel('Colour 1').fill('#101830');
  await maker.getByLabel('Shine').fill('80');
  await maker.getByRole('button', { name: 'Save' }).click();
  await expect(maker).toBeHidden();
  await expect(button('Night Sky')).toHaveAttribute('aria-pressed', 'true');
  await button('Copy link').click();
  await expect(page.locator('#customize-body [role=status]')).toContainText('Link copied');
  const link = await page.evaluate(() => navigator.clipboard.readText());
  expect(link).toMatch(/#skin=[A-Za-z0-9_-]+$/);

  // Someone else opens the link: the skin is theirs and chosen, and the address is clean again.
  const friend = await browser.newPage();
  await friend.goto(link);
  await friend.evaluate(() => window.mirror!.ready);
  // The link unfolds Customize, so they see what came.
  await expect(friend.locator('#customize-body').getByRole('button', { name: 'Night Sky', exact: true })).toBeVisible();
  await expect(friend.locator('#customize-body').getByRole('button', { name: 'Night Sky', exact: true })).toHaveAttribute('aria-pressed', 'true');
  expect(new URL(friend.url()).hash).toBe('');
  await friend.reload();
  await friend.evaluate(() => window.mirror!.ready);
  await expect(friend.locator('#customize-body').getByRole('button', { name: 'Night Sky', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await friend.close();

  // A picture becomes a photo skin; a file that is not a skin is turned away; Remove takes a skin of your own away.
  const red = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==', 'base64');
  const file = page.locator('#customize-body .skin-tools input[type=file]');
  await file.setInputFiles({ name: 'Beach towel.png', mimeType: 'image/png', buffer: red });
  await expect(button('Beach towel')).toHaveAttribute('aria-pressed', 'true');
  await expect(button('Copy link')).toBeDisabled();
  await file.setInputFiles({ name: 'notes.json', mimeType: 'application/json', buffer: Buffer.from('{"id":"x"}') });
  await expect(page.locator('#customize-body [role=status]')).toContainText('not a skin');
  await button('Remove').click();
  await expect(button('Beach towel')).toHaveCount(0);
  expect(errors).toEqual([]);
  await context.close();
});

test('the ring row explains disabled Match to keyboard users', async ({ page }) => {
  await page.goto('/?quality=low');
  await page.click('#lamp-name');
  const row = page.getByRole('group', { name: 'Ring colour' });
  const match = row.getByRole('button', { name: 'Match', exact: true });
  const hint = page.getByText('Match: pick a colour or a pattern first', { exact: true });
  await expect(match).toBeDisabled();
  await row.getByRole('button', { name: 'Live', exact: true }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(row.getByRole('button', { name: 'Sunset' })).toBeFocused();
  await expect(row).toHaveAccessibleDescription('Match: pick a colour or a pattern first');
  await expect(hint).toBeVisible();
  await page.keyboard.press('Shift+Tab');
  await expect(hint).toBeHidden();
  await page.getByRole('group', { name: 'Robot colour' }).getByRole('button').first().click();
  await expect(match).toBeEnabled();
  await row.getByRole('button', { name: 'Live', exact: true }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(match).toBeFocused();
  await expect(row).toHaveAccessibleDescription('');
  await expect(hint).toBeHidden();
});

import type { Camera, Group, Mesh, MeshStandardMaterial } from 'three';
import { expect, test } from '@playwright/test';

test('tour, internal markers, model picking, examples and live program map', async ({ page }) => {
  await page.addInitScript(() => {
    document.addEventListener('mirror:model', event => {
      const { model, camera } = (event as CustomEvent<{ model: Group; camera: Camera }>).detail;
      const base = model.getObjectByName('1_base_yaw')!;
      const mesh = base.children.find(child => (child as Mesh).isMesh) as Mesh;
      const original = new Map<Mesh, unknown>();
      model.traverse(node => {
        if ((node as Mesh).isMesh) original.set(node as Mesh, (node as Mesh).material);
      });
      Object.assign(window, {
        aim() {
          mesh.geometry.computeBoundingSphere();
          const pt = mesh.localToWorld(mesh.geometry.boundingSphere!.center.clone()).project(camera);
          return { x: (1 + pt.x) * innerWidth / 2, y: (1 - pt.y) * innerHeight / 2 };
        },
        tinted: (level = .65) => [...original].some(([part, before]) =>
          part.material !== before && (part.material as MeshStandardMaterial).emissiveIntensity === level),
        outlines() {
          let count = 0;
          model.traverse(node => {
            const material = (node as Mesh).material as MeshStandardMaterial | undefined;
            if ((node as Mesh).isMesh && !original.has(node as Mesh) && material?.type === 'MeshBasicMaterial') count++;
          });
          return count;
        },
      });
    }, true);
  });
  await page.goto('/?quality=low');
  const tour = page.locator('#learn-tour');
  await expect(tour).toContainText('This is Lamp, live.');
  await expect(tour.getByRole('button', { name: 'Back' })).toBeDisabled();
  for (let i = 1; i < 5; i++) {
    await expect(tour.locator('[aria-current=step]')).toHaveAttribute('aria-label', new RegExp(`^Step ${i} of 5`));
    await tour.getByRole('button', { name: 'Next' }).click();
  }
  await tour.getByRole('button', { name: 'Step 2 of 5: It senses' }).click();
  await expect(tour.locator('h4')).toHaveText('It senses');
  await tour.getByRole('button', { name: 'Step 4 of 5: Listen, Ask, Do' }).click();
  await expect(tour.locator('.tour-small')).toHaveText('topic · service · action');
  await expect(tour).not.toContainText('tool');
  // The last step sends a first-timer to the lessons.
  await tour.getByRole('button', { name: 'Step 5 of 5: Write your first program' }).click();
  await expect(tour).toContainText('Lessons has 4 short programs');
  await tour.getByRole('button', { name: 'Start a lesson' }).click();
  await expect(page.locator('#learn-body .learn-lessons button')).toHaveCount(4);
  // The tour comes back from Learn's header without folding the pane.
  await page.locator('#fold-learn > summary').getByRole('button', { name: 'Tour' }).click();
  await expect(tour).toBeVisible();
  await expect(page.locator('#fold-learn')).toHaveAttribute('open', '');
  await page.keyboard.press('Escape');
  await expect(tour).toBeHidden();
  await expect(page.locator('#learn-body')).toBeVisible();
  await page.locator('#learn-body').getByRole('button', { name: 'Parts' }).click();
  // Sound's meter also reads ears/level; fold it so the map's own watch shows.
  await page.click('#fold-sound > summary');
  const box = page.locator('#learn-body');
  await expect(page.locator('.learn-pin')).toHaveCount(3, { timeout: 30000 });
  await page.locator('.learn-pin[title="Speaker"]').click();
  await expect(box.locator('h3')).toHaveText('Speaker');
  const speaker = page.locator('#devices [data-device=speaker]');
  await speaker.click();
  await expect(box.getByText('Try · Say hi')).toBeDisabled();
  await speaker.click();
  await box.getByText('Try · Say hi').click();
  await expect(box.locator('output')).toContainText('spoken');
  await box.getByText('JavaScript').click();
  await expect(box.locator('pre')).toContainText('robot.call("voice/say"');
  await box.getByText('Parts', { exact: true }).click();
  await box.getByText('Camera', { exact: true }).click();
  await expect(box).not.toContainText('Someone arrives');
  const reading = box.locator('.learn-reading');
  await expect(reading).toContainText(/Someone is here|Nobody here/);
  await page.locator('#devices [data-device=camera]').click();
  await expect(reading).toHaveCount(0);
  expect(await page.evaluate(() => window.mirror!.link.reading('room/presence'))).toBe(false);
  const { x, y } = await page.evaluate(() => (window as unknown as { aim(): { x: number; y: number } }).aim());
  await page.evaluate(() => {
    const canvas = document.getElementById('stage')!;
    canvas.addEventListener('click', () => performance.mark('pick'), true);
    canvas.addEventListener('click', () => performance.measure('card', 'pick'));
  });
  type Probe = { tinted(level?: number): boolean; outlines(): number };
  const probe = <T,>(fn: (w: Probe) => T) =>
    page.evaluate(source => new Function('w', 'return (' + source + ')(w)')(window), fn.toString()) as Promise<T>;
  // Hover gives a soft tint and a pointer before any click.
  await box.getByText('Parts', { exact: true }).click();
  expect(await probe(w => w.outlines())).toBe(0);
  await page.mouse.move(x, y);
  await expect.poll(() => probe(w => w.tinted(.3))).toBe(true);
  await expect(page.locator('#stage')).toHaveCSS('cursor', 'pointer');
  await page.mouse.click(x, y);
  await page.mouse.click(x, y);
  console.log('Pick to card (ms)', await page.evaluate(() => performance.getEntriesByName('card').map(e => e.duration)));
  // The shoulder can cover the base as the robot moves.
  await expect(box.locator('h3')).toHaveText(/^(Yaw|Shoulder)$/);
  const tinted = () => page.evaluate(() => (window as unknown as { tinted(): boolean }).tinted());
  expect(await tinted()).toBe(true);
  expect(await probe(w => w.outlines())).toBeGreaterThan(0);
  await page.mouse.move(2, 2);
  // The map stays off sound and pictures: whoever else reads the microphone, the map adds no reader of its own.
  const audio = () => page.evaluate(() => window.mirror!.link.reading('mic1/audio'));
  const before = await audio();
  await box.getByText('How it works').click();
  await expect(page.locator('.learn-pin')).toHaveCount(0);
  expect(await tinted()).toBe(false);
  expect(await probe(w => w.outlines())).toBe(0);
  // The live map: senses, thinks and does, in plain words; a program glows when its news arrives.
  const map = box.getByLabel("Live map of the robot's programs");
  await expect(map.locator('h4')).toHaveText(['Senses', 'Thinks', 'Does']);
  const moves = map.getByRole('button', { name: 'Moves body' });
  await expect.poll(() => moves.evaluate(node => node.getAnimations().length)).toBeGreaterThan(0);
  // News in words under a row, drawn once: the same news again does not fade the line in again.
  const news = map.locator('.learn-news:visible').first();
  await expect(news).toContainText(':', { timeout: 15000 });
  // Compare consecutive renders of the same row. Between two samples the news can
  // change from A to B and back to A, or a different row can become visible first.
  const lines = await news.evaluate(async node => {
    const history = [node.textContent];
    const observer = new MutationObserver(records => {
      for (const record of records) {
        history.push(Array.from(record.addedNodes, child => child.textContent).join(''));
      }
    });
    observer.observe(node, { childList: true });
    await new Promise(resolve => setTimeout(resolve, 2500));
    observer.disconnect();
    return history;
  });
  for (let i = 1; i < lines.length; i++) expect(lines[i]).not.toBe(lines[i - 1]);
  // Every row stays readable: steady topics arriving together each second do not keep fading it in again.
  const fades = await map.evaluate(async node => {
    const old = Element.prototype.animate;
    let count = 0;
    Element.prototype.animate = function (frames, options) {
      if (this instanceof HTMLElement && this.classList.contains('learn-news') && node.contains(this)) count++;
      return old.call(this, frames, options);
    };
    await new Promise(resolve => setTimeout(resolve, 3000));
    Element.prototype.animate = old;
    return count;
  });
  expect(fades).toBeLessThanOrEqual(5);
  // A chip glows for news, not for the same state said again each second.
  const glows = await map.evaluate(async node => {
    const old = Element.prototype.animate;
    const counts = new Map<Element, number>();
    Element.prototype.animate = function (frames, options) {
      if (this.classList.contains('learn-chip') && node.contains(this)) counts.set(this, (counts.get(this) ?? 0) + 1);
      return old.call(this, frames, options);
    };
    await new Promise(resolve => setTimeout(resolve, 6000));
    Element.prototype.animate = old;
    return [...counts.values()];
  });
  // About once a second would be 4 or more in 6 s for most programs; news comes to a few at a time.
  expect(glows.filter(n => n >= 4).length).toBeLessThanOrEqual(2);
  await expect(box.locator('.learn-key .learn-word')).toHaveText(['Listentopic', 'Askservice', 'Doaction']);
  expect(await page.evaluate(() => window.mirror!.link.reading('ears/level'))).toBe(true);
  expect(await audio()).toBe(before);
  await box.getByText(/^Every program/).click();
  const search = box.getByRole('searchbox');
  await search.fill('BODY/MOOD');
  await expect(box.locator('.learn-group:visible')).toHaveCount(1);
  await box.getByText('body', { exact: true }).first().click();
  await expect(box).toContainText('body/mood');
  // A program card: its plain name, the parts that use it, and what each name means.
  await expect(box.locator('h3')).toHaveText('Movesbody');
  await expect(box.getByRole('button', { name: 'Yaw' })).toBeVisible();
  await expect(box.locator('.learn-port').filter({ hasText: 'body/mood' })).toContainText('Show a mood or play a gesture');
  await expect(box.locator('h4 .learn-word').first()).toHaveText('Listentopic');
  expect(await page.evaluate(() => window.mirror!.link.reading('ears/level'))).toBe(false);
  await page.click('#fold-topics summary');
  await page.fill('#filter', 'body/limits');
  await expect(page.locator('.topic[data-program="body"]')).toHaveAttribute('data-topic', 'body/limits');
  await expect(page.locator('.topic[data-program="body"]')).toContainText('How far each joint can turn');
  await page.reload();
  await expect(tour).toBeHidden();
});

test('on a phone, opening a program keeps the Learn header and tabs in view', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, baseURL: info.project.use.baseURL });
  await context.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  const page = await context.newPage();
  await page.goto('/?quality=low');
  const box = page.locator('#learn-body');
  await box.getByRole('button', { name: 'How it works' }).click();
  await box.getByRole('button', { name: /^Moves/ }).click();
  await expect(box.locator('h3')).toHaveText('Movesbody');
  const [header, area] = await page.evaluate(() => [
    document.querySelector('#fold-learn > summary')!.getBoundingClientRect().top,
    document.getElementById('panels')!.getBoundingClientRect().top,
  ]);
  expect(header).toBeGreaterThanOrEqual(area - 1);
  await expect(box.getByRole('button', { name: 'Parts', exact: true })).toBeInViewport({ ratio: 1 });
  await context.close();
});

test('on a phone, the tour card sits below the robot and Learn\'s tabs', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, baseURL: info.project.use.baseURL });
  const page = await context.newPage();
  await page.goto('/?quality=low');
  const card = page.locator('#learn-tour');
  await expect(card).toContainText('This is your robot');
  const [top, tabs] = await page.evaluate(() => [
    document.getElementById('learn-tour')!.getBoundingClientRect().top,
    document.querySelector('#learn-body .learn-nav')!.getBoundingClientRect().bottom,
  ]);
  expect(top).toBeGreaterThan(tabs);
  await expect(card).toBeInViewport({ ratio: 1 });
  // A tap leaves no lesson outlined as if chosen (no hover on a touch screen).
  for (let i = 0; i < 4; i++) await page.locator('#learn-tour .tour-arrow:not([disabled])').last().tap();
  await page.getByRole('button', { name: 'Start a lesson' }).tap();
  const lessons = page.locator('#learn-body .learn-lessons button');
  await expect(lessons).toHaveCount(4);
  await lessons.nth(2).hover();
  // The hovered lesson looks like the one beside it (the first, marked Next, has its own outline).
  const borders = await lessons.evaluateAll(nodes => nodes.slice(1).map(node => getComputedStyle(node).borderTopColor));
  expect(new Set(borders).size).toBe(1);
  await context.close();
});

test('on a phone, a part marker takes a tap near it, not only on its 18 px dot', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, baseURL: info.project.use.baseURL });
  await context.addInitScript(() => localStorage.setItem('mirror.tour.1', 'seen'));
  const page = await context.newPage();
  await page.goto('/?quality=low');
  // A marker on the base, which stays still while the head moves.
  const pin = page.locator('button.learn-pin[aria-label="Speaker"]');
  await expect(pin).toBeVisible({ timeout: 30000 });
  const name = await pin.getAttribute('aria-label');
  const spot = await pin.boundingBox();
  // 14 px right of the dot's centre: outside the dot, inside a finger's reach.
  await page.touchscreen.tap(spot!.x + spot!.width / 2 + 14, spot!.y + spot!.height / 2);
  await expect(page.locator('#learn-body h3')).toHaveText(name!);
  await context.close();
});

test('the tour keeps keyboard focus across steps and at both ends', async ({ page }) => {
  await page.goto('/?quality=low');
  const tour = page.locator('#learn-tour');
  const next = tour.getByRole('button', { name: 'Next', exact: true });
  const back = tour.getByRole('button', { name: 'Back', exact: true });
  await expect(tour).toBeVisible();
  await expect(tour.locator(':focus')).toHaveCount(0);
  await next.focus();
  await page.keyboard.press('ArrowRight');
  await expect(next).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(tour.locator('h4')).toHaveText('It runs programs');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect(tour.getByRole('button', { name: /^Start / })).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(next).toBeFocused();
  await back.focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press('Enter');
  await expect(next).toBeFocused();
  await tour.getByRole('button', { name: /^Step 2 of/ }).focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowRight');
  await expect(tour.locator('[aria-current=step]')).toBeFocused();
  await expect(tour.locator('h4')).toHaveText('It runs programs');
  await page.keyboard.press('Escape');
  await expect(tour).toBeHidden();
});

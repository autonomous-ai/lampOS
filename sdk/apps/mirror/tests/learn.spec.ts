import { test, expect } from '@playwright/test';

test('tour runs once, reopens from the menu and lets a visitor run a real bridge example', async ({page}) => {
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto('/');
  const tour = page.locator('.learn-tour');
  const learn = page.locator('#learn-body');
  await expect(tour).toContainText('Your robot');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase','open');
  for (const name of ['Its senses','Its programs','Topics and services','Try it']) {
    await tour.getByText('Next').click();
    await expect(tour).toContainText(name);
    await expect(learn).toBeVisible();
  }
  await tour.getByText('Done').click();
  await learn.getByText('Try · Say hi').click();
  await expect(learn.locator('.learn-example output')).toContainText('spoken');
  await learn.getByText('Python').click();
  await expect(learn.locator('pre')).toContainText('pai.call("voice/say"');
  await learn.getByText('JavaScript').click();
  await expect(learn.locator('pre')).toContainText('robot.call("voice/say"');
  await page.reload();
  await expect(tour).toBeHidden();
  await page.locator('#menu').click();
  await page.getByText('Robot tour', {exact:true}).click();
  await tour.getByText('Skip').click();
  await expect(tour).toBeHidden();
  expect(errors).toEqual([]);
});

test('a 3D hit opens Learn, pins follow the model and map subscriptions end with the pane', async ({page}) => {
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto('/');
  await page.locator('.learn-tour').getByText('Next').click();
  await page.locator('.learn-tour').getByText('Skip').click();
  const learn = page.locator('#learn-body');
  await expect(page.locator('.learn-markers button').first()).toBeVisible({timeout:45000});
  await page.mouse.click(586,534);
  await expect(learn.locator('h3')).toBeVisible();
  await expect(page.locator('#display-name')).toBeHidden();
  await page.locator('.learn-markers').getByText('Air sensors').click();
  await expect(learn.locator('h3')).toHaveText('Air sensors');
  await learn.getByText('Try · Read once').click();
  await expect(learn.locator('.learn-example output')).toContainText('temperature_c');
  await learn.getByText('Map',{exact:true}).click();
  await expect(learn.locator('[data-program="body"]')).toContainText('body/joint_states');
  await expect(learn.locator('[data-program="air"]')).toHaveClass(/flowing/);
  await learn.locator('[data-program="body"]').click();
  await expect(learn.getByText('body/mood',{exact:true})).toBeVisible();
  await learn.getByText('Try · Nod').click();
  await expect(learn.locator('.learn-example output')).toContainText('sent');
  await learn.getByText('Topics',{exact:true}).click();
  await learn.getByPlaceholder('Find a topic').fill('air/state');
  await learn.locator('.learn-group:visible').click();
  await learn.getByLabel('Watch air/state').click();
  await expect(learn.locator('.learn-value')).toContainText('temperature_c');
  await page.getByLabel('Close Learn').click();
  await expect.poll(() => page.evaluate(() => window.mirror!.link.reading('air/state'))).toBe(false);
  await expect(page.locator('.learn-markers button')).toHaveCount(0);
  expect(errors).toEqual([]);
});

import {expect, test} from '@playwright/test';

test('room progress follows real downloads and returning reuses the pack and stage', async ({page}) => {
  let requests = 0;
  let release!: () => void;
  const gate = new Promise<void>(resolve => {release = resolve;});
  await page.route('**/rooms/hotel-front-desk.glb', async route => {
    requests++;
    await gate;
    await route.continue();
  });
  await page.goto('/?quality=low');
  const stage = page.locator('#stage');
  await expect(stage).toHaveAttribute('data-room','ready',{timeout:45000});
  const tour = page.locator('#learn-tour');
  if (await tour.isVisible()) await tour.getByText('Skip').click();
  await stage.evaluate(el => el.setAttribute('data-original','yes'));
  await expect.poll(()=>requests,{timeout:30000}).toBe(1);
  const hotel = page.locator('[data-room="hotel-front-desk"]');
  await page.click('#room');
  await hotel.hover();
  await hotel.click();
  const loading = page.locator('#room-loading');
  await expect(loading).toHaveClass(/visible/);
  await expect(loading).toContainText('Hotel front desk');
  await expect(loading.locator('progress')).toHaveJSProperty('value',40);
  await expect(page.locator('#gallery')).toBeHidden();
  if (process.env.ROOM_SHOTS) {
    await page.waitForFunction(() => getComputedStyle(document.getElementById('room-loading')!).opacity === '1');
    await page.screenshot({path:process.env.ROOM_SHOTS+'/progress19.jpg'});
  }
  release();
  await expect(stage).toHaveAttribute('data-place','hotel-front-desk',{timeout:30000});
  await expect(loading).toBeHidden({timeout:30000});
  if (process.env.ROOM_SHOTS) await page.screenshot({path:process.env.ROOM_SHOTS+'/loaded19.jpg'});
  await page.click('#room');
  await page.click('#home-room');
  await expect(stage).toHaveAttribute('data-place','home-office-morning');
  await page.click('#room');
  const times = await hotel.evaluate(button => new Promise<number[]>(resolve => {
    const panel = document.getElementById('room-loading')!;
    const start = performance.now();
    (button as HTMLButtonElement).click();
    const feedback = panel.classList.contains('visible') ? performance.now()-start : -1;
    function ready() {
      if (panel.classList.contains('visible')) requestAnimationFrame(ready);
      else resolve([feedback,performance.now()-start]);
    }
    requestAnimationFrame(ready);
  }));
  console.log('cached feedback and first frame in ms',times);
  expect(times[0]).toBeGreaterThanOrEqual(0);
  await expect(stage).toHaveAttribute('data-place','hotel-front-desk');
  await expect(stage).toHaveAttribute('data-original','yes');
  expect(requests).toBe(1);
});

import { expect } from '@playwright/test';
import { Server, makeAtlas, openPage, shownBodies, test } from './support';

// ページは、atlasプロパティがtrueのときにアトラスである（ADR 093）。メニューでアトラスにすると、同じページがすぐにアトラスとして描かれ、左上のボタンで、同じページのアウトラインとアトラスを切り替える。どちらの側で見たかは、ページごとにブラウザーに残る。メニューでページに戻すと、アウトラインになり、ボタンもなくなる。
test.describe('the switch of an atlas page', () => {
  test('a page made an atlas is drawn as one at once, switches on the same page, and keeps its side', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const folder = await server.newDocPage('atlas-switch');
    const dir = `${folder.title}/`;
    const map = await server.newDocIn(dir, 'sample');
    await server.fill(map.id, ['first note']);
    await openPage(page, `${dir}sample`);
    const url = page.url();
    // A page that is no atlas has no switch
    await expect(page.locator('.atlas-btn')).toHaveCount(0);

    await makeAtlas(page);

    await expect(page.locator('app-outline')).toHaveCount(0);
    await expect
      .poll(async () => (await server.pageProperties(map.id)).atlas)
      .toBe('true');
    expect(page.url()).toBe(url);

    // The switch shows the same page as its outline, and as its atlas again
    await page.getByTitle('Outline').click();
    await expect.poll(() => shownBodies(page)).toEqual(['first note']);
    await expect(page.locator('.atlas-canvas')).toHaveCount(0);
    await page.getByTitle('Atlas').click();
    await expect(page.locator('.atlas-canvas canvas')).toBeVisible();
    expect(page.url()).toBe(url);

    // The browser keeps the side the page was seen at
    await page.reload();
    await expect(page.locator('.atlas-canvas canvas')).toBeVisible();

    // Back into a page: its outline, with no switch, and no atlas property
    await page.locator('.page-menu-btn').click();
    await page
      .getByRole('button', { name: 'Turn this atlas back into a page' })
      .click();
    await expect.poll(() => shownBodies(page)).toEqual(['first note']);
    await expect(page.locator('.atlas-btn')).toHaveCount(0);
    await expect
      .poll(async () => (await server.pageProperties(map.id)).atlas)
      .toBeUndefined();
    await page.reload();
    await page.locator('app-outline-item').first().waitFor();
    await expect(page.locator('.atlas-canvas')).toHaveCount(0);
  });

  // indexのページと、index_atlasという名前のページには、切り替えのボタンがない。
  test('an index page and a page named index_atlas have no switch', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const folder = await server.newDocPage('atlas-index');
    const dir = `${folder.title}/`;
    await server.newDocIn(dir, 'index_atlas');

    await openPage(page, `${dir}index`);
    await expect(page.locator('app-outline')).toHaveCount(1);
    await expect(page.locator('.atlas-btn')).toHaveCount(0);
    await openPage(page, `${dir}index_atlas`);
    await expect(page.locator('.atlas-btn')).toHaveCount(0);
    await expect(page.locator('.atlas-canvas')).toHaveCount(0);
    await expect(page.locator('h2.page-title')).toHaveText('index_atlas');
  });
});

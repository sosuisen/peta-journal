import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import {
  Scene,
  bubbleAt,
  calloutAt,
  calls,
  card,
  cardAt,
  callout,
  clickMenu,
  drag,
  drawScene,
  group,
  menuItems,
  worldAt,
} from './atlas-alone';

// The menus of a right click on the canvas, and the dialogs of their items and of a double
// click: the canvas alone, with the pointer sent to what it draws (#1310)

const site = {
  text: 'site',
  link: { kind: 'Web', url: 'https://example.com/' },
};
// A group g of two cards with a link in the body of its item, a plain card c, the card p of
// a page, and a callout k
const g = group('g', 0, -60, { links: [site] });
const scene: Scene = {
  cards: [
    card('a', -90, 0, [g]),
    card('b', 90, 0, [g]),
    card('c', 0, 120),
    card('p', -200, 120, [], { isLink: false, isPlain: false, tone: 'page' }),
  ],
  callouts: [callout('k', 200, -150)],
};
const answered: Scene = { ...scene, answer: ['left', 'written', '#EDFFC4'] };

const gap = (page: Page) => worldAt(page, 0, -60);
const empty = (page: Page) => worldAt(page, -250, -150);

async function rightClick(page: Page, at: [number, number]): Promise<void> {
  await page.mouse.click(...at, { button: 'right' });
}

/** The dialogs of a text the canvas asked to open */
const asked = async (page: Page) =>
  (await calls(page, ['text'])).map(([, asked]) => asked);

// カードのメニューは、Edit、Remove from Atlas、Delete Cardである
test('the menu of a plain card has Edit, Remove from Atlas and Delete Card', async ({
  page,
}) => {
  await drawScene(page, scene);
  await rightClick(page, await cardAt(page, 'c'));
  expect(await menuItems(page)).toEqual([
    'Edit',
    'Remove from Atlas',
    'Delete Card',
  ]);
});

// ページのカードのメニューには、Delete Cardがない
test('the menu of the card of a page has no Delete Card', async ({ page }) => {
  await drawScene(page, scene);
  await rightClick(page, await cardAt(page, 'p'));
  expect(await menuItems(page)).toEqual(['Edit', 'Remove from Atlas']);
});

// カードのEditは、本文と、ページが答えた始めの色を開き、OKで書いた本文と選んだ色を渡す
test('Edit of a card opens its body, and OK gives what was written', async ({
  page,
}) => {
  await drawScene(page, answered);
  await rightClick(page, await cardAt(page, 'c'));
  await clickMenu(page, 'Edit');
  expect(await asked(page)).toEqual([
    {
      name: 'Edit',
      id: 'c',
      text: 'body of c',
      side: null,
      color: '#FFCAC4',
      mode: 'edit',
    },
  ]);
  expect(await calls(page, ['editCard'])).toEqual([
    ['editCard', 'c', 'written', '#EDFFC4'],
  ]);
  expect(await menuItems(page)).toEqual([]);
});

// Remove from Atlasは、カードを地図から外す
test('Remove from Atlas takes the card off the canvas', async ({ page }) => {
  await drawScene(page, scene);
  await rightClick(page, await cardAt(page, 'c'));
  await clickMenu(page, 'Remove from Atlas');
  expect(await calls(page)).toEqual([['remove', 'c']]);
});

// Delete Cardは、カードの項目を消す
test('Delete Card deletes the item of the card', async ({ page }) => {
  await drawScene(page, scene);
  await rightClick(page, await cardAt(page, 'c'));
  await clickMenu(page, 'Delete Card');
  expect(await calls(page)).toEqual([['deleteCard', 'c']]);
});

// 何もない所のメニューは、Add CardとAdd Calloutである
test('the menu where nothing is has Add Card and Add Callout', async ({
  page,
}) => {
  await drawScene(page, scene);
  await rightClick(page, await empty(page));
  expect(await menuItems(page)).toEqual(['Add Card', 'Add Callout']);
});

// Add Cardは、新しいカードの色から始め、右クリックした点に、書いた本文と選んだ色のカードを作る
test('Add Card makes a card of what was written at the point clicked', async ({
  page,
}) => {
  await drawScene(page, answered);
  await rightClick(page, await empty(page));
  await clickMenu(page, 'Add Card');
  expect(await asked(page)).toEqual([
    {
      name: 'Add Card',
      id: null,
      text: '',
      side: null,
      color: '#FFFFFF',
      mode: 'edit',
    },
  ]);
  expect(await calls(page, ['addCard'])).toEqual([
    ['addCard', -250, -150, 'written', '#EDFFC4'],
  ]);
});

// Add Calloutは、右クリックした点に、選んだ側に吹き出しのある吹き出しを作る
test('Add Callout makes a callout at the point clicked, its bubble on the side picked', async ({
  page,
}) => {
  await drawScene(page, answered);
  await rightClick(page, await empty(page));
  await clickMenu(page, 'Add Callout');
  expect(await asked(page)).toEqual([
    {
      name: 'Add Callout',
      id: null,
      text: '',
      side: 'top',
      color: null,
      mode: 'edit',
    },
  ]);
  expect(await calls(page, ['addCallout'])).toEqual([
    ['addCallout', -250, -150, 'left', 'written'],
  ]);
});

// グループのメニューは、Editと、項目の本文のリンクを開く項目である
test('the menu of a group has Edit and the links of the body of its item', async ({
  page,
}) => {
  await drawScene(page, scene);
  await rightClick(page, await gap(page));
  expect(await menuItems(page)).toEqual(['Edit', 'Open site']);
  await clickMenu(page, 'Open site');
  expect(await calls(page)).toEqual([['follow', site.link, false, false]]);
});

// グループのEditは、タイトルとその側を開き、OKで渡す
test('Edit of a group opens its title and its side, and OK gives them', async ({
  page,
}) => {
  await drawScene(page, answered);
  await rightClick(page, await gap(page));
  await clickMenu(page, 'Edit');
  expect(await asked(page)).toEqual([
    {
      name: 'Edit',
      id: null,
      text: 'body of g',
      side: 'top',
      color: null,
      mode: 'edit',
    },
  ]);
  expect(await calls(page, ['groupTitle'])).toEqual([
    ['groupTitle', 'g', 'left', 'written'],
  ]);
});

// 吹き出しのメニューは、Editだけで、OKで文と側を渡す
test('the menu of a callout has Edit, which gives its text and its side', async ({
  page,
}) => {
  await drawScene(page, answered);
  await rightClick(page, await calloutAt(page, 'k'));
  expect(await menuItems(page)).toEqual(['Edit']);
  await clickMenu(page, 'Edit');
  expect(await asked(page)).toEqual([
    {
      name: 'Edit',
      id: null,
      text: 'k',
      side: 'top',
      color: null,
      mode: 'edit',
    },
  ]);
  expect(await calls(page, ['callout'])).toEqual([
    ['callout', 'k', 'left', 'written'],
  ]);
});

// 吹き出しのフキダシも、文字の上を含めて、右クリックでEditのメニューを出す
test('the bubble of a callout, over its text too, has the menu of Edit', async ({
  page,
}) => {
  await drawScene(page, scene);
  await rightClick(page, await bubbleAt(page, 'k'));
  expect(await menuItems(page)).toEqual(['Edit']);
});

// メニューは、Escapeでも、ほかの所を押しても閉じる
test('a menu closes with Escape and with a press elsewhere', async ({
  page,
}) => {
  await drawScene(page, scene);
  await rightClick(page, await cardAt(page, 'c'));
  await page.keyboard.press('Escape');
  expect(await menuItems(page)).toEqual([]);
  await rightClick(page, await cardAt(page, 'c'));
  await page.mouse.click(...(await empty(page)));
  expect(await menuItems(page)).toEqual([]);
  expect(await calls(page)).toEqual([]);
});

// 右ボタンのドラッグは、視点を動かし、メニューを開かない
test('a drag with the right button moves the view and opens no menu', async ({
  page,
}) => {
  await drawScene(page, scene);
  const from = await cardAt(page, 'c');
  await drag(page, from, [from[0] + 40, from[1] + 30], [], 'right');
  expect(await menuItems(page)).toEqual([]);
  expect(await calls(page, ['view'])).toEqual([['view', 40, 30, 1]]);
  expect(await calls(page)).toEqual([]);
});

/** Two clicks at a point, as fast as a double click */
async function doubleClick(page: Page, at: [number, number]): Promise<void> {
  await page.mouse.click(...at);
  await page.mouse.click(...at);
}

// ダブルクリックは、カード、吹き出し、グループのEditを開く
test('a double click opens the Edit of a card, of a callout and of a group', async ({
  page,
}) => {
  await drawScene(page, scene);
  await doubleClick(page, await cardAt(page, 'c'));
  await doubleClick(page, await calloutAt(page, 'k'));
  await doubleClick(page, await gap(page));
  expect(
    (await asked(page)).map(a => [
      (a as { name: string }).name,
      (a as { text: string }).text,
    ]),
  ).toEqual([
    ['Edit', 'body of c'],
    ['Edit', 'k'],
    ['Edit', 'body of g'],
  ]);
});

// 吹き出しのフキダシも、文字の上を含めて、ダブルクリックでEditを開く
test('a double click on the bubble of a callout, over its text too, opens its Edit', async ({
  page,
}) => {
  await drawScene(page, scene);
  await doubleClick(page, await bubbleAt(page, 'k'));
  expect(
    (await asked(page)).map(a => [
      (a as { name: string }).name,
      (a as { text: string }).text,
    ]),
  ).toEqual([['Edit', 'k']]);
});

// ページのカードは、ダブルクリックでEditを開かない
test('a double click on the card of a page opens no Edit', async ({ page }) => {
  await drawScene(page, scene);
  await doubleClick(page, await cardAt(page, 'p'));
  expect(await asked(page)).toEqual([]);
});

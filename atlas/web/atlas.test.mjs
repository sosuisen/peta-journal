// The judgements of atlas.js that need no PixiJS: what a drop does, and which groups a drag can
// take what it moves out of. atlas.js is a plain script that the pages load as it is, so it is
// run here as a script too, and its functions are read from its globals. Nothing of PixiJS runs
// while it loads: only `window` is needed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const atlas = vm.createContext({ window: {} });
vm.runInContext(readFileSync(new URL('./atlas.js', import.meta.url), 'utf8'), atlas);

// The values of atlas.js are made in its own realm: plain copies compare as values of this one
const plain = value => JSON.parse(JSON.stringify(value));
const sorted = set => [...set].sort();

const piece = (id, group) => ({ id, group, x: 0, y: 0 });

// ドロップ
// Ctrlでカードに放すと、そのカードの兄弟になる
test('a drop with Ctrl on a card makes the pieces siblings of that card', () => {
  const action = atlas.dropAction({ mode: 'sibling', target: 'card', join: null, pieces: [piece('a', null)] });
  assert.deepEqual(plain(action), { kind: 'group', target: 'card' });
});

// Shift+Ctrlでカードに放すと、そのカードの子になる
test('a drop with Shift and Ctrl on a card puts the pieces under that card', () => {
  const action = atlas.dropAction({ mode: 'child', target: 'card', join: null, pieces: [piece('a', null)] });
  assert.deepEqual(plain(action), { kind: 'move', parent: 'card' });
});

// Ctrlでほかのグループの領域に放すと、そのグループの項目の下に入る
test('a drop with Ctrl in the area of another group puts the pieces under its item', () => {
  const action = atlas.dropAction({ mode: 'sibling', target: null, join: 'other', pieces: [piece('a', 'g')] });
  assert.deepEqual(plain(action), { kind: 'move', parent: 'other' });
});

// Ctrlで自分のグループの外に放したものだけが、そのグループを出る。ほかは置かれるだけである
test('a drop with Ctrl takes out only the pieces let go outside their group', () => {
  const action = atlas.dropAction({
    mode: 'sibling',
    outside: new Set(['left']),
    pieces: [piece('a', 'left'), piece('b', 'kept'), piece('c', null)],
  });
  assert.deepEqual(
    plain({ kind: action.kind, place: action.place.map(p => p.id), leave: action.leave.map(p => p.id) }),
    { kind: 'place', place: ['b', 'c'], leave: ['a'] },
  );
});

// キーなしや、Shift+Ctrlで何もない所に放すと、グループの外でも置かれるだけである
test('a drop without Ctrl alone only places the pieces, outside their group too', () => {
  for (const mode of [null, 'child']) {
    const action = atlas.dropAction({ mode, outside: new Set(['g']), pieces: [piece('a', 'g')] });
    assert.deepEqual(
      plain({ kind: action.kind, place: action.place.map(p => p.id), leave: action.leave.length }),
      { kind: 'place', place: ['a'], leave: 0 },
      String(mode),
    );
  }
});

// Ctrlで出られるグループ
// ドラッグしたカードは、自分の入っているグループを、入れ子のどれも出られる。ほかのグループは出られない
test('a drag with Ctrl can leave each group its cards are in, however deep, and no other', () => {
  const held = atlas.heldGroups({ dragged: [['outer', 'inner'], ['outer']] });
  assert.deepEqual(sorted(held), ['inner', 'outer']);
});

// グループのただ1つの子をドラッグしても、そのグループを出られる
test('a drag with Ctrl can leave a group whose only card it drags', () => {
  const held = atlas.heldGroups({ dragged: [['solo']] });
  assert.deepEqual(sorted(held), ['solo']);
});

// グループのすべての子をドラッグしても、そのグループを出られる
test('a drag with Ctrl can leave a group all of whose cards it drags', () => {
  const held = atlas.heldGroups({ dragged: [['pair'], ['pair']] });
  assert.deepEqual(sorted(held), ['pair']);
});

// ドラッグしたグループは、その周りのグループを、どれも出られる
test('a dragged group can leave each group around it with Ctrl', () => {
  const held = atlas.heldGroups({ around: ['inner', 'outer'] });
  assert.deepEqual(sorted(held), ['inner', 'outer']);
});

// カードとキャンバスのメニュー
// ページのカードのメニューは、EditとRemove from Atlasである。項目を消すDelete Cardはない
test('the menu of a page card has Edit and Remove from Atlas', () => {
  assert.deepEqual(plain(atlas.cardMenu({ isLink: false, isPlain: false }, true)), ['Edit', 'Remove from Atlas']);
});

// リンクカードとノーマルカードのメニューは、Edit、Remove from Atlas、Delete Cardである
test('the menu of a link card or a plain card has Edit, Remove from Atlas and Delete Card', () => {
  for (const isPlain of [false, true]) {
    assert.deepEqual(plain(atlas.cardMenu({ isLink: true, isPlain }, true)), ['Edit', 'Remove from Atlas', 'Delete Card']);
  }
});

// 書き換えられないキャンバスでは、どのカードのメニューもView Textだけである
test('on a canvas that is not editable, the menu of any card has View Text alone', () => {
  for (const data of [{ isLink: false }, { isLink: true, isPlain: false }, { isLink: true, isPlain: true }]) {
    assert.deepEqual(plain(atlas.cardMenu(data, false)), ['View Text']);
  }
});

// カードのメニューには、本文のリンクごとに、そのリンクを開く項目がある。リンクが1つでもある
test('the menu of a card has an item to open each link of its body, also for one link', () => {
  const site = { text: 'site', link: { kind: 'Web', url: 'https://example.com/' } };
  const page = { text: 'A', path: 'm/a' };
  assert.deepEqual(plain(atlas.linkMenu([page, site])), [
    ['Open A', page],
    ['Open site', site],
  ]);
  assert.deepEqual(plain(atlas.linkMenu([site])), [['Open site', site]]);
  assert.deepEqual(plain(atlas.linkMenu(undefined)), []);
});

// 本文が1つのリンクだけのときに限り、カードの文字をクリックするとそのリンクを開く
test('a click on the text of a card opens its link only when the body is that one link alone', () => {
  const site = { text: 'site', link: { kind: 'Web', url: 'https://example.com/' } };
  assert.deepEqual(plain(atlas.textLink({ linkOnly: true, links: [site] })), site);
  assert.equal(atlas.textLink({ linkOnly: false, links: [site] }), null);
  assert.equal(atlas.textLink({ linkOnly: false, links: [site, site] }), null);
  // A card to a page that is not there has its link and nothing to open
  assert.equal(atlas.textLink({ linkOnly: true, links: [] }), null);
  // A card whose label is hidden opens nothing
  assert.equal(atlas.textLink({ linkOnly: true, links: [site], masked: true }), null);
  assert.equal(atlas.textLink(null), null);
});

// カードの文字は、本文のHTMLである。HTMLのないカードは、ラベルを文字として出す
test('the text of a card is the html of its body, or its label as text without one', () => {
  assert.equal(atlas.cardHtml({ html: '<p><b>a</b></p>', label: 'a' }), '<p><b>a</b></p>');
  assert.equal(atlas.cardHtml({ label: 'a < b & "c"' }), 'a &lt; b &amp; &quot;c&quot;');
  assert.equal(atlas.cardHtml({}), '');
});

// Markdown を Text で描く組み立て
// A measure of a piece of text as the tests take it: each character 10 wide, wrapped at the
// width, 15 high a line. The tags of the looks take no room.
const measure = (piece, wrap) => {
  const chars = Array.from(piece.text.replace(/<\/?[a-z]+>/g, '')).length;
  const lines = Math.max(1, Math.ceil((chars * 10) / wrap));
  return { width: Math.min(chars * 10, wrap), height: lines * 15 };
};
const text = (text, more = {}) => ({ kind: 'text', look: 'body', text, nest: [], ...more });
const laid = (blocks, width = 100) => plain(atlas.mdLayout(blocks, { width, fontSize: 10 }, measure));
const places = layout => layout.texts.map(t => [t.text, t.x, t.y]);

// ブロックは、間を空けて上から並び、全体の幅は一番広いブロックの幅である
test('the blocks of a body stack down with a gap, as wide as the widest', () => {
  const layout = laid([text('abc'), text('abcdef')]);
  assert.equal(layout.width, 60);
  assert.equal(layout.height, 15 + 2.5 + 15);
  assert.deepEqual(layout.texts.map(t => t.y), [0, 17.5]);
});

// 段落と見出しは、左にそろえる（#1339）
test('a paragraph or a heading is at the left of the body', () => {
  const layout = laid([text('ab'), text('abcdef', { look: 'heading' })]);
  assert.deepEqual(places(layout), [
    ['ab', 0, 0],
    ['abcdef', 0, 17.5],
  ]);
  assert.deepEqual(layout.texts.map(t => t.align), ['left', 'left']);
});

// 中央そろえを頼まれた本文では、字下げのない段落と見出しを、全体の幅の中で真ん中に置く
test('in a body asked to be centered, a paragraph or a heading in nothing is centered in its width', () => {
  const blocks = [text('ab'), text('abcdef', { look: 'heading' }), text('abcd', { nest: ['quote'] })];
  const layout = plain(atlas.mdLayout(blocks, { width: 100, fontSize: 10, align: 'center' }, measure));
  assert.deepEqual(places(layout), [
    ['ab', 20, 0],
    ['abcdef', 0, 17.5],
    ['abcd', 8, 35],
  ]);
  assert.deepEqual(layout.texts.map(t => t.align), ['center', 'center', 'left']);
});

// 段落は、使える幅から字下げを引いた幅で折り返す
test('a block wraps at the width it is given, less its indent', () => {
  const layout = laid([text('abcdefghijkl', { nest: ['list'] })]);
  assert.deepEqual(layout.texts.map(t => [t.wrap, t.x, t.height]), [[84, 16, 30]]);
});

// リストの項目は、字下げの所に左寄せで、その前の字下げの始めに印がある
test('an item of a list is left at its indent, with its marker where the indent starts', () => {
  const layout = laid([
    text('ab', { nest: ['list'], marker: { text: '•', at: 0 } }),
    text('cd', { nest: ['list', 'list'], marker: { text: '2.', at: 1 } }),
  ]);
  assert.deepEqual(places(layout), [
    ['ab', 16, 0],
    ['•', 0, 0],
    ['cd', 32, 17.5],
    ['2.', 16, 17.5],
  ]);
  assert.equal(layout.width, 52);
  assert.equal(layout.texts[0].align, 'left');
});

// 引用は字下げし、左に、そのブロックの高さの線を引く。続く引用のブロックへは線がつながる
test('a quote is indented, with a bar at its left that runs on to the next block of it', () => {
  const layout = laid([text('ab', { nest: ['quote'] }), text('cd', { nest: ['quote', 'quote'] }), text('ef')]);
  assert.deepEqual(places(layout).slice(0, 2), [
    ['ab', 8, 0],
    ['cd', 16, 17.5],
  ]);
  assert.deepEqual(layout.bars, [
    { x: 0, y: 0, height: 17.5 },
    { x: 0, y: 17.5, height: 15 },
    { x: 8, y: 17.5, height: 15 },
  ]);
});

// 罫線は、本文の全体の幅に引き、幅を広げない
test('a rule runs across the width of the body and does not widen it', () => {
  const layout = laid([text('abcd'), { kind: 'rule', nest: [] }, text('ab')]);
  assert.equal(layout.width, 40);
  assert.deepEqual(layout.rules, [{ x: 0, y: 17.5 + 4, width: 40 }]);
  assert.equal(layout.texts[1].y, 17.5 + 8 + 2.5);
});

// 表の列は、収まるなら中身の幅で、収まらないなら中身の幅の割合で縮める
test('the columns of a table take the width of their cells, or shrink by it when too wide', () => {
  const cell = (text, header = false) => ({ text, header });
  const table = { kind: 'table', nest: [], rows: [[cell('ab', true), cell('abcd', true)], [cell('a'), cell('abc')]] };
  const fits = laid([table]);
  assert.deepEqual(places(fits), [
    ['ab', 0, 0],
    ['abcd', 28, 0],
    ['a', 0, 16.5],
    ['abc', 28, 16.5],
  ]);
  assert.equal(fits.width, 68);
  assert.equal(fits.texts[0].header, true);
  const shrunk = laid([table], 38);
  assert.deepEqual(shrunk.texts.map(t => [t.x, t.wrap]), [
    [0, 10],
    [18, 20],
    [0, 10],
    [18, 20],
  ]);
  assert.equal(shrunk.width, 38);
});

// 組んだ幅で組み直しても、同じ所で折り返す
test('a body laid out again at the width it took breaks its lines as before', () => {
  const blocks = [text('abcdefghijklmno'), text('abc', { nest: ['list'], marker: { text: '•', at: 0 } })];
  const first = laid(blocks, 95);
  assert.deepEqual(laid(blocks, first.width), first);
});

// 本文の文字の「<」は、見た目の印として読まれないよう、後ろに幅のない字を入れる
test('a < in the text of a body is kept from being read as the tag of a look', () => {
  assert.equal(atlas.mdEscape('a <b> c'), 'a <​b> c');
});

// キャンバスの何もない所のメニューは、Add CardとAdd Calloutである
test('the menu of the canvas has Add Card and Add Callout', () => {
  assert.deepEqual(plain(atlas.canvasMenu()), ['Add Card', 'Add Callout']);
});

// テキストのダイアログ
// シェルに開いてもらうダイアログは、名前と本文と辺を持つ。カードには辺がない
test('the dialog asked of the shell has the name, the text, and no side for a card', () => {
  assert.deepEqual(plain(atlas.textAsked({ name: 'Add Card', sided: false })), {
    name: 'Add Card',
    id: null,
    text: '',
    side: null,
    color: null,
    mode: 'edit',
  });
});

// View Textのダイアログは、見るだけで、カードの id を持つ。辺はない
test('the dialog of View Text is to view only, names its card and has no side', () => {
  assert.deepEqual(
    plain(atlas.textAsked({ name: 'View Text', id: 'c', text: 'read', side: 'left', sided: true, view: true })),
    { name: 'View Text', id: 'c', text: 'read', side: null, color: null, mode: 'view' },
  );
});

// View Textは、カードの本文のHTMLもページに渡す。Markdownを持たないページ（静的サイト）は、HTMLだけでPreviewを開ける
test('View Text hands the page the html of the body of its card, with no text on a page that has none', () => {
  const card = { id: 'c', html: '<p><b>read</b></p>', label: 'read' };
  assert.deepEqual(plain(atlas.viewAsked(card, undefined)), {
    name: 'View Text',
    id: 'c',
    text: '',
    side: null,
    color: null,
    mode: 'view',
    html: '<p><b>read</b></p>',
  });
});

// View Textの本文は、ページが持つ本文か、なければカードのtextである。HTMLのないカードは、ラベルを文字として渡す
test('the text of View Text is the body the page holds, or else the text of its card, and a card without html gives its label as text', () => {
  const card = { id: 'c', text: 'of the card', label: 'a <b>' };
  const asked = [atlas.viewAsked(card, 'of the page'), atlas.viewAsked(card, undefined)];
  assert.deepEqual(asked.map(a => a.text), ['of the page', 'of the card']);
  assert.equal(asked[0].html, 'a &lt;b&gt;');
});

// 吹き出しのView Textは、見るだけで、吹き出しの文と、それを描いたHTMLを渡す。カードではないので、idはない
test('View Text of a callout is to view only, and hands its text and the HTML of it, with no id', () => {
  assert.deepEqual(plain(atlas.calloutViewAsked({ key: 'k', x: 0, y: 0, side: 'left', text: 'read' })), {
    name: 'View Text',
    id: null,
    text: 'read',
    side: null,
    color: null,
    mode: 'view',
    html: '<p>read</p>',
  });
});

// 吹き出しのHTMLは、文をそのまま文字として出す。改行は改行のまま出る
test('the HTML of View Text of a callout shows its text as it is, with its line breaks', () => {
  const asked = atlas.calloutViewAsked({ key: 'k', x: 0, y: 0, text: 'a < b & "c"\nnext' });
  assert.equal(asked.html, '<p>a &lt; b &amp; &quot;c&quot;<br>next</p>');
});

// グループと吹き出しには、今の辺がある。辺のないものや、知らない辺は、上である
test('a group or a callout asks with its side, the top when it has none it knows', () => {
  const sides = [undefined, 'sideways', 'right'].map(side =>
    plain(atlas.textAsked({ name: 'Edit', text: 'Plan', side, sided: true })).side,
  );
  assert.deepEqual(sides, ['top', 'top', 'right']);
});

// カードのダイアログには、始めの色がある。色を選ばないダイアログ（グループ、吹き出し、リンクカード）と、見るだけのダイアログには、色がない
test('the dialog of a card asks with the color to start at, and one with none to pick or to view only with none', () => {
  const colors = [
    atlas.textAsked({ name: 'Edit', id: 'c', sided: false, color: '#FFCAC4' }),
    atlas.textAsked({ name: 'Edit', id: 'c', sided: false, color: null }),
    atlas.textAsked({ name: 'Edit', text: 'Plan', sided: true }),
    atlas.textAsked({ name: 'View Text', id: 'c', color: '#FFCAC4', view: true }),
  ].map(asked => asked.color);
  assert.deepEqual(colors, ['#FFCAC4', null, null, null]);
});

// 円で描くグループ
const card =(...groups) => ({ groups, callout: false });
const callout = (...groups) => ({ groups, callout: true });

// 子がコールアウトだけのグループは、円で描く
test('a group whose children are only callouts is drawn as a circle', () => {
  const circles = atlas.circleGroups([callout('g'), callout('g'), card('other')]);
  assert.deepEqual(sorted(circles), ['g']);
});

// カードかグループを子に持つグループは、コールアウトの子があっても、円で描かない
test('a group with a card or a group among its children is not drawn as a circle', () => {
  const circles = atlas.circleGroups([
    callout('mixed'),
    card('mixed'),
    callout('outer'),
    callout('outer', 'inner'),
    card('deep', 'carded'),
  ]);
  assert.deepEqual(sorted(circles), ['inner']);
});

// 子が1つのグループ
// 子が1つのグループは、親の位置もblobの形に加える
test('a group of one child takes the place of its item into its blob too', () => {
  const lone = atlas.loneChildGroups([card('g')]);
  assert.deepEqual(sorted(lone), ['g']);
});

// 子が2つ以上のグループは、親の位置を加えない。blobは今のまま、子だけを囲む
test('a group of two children or more takes no place of its item into its blob', () => {
  const lone = atlas.loneChildGroups([card('two'), card('two'), card('three'), card('three'), card('three')]);
  assert.deepEqual(sorted(lone), []);
});

// 子のグループも子に数える。コールアウトは子に数えない。子がコールアウトだけのグループは、円で描くので加えない
test('a group in a group counts as a child of it, and a callout does not', () => {
  const lone = atlas.loneChildGroups([
    card('outer', 'inner'),
    card('outer', 'inner'),
    card('mixed'),
    card('mixed', 'in mixed'),
    card('noted'),
    callout('noted'),
    callout('circled'),
    card('a', 'b', 'c'),
  ]);
  assert.deepEqual(sorted(lone), ['a', 'b', 'c', 'in mixed', 'noted', 'outer']);
});

// カードの大きさを変える
// 角をドラッグすると幅と高さが変わり、反対の角は動かない。中心は、その分だけ動く
test('a drag of a corner changes the width and the height, and the opposite corner stays', () => {
  const start = { x: 0, y: 0, width: 100, height: 40 };
  const least = { width: 40, height: 20 };

  const grown = atlas.resized(start, { dx: 1, dy: 1 }, { x: 20, y: 10 }, least);

  assert.deepEqual(plain(grown), { x: 10, y: 5, width: 120, height: 50 });
});

// 辺をドラッグすると、その向きの大きさだけが変わり、反対の辺は動かない
test('a drag of an edge changes the size across it only, and the opposite edge stays', () => {
  const start = { x: 0, y: 0, width: 100, height: 40 };
  const least = { width: 40, height: 20 };

  const wider = atlas.resized(start, { dx: -1, dy: 0 }, { x: -10, y: 30 }, least);
  const lower = atlas.resized(start, { dx: 0, dy: -1 }, { x: 30, y: 10 }, least);

  assert.deepEqual(plain(wider), { x: -5, y: 0, width: 110, height: 40 });
  assert.deepEqual(plain(lower), { x: 0, y: 5, width: 100, height: 30 });
});

// ドラッグしても、一番小さい大きさより小さくならない。そのときも、反対の辺は動かない
test('a drag makes a card no smaller than its least size, and the opposite edges stay', () => {
  const start = { x: 0, y: 0, width: 100, height: 40 };
  const least = { width: 40, height: 20 };

  const smallest = atlas.resized(start, { dx: 1, dy: -1 }, { x: -200, y: 200 }, least);

  // The left edge stays at -50, and the bottom at 20
  assert.deepEqual(plain(smallest), { x: -30, y: 10, width: 40, height: 20 });
});

// ハンドルは四隅と四辺の8つで、カーソルは向きに合わせて変わる
test('a card has a handle at each corner and each edge, each with the cursor of its way', () => {
  const cursors = atlas.resizeHandles().map(handle => [handle.dx, handle.dy, atlas.handleCursor(handle)]);

  assert.deepEqual(plain(cursors).sort(), [
    [-1, -1, 'nwse-resize'],
    [-1, 0, 'ew-resize'],
    [-1, 1, 'nesw-resize'],
    [0, -1, 'ns-resize'],
    [0, 1, 'ns-resize'],
    [1, -1, 'nesw-resize'],
    [1, 0, 'ew-resize'],
    [1, 1, 'nwse-resize'],
  ]);
});

// ハンドルの大きさは、画面のピクセルで一定である。ズームとカードの倍率によらない
test('a handle is as large on the screen at any zoom and any scale of its card', () => {
  const onScreen = (zoom, scale) => atlas.handleSpan(zoom, scale) * zoom * scale;

  assert.equal(onScreen(1, 1), atlas.handleSpan(1, 1));
  assert.equal(onScreen(2, 1.5), onScreen(1, 1));
  assert.equal(onScreen(0.25, 0.5), onScreen(1, 1));
});

// 大きさを変えたカードは、保存した大きさで描き、本文はその幅で折り返す。本文が収まらなければ上から並べる。変えていないカードは、本文に合わせて高くなる
test('a resized card is drawn at its stored size, its body wrapped at its width, and another grows to its body', () => {
  const body = { textWidth: 50, textHeight: 100 };
  const resized = { width: 300, height: 60, scale: 1.5, sized: true, icon: null, iconSize: 48 };
  const kept = { width: 0, height: 40, scale: 1, sized: false, icon: null, iconSize: 48 };

  assert.equal(atlas.cardWrap(resized), 200 - 2 * 12);
  // The body is taller than the card: it starts at the top, and the rest is cut off
  assert.deepEqual(plain(atlas.cardBox(resized, body)), { width: 200, height: 40, textTop: 4 });
  assert.deepEqual(plain(atlas.cardBox(kept, body)), { width: 74, height: 108, textTop: 4 });
});

// 背景の方眼
// 方眼のずれは、カードの原点の画面上の位置を、マス（16px）で割った余りである。線は原点を通る
test('the grid is shifted by what the place of the origin of the cards leaves of a cell of 16', () => {
  assert.equal(atlas.gridOffset(0, 1), 0);
  assert.equal(atlas.gridOffset(35, 1), 3);
  assert.equal(atlas.gridOffset(16, 1), 0);
  // An origin off the canvas to the left or above
  assert.equal(atlas.gridOffset(-3, 1), 13);
});

// 方眼のずれは、画面の画素（devicePixelRatio）に丸める。線が2つの画素にまたがると、ぼやける
test('the shift of the grid is rounded to the pixels of the device, so no line lies across two of them', () => {
  // At a ratio of 1.5, 5 is 7.5 pixels of the device: 8 of them
  assert.equal(atlas.gridOffset(5, 1.5), 8 / 1.5);
  assert.equal(atlas.gridOffset(4, 1.5), 4);
  assert.equal(atlas.gridOffset(5, 2), 5);
});

// 方眼の1マスのテクスチャは、画面の画素で描く。1マスは16pxで、線は1pxである。画素の数は整数にする
test('the tile of the grid is drawn in the pixels of the device: a cell of 16 with a line of 1', () => {
  assert.deepEqual(plain(atlas.gridTile(1)), { size: 16, line: 1, resolution: 1 });
  assert.deepEqual(plain(atlas.gridTile(2)), { size: 32, line: 2, resolution: 2 });
  assert.deepEqual(plain(atlas.gridTile(1.5)), { size: 24, line: 2, resolution: 1.5 });
  // 17.6 pixels are no tile: 18 of them are drawn as 16 of the screen. A line is never thinner
  // than one pixel of the device
  assert.deepEqual(plain(atlas.gridTile(1.1)), { size: 18, line: 1, resolution: 1.125 });
  assert.deepEqual(plain(atlas.gridTile(0.5)), { size: 8, line: 1, resolution: 0.5 });
});

// The canvas of an atlas page: the cards of the pages and folders of its directory, drawn
// with PixiJS. PixiJS is the global `PIXI` of pixi.min.js beside this file. The origin of the card
// coordinates is the center of the canvas, marked by a gray cross. It stays in the center
// when the host is resized, so the cards keep their places around it.
// The background is squared paper: a grid of thin brown lines lies under all else. It moves
// with the view, a line always through the origin, and its cells keep their size at any zoom
// (#1411; gridSprite).
//
// The hand tool moves the view: a drag with the right button, or with the left one
// between the cards and the groups. It moves the container of the cards and the cross, not
// the cards. A drag with the left button on the area of a group moves the group with all that
// is in it.
// The canvas is a tree of frames, as the outline of the atlas page is a tree of items (ADR 053).
// A frame is a Container: the canvas has one, and each group has one inside the frame of the
// group it is under, placed where the item of the group lies. The cards, the callouts and the
// outline of a group lie in its frame, so each is placed from its group, as its `atlas_bounds`
// are stored, and a group that moves takes them along. A right
// click on a group opens its menu, whose dialog gives the group a title. A double click on
// the group opens that dialog too. A right click between the cards and the groups adds a
// callout there: a character with a speech bubble beside it. The same menu adds a link card,
// a card for any page, which the core keeps as a wiki link in the atlas page.
// A callout or a link card is selected, dragged and scaled as a card is. A callout is not put
// into a group or taken out of one on the canvas.
// A drop with Ctrl makes the dragged cards siblings of what they are let go on: on a card,
// a group is made of them, and in the area of a group, they join it. A drop with Shift and
// Ctrl makes them children of the card they are let go on, and does nothing more in the area
// of a group. What would take the drop shows it in a color of its own for each of the two.
// A double click on a callout or a link card, or its menu, opens its dialog, which the shell
// draws (setOnText).
// The menus are drawn with PixiJS alone.
// A canvas that is not editable only shows the atlas, as a static site does: a drag with
// either button moves the view, the wheel scales it, and a click on a label opens its page.
// The right button on a card or a callout, its face or its bubble, opens View Text, when the
// page has set onText. A card whose label is hidden (`masked`) shows a softened blob only, and
// opens nothing.
// A card shows the whole body of its item, laid out from the HTML that a page draws from its
// Markdown as blocks of Text (#1306, #1334; mdText at the end of this file). The text is one
// target, so no part of it takes a click of its own: a click on
// the text opens the link of the body only when the body is that one link and nothing else.
// Any other link shows in the color of a link, and the menu of the card opens it, as the menu
// opens each link of the body, on any canvas. The title of a blob is the plain text of the first
// block of the body of its item, drawn with Text; it opens its link by the same rule, and the
// menu of the blob opens each link of the body.
// The wheel scales that container around the point under the pointer. With Ctrl, it scales
// the selected cards instead, each around its own center.
//
// A plain script that sets the global `AtlasCanvas`, loaded by index.html. Not a module
// of wasm-bindgen: Trunk puts a hash of the content in the name of a script it loads, so a
// browser never keeps an old copy. A module keeps the same name when it changes.
//
// This file is atlas.ts, the source of atlas.js: tsc takes the types off and writes atlas.js
// beside it (#1355). The types below are of this file alone; atlas-api.d.ts holds what a page
// uses.

// A link of the body of a card or of a group: a page by the path its card opens, or any other
// link, which the page follows
interface BodyLink {
  readonly text?: string;
  readonly path?: string;
  readonly link?: AtlasFollowLink;
}

// A group a card or a callout is in, as the core gives it. x and y are the place of its item,
// counted from the group above it; a scene made before the groups had places gives none.
interface GroupRef {
  readonly id: string;
  readonly color: number;
  readonly title?: string;
  readonly titleSide?: string;
  readonly opens?: BodyLink | null;
  readonly links?: readonly BodyLink[];
  readonly icon?: string | null;
  readonly character?: string | null;
  readonly drawSize?: number;
  readonly x?: number;
  readonly y?: number;
}

// A placed card as setCards tells it. width and height are written back once it is drawn.
interface CardData {
  readonly id: string;
  readonly label?: string;
  readonly html?: string;
  readonly text?: string;
  readonly links?: readonly BodyLink[];
  readonly linkOnly?: boolean;
  readonly isDir?: boolean;
  readonly isLink?: boolean;
  readonly isPlain?: boolean;
  readonly tone?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  readonly scale: number;
  readonly group?: string | null;
  readonly groups?: readonly GroupRef[];
  readonly icon?: string | null;
  readonly blob?: string | null;
  readonly iconSize: number;
  readonly iconDrawSize: number;
  readonly masked?: boolean;
  // A card drawn at the size of a handle that resizes it, as tall as it is stored
  readonly sized?: boolean;
}

// A callout as setCallouts tells it, or one of a group that cards are under, or a new one at a
// point, which has no key yet
interface CalloutData {
  readonly key?: string;
  readonly x: number;
  readonly y: number;
  readonly scale?: number;
  readonly side?: string;
  readonly text?: string;
  readonly character?: string | null;
  readonly drawSize?: number;
  readonly groups?: readonly GroupRef[];
}

// A point of the canvas a new card or callout is made at
interface WorldPoint {
  readonly x: number;
  readonly y: number;
}

// What a press may land on: a part of a view, which carries the marks of what it is part of
interface Hit extends PIXI.Container {
  cardData?: CardData;
  calloutData?: CalloutData;
  extraId?: string;
  groupArea?: boolean;
  titleLink?: BodyLink | null;
  cardLabel?: PIXI.Container;
}

// A frame: a Container that what lies in it is placed from (frame)
interface Frame extends PIXI.Container {
  outer: Frame | null;
  outline: PIXI.Container;
  inner: PIXI.Container<Frame>;
  cardLayer: PIXI.Container<CardView>;
  calloutLayer: PIXI.Container<CalloutView>;
  area: Area | null;
  groupId?: string;
}

// The body of a card laid out as blocks of Text (mdText)
interface BodyView extends PIXI.Container {
  texts: PIXI.Text[];
  textWidth: number;
  textHeight: number;
}

// A handle of a selected card, by the side it grabs
interface Handle extends PIXI.Graphics {
  way: Way;
}

// The view of a card
interface CardView extends Hit {
  cardData: CardData;
  linkData?: CardData;
  cardWidth: number;
  cardHeight: number;
  cardSelection: PIXI.Graphics;
  cardFrame: PIXI.Graphics;
  cardLabel: BodyView;
  cardHandles?: PIXI.Container<Handle>;
  frameNode: Frame;
}

// The view of a callout: what is not a card, and is selected, dragged and scaled as one
interface CalloutView extends Hit {
  calloutData: CalloutData;
  calloutSelection: PIXI.Graphics;
  calloutText: PIXI.Text;
  extraId: string;
  extraLabel: PIXI.Text;
  extraSelection: PIXI.Graphics;
  frameNode: Frame;
}

// A view that a drag moves: a card or a callout
type View = CardView | CalloutView;

// What shapes the outlines of the groups (drawGroups): a card, or the place of the item of a
// group, drawn as a circle for a group of callouts only
interface Shape {
  readonly view: View | null;
  readonly frameNode: Frame;
  readonly chain: readonly GroupRef[];
  readonly x?: number;
  readonly y?: number;
  readonly width?: number;
  readonly height?: number;
  readonly circle?: boolean;
}

// The characters of a group title, each moving the next one on by its advance
type TitleChar = (PIXI.Text | PIXI.Sprite) & { advance: number };
interface TitleChars extends PIXI.Container<TitleChar> {
  standing: number;
  hanging: number;
  titleLink: BodyLink | null;
}

// The area of a group, which a press drags it by; label is the id of its group
interface Area extends PIXI.Graphics {
  groupArea: true;
  frame: PIXI.Graphics;
  outlineColor: number;
  leavable: boolean;
  titleChars?: TitleChars;
  calloutView?: CalloutView;
}

// The way a handle resizes a card: -1 for the left or the top, 1 for the right or the bottom
interface Way {
  readonly dx: number;
  readonly dy: number;
}

// A view where it was when a drag started
interface Origin<V = View> {
  readonly view: V;
  readonly x: number;
  readonly y: number;
}

// What a drag of cards and callouts, of a group, or of a card from the list beside the canvas
// keeps while it goes on
interface DragState {
  origins: Origin<CardView>[];
  extras?: Origin<CalloutView>[];
  moved?: boolean;
  pointer?: PIXI.Point;
  target?: CardView | null;
  join?: Area | null;
  outside?: Set<string> | null;
  ctrlShape?: boolean;
  // A group dragged as a whole: its frame, and where the frame was
  node?: Frame;
  group?: string;
  origin?: { x: number; y: number };
}

// A drag of the selected cards and callouts
interface CardDrag extends DragState {
  view: View;
  start: { x: number; y: number };
  extras: Origin<CalloutView>[];
  moved: boolean;
  ctrl: boolean;
  wasSelected: boolean;
  onLabel: boolean;
}

// A drag of a group by its area
interface GroupDrag extends DragState {
  group: string;
  node: Frame;
  start: { x: number; y: number };
  origin: { x: number; y: number };
  moved: boolean;
}

// A press of the hand tool, which moves the view or is a click
interface Panning {
  button: number;
  start: { x: number; y: number };
  origin: { x: number; y: number };
  moved: boolean;
  card: CardView | null;
  area: Area | null;
  extra?: CalloutView | null;
  point?: PIXI.Point;
  onLabel?: boolean;
  titleLink: BodyLink | null;
}

// A resize of a card by a handle
interface Resizing {
  id: string;
  way: Way;
  from: { x: number; y: number };
  start: Box;
  scale: number;
  frameNode: Frame;
  shown: Box | null;
  stop: () => void;
}

// A center and a size
interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

// The keys of a pointer event that a drop reads
interface DropKeys {
  readonly ctrlKey?: boolean;
  readonly metaKey?: boolean;
  readonly shiftKey?: boolean;
}

// A pointer event as the drags read it: where it is, and the keys held
interface PointerAt extends DropKeys {
  readonly global: PIXI.PointData;
}

// What a drop does (dropAction)
type DropMode = 'sibling' | 'child' | null;
interface Piece {
  readonly id: string;
  readonly x: number;
  readonly y: number;
  readonly group: string | null;
}
type DropActionResult =
  | { readonly kind: 'group'; readonly target: string }
  | { readonly kind: 'move'; readonly parent: string }
  | { readonly kind: 'place'; readonly place: Piece[]; readonly leave: Piece[] };

// An item of a menu, and what a click on it does
type MenuItem = readonly [string, (e: PIXI.FederatedPointerEvent) => void];

// The fonts of the labels and of the titles, as CSS families
interface Fonts {
  readonly label: string;
  readonly title: string;
}

// A point of an outline, and one that may be marked to stay sharp
type Pt = [number, number];
type MarkedPt = [number, number] | [number, number, boolean];

// The groups of a card or a callout, the outermost first, and whether it is a callout
interface GroupKinds {
  readonly groups: string[];
  readonly callout: boolean;
}

// The blocks of a body (mdBlocks), as the comment above mdBlocks tells them
type Nest = ('list' | 'quote')[];
type Look = 'body' | 'heading' | 'code';
interface MdCellData {
  readonly text: string;
  readonly header: boolean;
}
type MdBlock =
  | { kind: 'text'; look: Look; text: string; nest: Nest; marker?: { text: string; at: number } }
  | { kind: 'rule'; nest: Nest; marker?: undefined }
  | { kind: 'table'; nest: Nest; rows: MdCellData[][]; marker?: undefined };
// A piece of text to be drawn, and one placed where it goes (mdLayout)
interface MdPiece {
  readonly text: string;
  readonly look: Look;
  readonly header?: boolean;
  readonly align: 'left' | 'center';
}
interface MdPlaced extends MdPiece {
  wrap: number;
  x: number;
  y: number;
  width: number;
  height: number;
}
type Measure = (piece: MdPiece, wrap: number) => { width: number; height: number };
interface MdLaidOut {
  width: number;
  height: number;
  texts: MdPlaced[];
  bars: { x: number; y: number; height: number }[];
  rules: { x: number; y: number; width: number | null }[];
}
// How the blocks are drawn (mdText)
interface MdStyle {
  readonly width: number;
  readonly fontFamily: string;
  readonly fontSize: number;
  readonly align: 'left' | 'center';
  readonly fill: number;
  readonly linkFill: number;
  readonly fadedFill: number;
  readonly edge: { color: number; width: number; join: 'round' } | null;
  readonly resolution: number;
}

const CROSS_SIZE = 8;
// The grid of the background, as of squared paper: the side of a cell, in pixels of the screen
// at any zoom (#1411)
const GRID_CELL = 16;
// Its lines, one pixel of the screen thick: a brown, laid thinly over the paper
const GRID_COLOR = '#8B5A2B';
const GRID_ALPHA = 0.15;
// A press that moves less than this is a click, not a drag
const DRAG_THRESHOLD = 3;
// The longest time between the two clicks of a double click, in ms, as Windows has it by default.
// Not the click count of PixiJS: it allows only 200ms, and only on the same child, so a click
// on the face and one on the bubble would not count.
const DOUBLE_CLICK_TIME = 500;
const MIN_ZOOM = 0.1;
const MAX_ZOOM = 5;
// How much one pixel of wheel scrolling scales the view
const ZOOM_PER_PIXEL = 0.0015;
// A wheel that counts in lines or pages, not pixels, is taken as this many pixels a line
const LINE_HEIGHT = 16;
// The labels get sharper up to this zoom; beyond it the textures would grow too large
const MAX_TEXT_ZOOM = 3;
// How long the wheel must rest before the labels are drawn again for the new zoom, in ms
const SHARPEN_DELAY = 150;
// What takes a drop shows it just before, and its color tells what the drop will do (ADR 053).
// With Ctrl, the dragged cards become siblings of what they are let go on: a card under the
// pointer and the frame of a group take this red. Red, as a light blue was hard to see on the
// blue of the selection and the blobs.
const SIBLING_COLOR = 0xef4444;
// With Shift and Ctrl, the dragged cards become children of the card they are let go on: that
// card takes this green. A group takes no color then, as nothing happens on it.
const CHILD_COLOR = 0x16a34a;
// How far the outline of a group keeps away from the cards in it
const GROUP_PADDING = 14;
// The radius of the circle that a group whose children are only callouts is drawn as, around
// the place of its item: about the outline of a group around one card
const CIRCLE_RADIUS = 40;
// How many points make that circle before the outline smooths them
const CIRCLE_POINTS = 16;
// How much the background of a card hides what lies behind it, while it is a drop target
const CARD_ALPHA = 0.4;
// How strong the icon behind the label of a card is
const ICON_ALPHA = 0.5;
// The frame of the group of the dragged cards while they are still in it with Ctrl held
const GROUP_HOLD_COLOR = 0x1d4ed8;
// The space between the label of a card and its sides
const CARD_PADDING = 12;
// The space between the text of a card and its top and bottom, when the text makes the card
// taller than its stored height
const CARD_TEXT_MARGIN = 4;
// The narrowest and the widest a card grows to fit its label
const CARD_MIN_WIDTH = 40;
const CARD_MAX_WIDTH = 320;
// The smallest a card can be scaled to, as the core keeps it. A larger card has no limit.
const MIN_CARD_SCALE = 0.5;
// The narrowest and the lowest a card can be resized to at scale 1, as the core keeps it. A card
// of another scale takes these times its scale.
const MIN_CARD_WIDTH = 40;
const MIN_CARD_HEIGHT = 20;
// The color of the ring of a selected card, and of the line of its handles
const SELECTION_COLOR = 0x3b82f6;
// How large a handle of a selected card is, and how wide the strip of an edge that grabs it, in
// pixels of the screen at any zoom and any scale of the card
const HANDLE_SIZE = 8;
// The width of the white edge around the characters of a group title
const TITLE_STROKE = 3;
// How much of the height of its characters a group title reaches into the area of the group
const TITLE_INSET = 1 / 3;
// How much a group title hides what lies behind it
const TITLE_ALPHA = 0.7;
// How many points of each curve of an outline the title is laid along
const CURVE_SAMPLES = 16;
// The sides a group title can lie along, as the core stores them
const TITLE_SIDES = [['top'], ['bottom'], ['left'], ['right']];
const UI_FONT_SIZE = 13;
// The size of the character of a callout on the canvas
const CALLOUT_SIZE = 45;
// How far from its center the character of a callout reaches. The face leaves a margin in its
// SVG, so the tail of the bubble points at the face, not at the edge of the SVG.
const CALLOUT_REACH = CALLOUT_SIZE * 0.4;
// The text of a callout, the space around it in its bubble, and the widest the text grows
const CALLOUT_FONT_SIZE = 11;
const BUBBLE_PADDING = 6;
const BUBBLE_TEXT_WIDTH = 144;
// How long the tail of a bubble is, and how wide where it leaves the bubble
const BUBBLE_TAIL = 9;
const BUBBLE_TAIL_BASE = 9;
// The space between the face and the tip of the tail of its bubble
const BUBBLE_GAP = 6;
// How far the line of a bubble wanders in and out, as if drawn by hand, and how far apart the
// points of that line are
const BUBBLE_WOBBLE = 1.2;
const BUBBLE_STEP = 8;
// The label of a link card, and every link in the text of a card, in the color of a link
const LINK_LABEL_COLOR = 0x1d4ed8;
// The size of the letters of the text of a card
const CARD_FONT_SIZE = 13;
// A white edge around the letters keeps the text readable over the icon and the groups behind
// it
const CARD_TEXT_EDGE = { color: 0xffffff, width: 3, join: 'round' as const };
// The color of struck text, which a Text cannot strike through
const CARD_STRUCK_COLOR = 0x888888;
// The width of a menu: as wide as its longest item, between these
const MENU_MIN_WIDTH = 140;
const MENU_MAX_WIDTH = 320;
// The space at the left and the right of the name of an item of a menu
const MENU_ITEM_PADDING = 12;
const MENU_ITEM_HEIGHT = 30;
// The handwritten font of the group titles and the callouts, copied to the root of the site by
// index.html. From the root: a relative path would be read from the folder of the page.
const TITLE_FONT = { family: '851 Tegaki Zatsu', url: '/851tegaki_zatsu_normal_0883.ttf' };
// How much of the blob of a card with a hidden label shows. The scene gives it a white blob,
// which would glare at full strength on the paper of the canvas.
const MASKED_ALPHA = 0.7;

// The callback that a setter of AtlasCanvasApi takes
type Callback<K extends keyof AtlasCanvasApi> = AtlasCanvasApi[K] extends (f: infer F, ...rest: never[]) => void ? F : never;
type CardCallbacks = Parameters<AtlasCanvasApi['setOnCard']>;

window.AtlasCanvas = class AtlasCanvas implements AtlasCanvasApi {
  // Only declared: each is set where it is told below, and a field of the class would set it to
  // undefined first
  declare onOpen: ConstructorParameters<AtlasCanvasConstructor>[1];
  declare onPlace: ConstructorParameters<AtlasCanvasConstructor>[2];
  declare onView: ConstructorParameters<AtlasCanvasConstructor>[3];
  declare drag: CardDrag | null;
  declare pan: { x: number; y: number };
  declare zoom: number;
  declare panning: Panning | null;
  declare selected: Set<string>;
  declare data: CardData[];
  declare calloutList: CalloutData[];
  declare destroyed: boolean;
  declare editable: boolean;
  declare labelFont: AtlasFont | null;
  declare titleFont: AtlasFont;
  declare started: boolean;
  declare app: PIXI.Application;
  declare ready: Promise<void>;
  // Set once PixiJS has started
  declare world: PIXI.Container;
  declare grid: PIXI.TilingSprite;
  declare root: Frame;
  declare frames: Map<string, Frame>;
  declare overlay: PIXI.Container;
  declare resizeObserver?: ResizeObserver;
  declare dropKeys?: (event: KeyboardEvent) => void;
  declare touches: Map<number, { x: number; y: number }>;
  declare pinch: { center: { x: number; y: number }; distance: number; zoom: number } | null;
  declare sharpenTimer?: ReturnType<typeof setTimeout>;
  declare scaleTimer?: ReturnType<typeof setTimeout>;
  declare menu?: PIXI.Container | null;
  declare menuKeys?: (e: KeyboardEvent) => void;
  declare groupDrag?: GroupDrag | null;
  declare lastGroupClick?: { group: string; time: number } | null;
  declare lastExtraClick?: { id: string; time: number } | null;
  declare listDrag?: DragState | null;
  declare resizing?: Resizing | null;
  declare onGroup?: Callback<'setOnGroup'>;
  declare onFollow?: Callback<'setOnFollow'>;
  declare onMove?: Callback<'setOnMove'>;
  declare onUngroup?: Callback<'setOnUngroup'>;
  declare onScale?: Callback<'setOnScale'>;
  declare onResize?: Callback<'setOnResize'>;
  declare onGroupTitle?: Callback<'setOnGroupTitle'>;
  declare onAddCallout?: Callback<'setOnAddCallout'>;
  declare onCallout?: Callback<'setOnCallout'>;
  declare onText?: Callback<'setOnText'>;
  declare onRemove?: Callback<'setOnRemove'>;
  declare onAddCard?: CardCallbacks[0];
  declare onEditCard?: CardCallbacks[1];
  declare onDeleteCard?: CardCallbacks[2];
  declare bodyOf?: CardCallbacks[3];
  declare colorOf?: CardCallbacks[4];

  // onOpen(path, newTab, newWindow) opens the page of a card whose label is clicked.
  // onPlace(id, x, y) places a card with its center at a point of the canvas, or a group or a
  // callout, named by the id of its item, with the place of its item there. The place of a
  // callout is the center of its character.
  // onView(panX, panY, zoom) keeps the view once the hand tool or the wheel has stopped.
  // panX, panY and zoom are the view to start with, as onView last gave them.
  // options: { editable, labelFont, titleFont }. editable is true unless it is false. A font is
  // { family, url }; labelFont is the font of the labels of the cards, and the cards are drawn
  // once it has come, so a label takes the width it has in that font. Without it, the labels
  // take the font of the page. titleFont is the font of the group titles and the callouts.
  constructor(
    host: HTMLElement,
    onOpen: AtlasCanvas["onOpen"],
    onPlace: AtlasCanvas["onPlace"],
    onView: AtlasCanvas["onView"],
    panX: number,
    panY: number,
    zoom: number,
    options: AtlasOptions = {},
  ) {
    this.onOpen = onOpen;
    this.onPlace = onPlace;
    this.onView = onView;
    this.drag = null;
    // How far the hand tool has moved the view from the center of the canvas
    this.pan = {
      x: Number.isFinite(panX) ? panX : 0,
      y: Number.isFinite(panY) ? panY : 0,
    };
    this.zoom = Number.isFinite(zoom) ? Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom)) : 1;
    this.panning = null;
    // The ids of the selected cards. Kept by id, as a new list of cards makes new views.
    this.selected = new Set();
    this.data = [];
    this.calloutList = [];
    this.destroyed = false;
    this.editable = options.editable !== false;
    this.labelFont = options.labelFont ?? null;
    this.titleFont = options.titleFont ?? TITLE_FONT;
    // The cards are drawn once this is set, after the font of the labels has come
    this.started = false;
    const labelFontReady = this.labelFont
      ? PIXI.Assets.load({ src: this.labelFont.url, data: { family: this.labelFont.family } }).catch(e =>
          console.warn('atlas: cannot load the font of the labels', e),
        )
      : Promise.resolve();
    this.app = new PIXI.Application();
    this.ready = this.app
      .init({
        resizeTo: host,
        // A pale ochre, as of old paper
        background: '#f8f2e4',
        antialias: true,
        resolution: window.devicePixelRatio || 1,
        autoDensity: true,
      })
      .then(() => {
        // The page may have been left while PixiJS was starting
        if (this.destroyed) {
          this.app.destroy({ removeView: true }, { children: true });
          return;
        }
        host.appendChild(this.app.canvas);
        this.world = new PIXI.Container();
        // The frame of the canvas, which what is in no group lies in, and the frames of the
        // groups by the ids of their items
        this.root = frame(null);
        this.frames = new Map();
        this.world.addChild(cross(), this.root);
        // The menu, in pixels of the screen above the scaled view
        this.overlay = new PIXI.Container();
        // The grid of the paper lies under all else, in pixels of the screen as the menu is
        this.grid = gridSprite(this.app.renderer.resolution);
        this.app.stage.addChild(this.grid, this.world, this.overlay);
        this.app.renderer.on('resize', () => this.center());
        // resizeTo follows the window only. The host also changes size when the list of
        // unplaced cards beside it fills or empties, which would leave the center off.
        this.resizeObserver = new ResizeObserver(() => this.app.resize());
        this.resizeObserver.observe(host);
        this.listenForHand();
        // On the window: the canvas does not hold the keyboard focus
        this.dropKeys = event => this.followDropKeys(event);
        window.addEventListener('keydown', this.dropKeys);
        window.addEventListener('keyup', this.dropKeys);
        this.center();
        return labelFontReady;
      })
      .then(() => {
        if (this.destroyed || !this.root) {
          return;
        }
        this.started = true;
        this.build();
        this.loadTitleFont();
      });
  }

  // The stage takes a press anywhere on the canvas, also between the cards
  listenForHand() {
    const stage = this.app.stage;
    stage.eventMode = 'static';
    stage.hitArea = this.app.screen;
    stage.on('pointerdown', e => this.startPan(e));
    stage.on('globalpointermove', e => this.movePan(e));
    stage.on('pointerup', e => this.endPan(e));
    stage.on('pointerupoutside', e => this.endPan(e));
    // A listener of its own, not the wheel event of PixiJS: that one is passive, so it
    // cannot keep the page from scrolling
    this.app.canvas.addEventListener('wheel', e => this.zoomAt(e), { passive: false });
    this.listenForPinch();
    // The right button moves the view; the menu of the browser would open at its end. An
    // editable canvas is in the app, which keeps that menu away itself.
    if (!this.editable) {
      this.app.canvas.addEventListener('contextmenu', e => e.preventDefault());
    }
  }

  // The fonts of the labels and of the titles, each followed by the font of the page for the
  // characters it does not have
  fonts() {
    const page = uiFont();
    return {
      label: this.labelFont ? `"${this.labelFont.family}", ${page}` : page,
      title: `"${this.titleFont.family}", ${page}`,
    };
  }

  // Two fingers scale the view, as the wheel does: the point between them stays under them,
  // and moving them together moves the view. The touches are read from the canvas itself, as
  // PixiJS gives each pointer alone. The browser would scale or scroll the page with the same
  // fingers, so it is told to leave the touches to the canvas.
  listenForPinch() {
    const canvas = this.app.canvas;
    canvas.style.touchAction = 'none';
    this.touches = new Map();
    this.pinch = null;
    const point = (e: PointerEvent) => {
      const rect = canvas.getBoundingClientRect();
      return { x: e.clientX - rect.left, y: e.clientY - rect.top };
    };
    canvas.addEventListener('pointerdown', e => {
      if (e.pointerType !== 'touch') {
        return;
      }
      this.touches.set(e.pointerId, point(e));
      if (this.touches.size === 2) {
        this.startPinch();
      }
    });
    canvas.addEventListener('pointermove', e => {
      if (!this.touches.has(e.pointerId)) {
        return;
      }
      this.touches.set(e.pointerId, point(e));
      if (this.pinch && this.touches.size === 2) {
        this.movePinch();
      }
    });
    const end = (e: PointerEvent) => {
      if (!this.touches.delete(e.pointerId)) {
        return;
      }
      if (this.pinch) {
        this.endPinch();
      }
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
  }

  // The second finger ends the pan of the first: the view follows the pair from here
  startPinch() {
    this.closeMenu();
    this.panning = null;
    this.showHand();
    const { center, distance } = this.pinchSpan();
    this.pinch = { center, distance, zoom: this.zoom };
  }

  movePinch() {
    const { center, distance } = this.pinchSpan();
    const pinch = this.pinch!;
    this.pan = { x: this.pan.x + center.x - pinch.center.x, y: this.pan.y + center.y - pinch.center.y };
    pinch.center = center;
    this.zoomTo((this.zoom * distance) / pinch.distance, center.x, center.y);
    pinch.distance = distance;
  }

  // The finger that stays may go on alone; it starts no pan, as its press has passed. The view
  // is kept here once for the whole pinch: the wait of zoomTo would keep it a second time.
  endPinch() {
    this.pinch = null;
    clearTimeout(this.sharpenTimer);
    this.sharpenText();
    this.keepView();
  }

  // The point between the two fingers, in pixels of the canvas, and how far apart they are
  pinchSpan() {
    const [a, b] = [...this.touches.values()];
    return {
      center: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
      distance: Math.max(1, Math.hypot(b.x - a.x, b.y - a.y)),
    };
  }

  // The point under the pointer stays where it is while the view is scaled
  zoomAt(e: WheelEvent) {
    e.preventDefault();
    // The menu would be left behind
    this.closeMenu();
    const delta = e.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? e.deltaY : e.deltaY * LINE_HEIGHT;
    if ((e.ctrlKey || e.metaKey) && this.selected.size > 0) {
      this.scaleSelected(Math.exp(-delta * ZOOM_PER_PIXEL));
      return;
    }
    const rect = this.app.canvas.getBoundingClientRect();
    this.zoomTo(this.zoom * Math.exp(-delta * ZOOM_PER_PIXEL), e.clientX - rect.left, e.clientY - rect.top);
  }

  // Scales the view to `zoom`, within its limits, so that the point (px, py) of the canvas
  // stays where it is
  zoomTo(wanted: number, px: number, py: number) {
    const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, wanted));
    const ratio = zoom / this.zoom;
    const cx = this.app.screen.width / 2;
    const cy = this.app.screen.height / 2;
    // The origin sits at the center plus the pan; it moves toward or away from the pointer
    this.pan = {
      x: px - (px - cx - this.pan.x) * ratio - cx,
      y: py - (py - cy - this.pan.y) * ratio - cy,
    };
    this.zoom = zoom;
    this.center();
    for (const view of this.cardViews()) {
      if (view.cardHandles?.visible) {
        this.layHandles(view);
      }
    }
    // Drawing every label again on each step of the wheel or the fingers would make the zoom
    // stutter. The view is kept then too, not on each step. Fingers that rest are not let go
    // yet: they keep the view once, when they are (endPinch).
    clearTimeout(this.sharpenTimer);
    this.sharpenTimer = setTimeout(() => {
      this.sharpenText();
      if (!this.pinch) {
        this.keepView();
      }
    }, SHARPEN_DELAY);
  }

  // The selected cards grow or shrink by the factor, each around its center, as the pivot is
  // there. Only the outlines of their groups are drawn again. The scales are saved once the
  // wheel rests, as each save gives a new list of cards.
  scaleSelected(factor: number) {
    const views = this.cardViews().filter(v => this.selected.has(v.cardData.id));
    for (const view of views) {
      const scale = Math.max(MIN_CARD_SCALE, view.scale.x * factor);
      view.scale.set(scale);
      view.cardData.width = view.cardWidth * scale;
      view.cardData.height = view.cardHeight * scale;
      this.layHandles(view);
    }
    const extras = this.extras().filter(v => this.selected.has(v.extraId));
    for (const view of extras) {
      view.scale.set(Math.max(MIN_CARD_SCALE, view.scale.x * factor));
    }
    // Not a drag: the outlines of the groups of these cards and callouts only, with no frame shown
    const still = <V extends View>(list: V[]) => list.map(v => ({ view: v, x: v.x, y: v.y }));
    this.drawGroups({ origins: still(views), extras: still(extras), moved: false });
    clearTimeout(this.scaleTimer);
    this.scaleTimer = setTimeout(() => {
      this.sharpenText();
      if (this.onScale) {
        for (const view of views) {
          this.onScale(view.cardData.id, view.scale.x);
        }
        for (const view of extras) {
          this.onScale(view.extraId, view.scale.x);
        }
      }
    }, SHARPEN_DELAY);
  }

  // The labels are drawn in as many pixels as they cover on the screen, so they stay sharp
  // when the view or the card is scaled up. Not ahead of time for the largest zoom: every
  // label would then hold a texture many times its size.
  textResolution(scale = 1) {
    const zoom = Math.min(MAX_TEXT_ZOOM, Math.max(1, this.zoom * scale));
    return (window.devicePixelRatio || 1) * zoom;
  }

  // The icons are drawn once for the largest zoom of the labels: they are small, and a texture
  // is shared by every card of the same tags
  iconResolution() {
    return (window.devicePixelRatio || 1) * MAX_TEXT_ZOOM;
  }

  sharpenText() {
    for (const view of this.cardViews()) {
      const resolution = this.textResolution(view.scale.x);
      // Each Text of the body of the card
      for (const text of view.cardLabel.texts) {
        if (text.resolution !== resolution) {
          text.resolution = resolution;
        }
      }
    }
    for (const view of this.extras()) {
      const resolution = this.textResolution(view.scale.x);
      if (view.extraLabel.resolution !== resolution) {
        view.extraLabel.resolution = resolution;
      }
    }
    const resolution = this.textResolution();
    for (const area of this.areas()) {
      for (const char of area.titleChars?.children ?? []) {
        // The icon before a title is no Text: it is given the resolution all the same
        if ((char as PIXI.Text).resolution !== resolution) {
          (char as PIXI.Text).resolution = resolution;
        }
      }
    }
  }

  startPan(e: PIXI.FederatedPointerEvent) {
    // The menu takes its own presses. A press anywhere else closes it.
    if (this.overlay.children.length > 0 && within(e.target, this.overlay)) {
      return;
    }
    this.closeMenu();
    const card = cardOf(e.target);
    if (!this.editable) {
      this.startViewPan(e, card);
      return;
    }
    // The left button on a card drags the card, on a group its cards; elsewhere it moves the
    // view
    if (e.button === 0 && extraOf(e.target)) {
      return;
    }
    if (e.button === 0 && !card && (e.target as Hit)?.groupArea && !this.panning && !this.groupDrag) {
      this.startGroupDrag(e, e.target as Area);
      return;
    }
    const hand = e.button === 2 || (e.button === 0 && !card);
    if (!hand || this.panning) {
      return;
    }
    this.panning = {
      button: e.button,
      start: { x: e.global.x, y: e.global.y },
      origin: { x: this.pan.x, y: this.pan.y },
      moved: false,
      // A right click that does not move opens the menu of this card, of this group, of this
      // callout or link card, or else of the canvas at this point
      card,
      area: (e.target as Hit)?.groupArea ? (e.target as Area) : null,
      extra: extraOf(e.target),
      point: this.world.toLocal(e.global),
      titleLink: titleLinkOf(e.target),
    };
    this.showHand();
  }

  // A press anywhere on a canvas that is not editable moves the view. One that does not move is
  // a click, which opens the page of a label, or with the right button the menu of what it is on.
  startViewPan(e: PIXI.FederatedPointerEvent, card: CardView | null) {
    if (this.panning || (e.button !== 0 && e.button !== 2)) {
      return;
    }
    this.panning = {
      button: e.button,
      start: { x: e.global.x, y: e.global.y },
      origin: { x: this.pan.x, y: this.pan.y },
      moved: false,
      card,
      area: (e.target as Hit)?.groupArea ? (e.target as Area) : null,
      extra: extraOf(e.target),
      onLabel: Boolean(card) && e.target === (card as CardView).cardLabel,
      titleLink: titleLinkOf(e.target),
    };
    this.showHand();
  }

  movePan(e: PIXI.FederatedPointerEvent) {
    if (this.groupDrag) {
      this.moveGroupDrag(e);
      return;
    }
    const panning = this.panning;
    if (!panning || this.pinch) {
      return;
    }
    const dx = e.global.x - panning.start.x;
    const dy = e.global.y - panning.start.y;
    if (!panning.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) {
      return;
    }
    if (!panning.moved) {
      panning.moved = true;
      this.showHand();
    }
    this.pan = { x: panning.origin.x + dx, y: panning.origin.y + dy };
    this.center();
  }

  endPan(e: PIXI.FederatedPointerEvent) {
    if (this.groupDrag && e.button === 0) {
      this.endGroupDrag(e);
      return;
    }
    const panning = this.panning;
    if (!panning || e.button !== panning.button) {
      return;
    }
    this.panning = null;
    this.showHand();
    if (panning.moved) {
      this.keepView();
    } else if (panning.button === 0 && panning.titleLink) {
      this.openLink(panning.titleLink, e.ctrlKey || e.metaKey, e.shiftKey);
    } else if (!this.editable) {
      const data = panning.card?.cardData;
      const link = textLink(data);
      if (panning.button === 0 && panning.onLabel && link) {
        this.openLink(link, e.ctrlKey || e.metaKey, e.shiftKey);
      } else if (panning.button === 2 && data && !data.masked && !(panning.card as CardView).destroyed) {
        // Only a page that can show the dialog offers View Text
        const names = this.onText ? cardMenu(data, false) : [];
        const actions: Record<string, () => void> = { 'View Text': () => this.openViewDialog(data) };
        this.openMenu(
          [...names.map((name): MenuItem => [name, actions[name]]), ...this.linkItems(data.links)],
          e.global.x,
          e.global.y,
        );
      } else if (panning.button === 2 && panning.extra?.calloutData && !panning.extra.destroyed) {
        const data = panning.extra.calloutData;
        // Only a page that can show the dialog offers View Text, as for a card
        const items: MenuItem[] = this.onText ? [['View Text', () => this.openCalloutViewDialog(data)]] : [];
        this.openMenu(items, e.global.x, e.global.y);
      } else if (panning.button === 2 && panning.area && !panning.area.destroyed) {
        this.openMenu(this.linkItems(this.groupData(panning.area.label)?.links), e.global.x, e.global.y);
      }
    } else if (panning.button === 2 && panning.card && !panning.card.destroyed) {
      const data = panning.card.cardData;
      const actions: Record<string, () => void> = {
        Edit: () => this.openCardDialog({ id: data.id }),
        'Remove from Atlas': () => this.onRemove?.(data.id),
        'Delete Card': () => this.onDeleteCard?.(data.id),
      };
      this.openMenu(
        [...cardMenu(data, true).map((name): MenuItem => [name, actions[name]]), ...this.linkItems(data.links)],
        e.global.x,
        e.global.y,
      );
    } else if (panning.button === 2 && panning.extra?.calloutData && !panning.extra.destroyed) {
      const data = panning.extra.calloutData;
      this.openMenu([['Edit', () => this.openCalloutDialog(data)]], e.global.x, e.global.y);
    } else if (panning.button === 2 && panning.area && !panning.area.destroyed) {
      const group = panning.area.label;
      this.openMenu(
        [['Edit', () => this.openTitleDialog(group)], ...this.linkItems(this.groupData(group)?.links)],
        e.global.x,
        e.global.y,
      );
    } else if (panning.button === 2) {
      const { x, y } = panning.point as PIXI.Point;
      const actions: Record<string, () => void> = {
        'Add Card': () => this.openCardDialog({ x, y }),
        'Add Callout': () => this.openCalloutDialog({ x, y }),
      };
      this.openMenu(
        canvasMenu().map((name): MenuItem => [name, actions[name]]),
        e.global.x,
        e.global.y,
      );
    } else if (panning.button === 0 && !panning.card) {
      // A click between the cards lets go of the selection
      this.select([]);
    }
  }

  // The font file is large, so the titles and the callouts show in the font of the app until it
  // has come; then they are drawn again in it. PixiJS draws a Text once and would keep the first font.
  loadTitleFont() {
    PIXI.Assets.load({ src: this.titleFont.url, data: { family: this.titleFont.family } })
      .then(() => {
        if (!this.destroyed && !this.drag && !this.groupDrag) {
          this.build();
        }
      })
      .catch(e => console.warn('atlas: cannot load the font of the group titles', e));
  }

  // The items of a menu that open the links of a body, each as a click on it would: in a new tab
  // with Ctrl or Command, and in a window with Shift
  linkItems(links: readonly BodyLink[] | undefined): MenuItem[] {
    return linkMenu(links).map(([name, link]): MenuItem => [
      name,
      e => this.openLink(link, e.ctrlKey || e.metaKey, e.shiftKey),
    ]);
  }

  // Opens a link of the body of a card or a group: a page by the path that its card opens, any
  // other link as a page follows it
  openLink(link: BodyLink, newTab: boolean, newWindow: boolean) {
    if (link.path !== undefined) {
      this.onOpen(link.path, newTab, newWindow);
    } else {
      this.onFollow?.(link.link as AtlasFollowLink, newTab, newWindow);
    }
  }

  // A menu at a point of the screen, for a group, a callout, a link card or the canvas. Its items
  // are [name, action] pairs; an action is given the event of the click. A menu without items
  // does not open. It is as wide as its longest name, which is cut short beyond the widest menu.
  openMenu(items: readonly MenuItem[], x: number, y: number) {
    this.closeMenu();
    if (items.length === 0) {
      return;
    }
    const labels = items.map(([name]) => uiText(name));
    const width = Math.ceil(
      Math.min(MENU_MAX_WIDTH, Math.max(MENU_MIN_WIDTH, ...labels.map(l => l.width + 2 * MENU_ITEM_PADDING))),
    );
    for (const label of labels) {
      shorten(label, width - 2 * MENU_ITEM_PADDING);
    }
    const height = 8 + items.length * MENU_ITEM_HEIGHT;
    const menu = new PIXI.Container();
    menu.addChild(
      new PIXI.Graphics()
        .roundRect(0, 0, width, height, 6)
        .fill(0xffffff)
        .stroke({ color: 0xdddddd, width: 1 }),
    );
    items.forEach(([, action], i) => {
      // Drawn with PixiJS alone, so a page that loads no more than it, as a static site, has it
      const item = new PIXI.Container();
      const back = new PIXI.Graphics().rect(0, 0, width, MENU_ITEM_HEIGHT).fill(0xffffff);
      const label = labels[i];
      // The text at the left, as in the other menus of the app
      label.anchor.set(0, 0.5);
      label.position.set(MENU_ITEM_PADDING, MENU_ITEM_HEIGHT / 2);
      item.addChild(back, label);
      item.eventMode = 'static';
      item.cursor = 'pointer';
      item.hitArea = new PIXI.Rectangle(0, 0, width, MENU_ITEM_HEIGHT);
      item.on('pointerover', () => {
        back.tint = 0xf0f0f0;
      });
      item.on('pointerout', () => {
        back.tint = 0xffffff;
      });
      item.on('pointertap', e => {
        this.closeMenu();
        action(e);
      });
      // An item lies with its top left at its position
      item.position.set(0, 4 + i * MENU_ITEM_HEIGHT);
      menu.addChild(item);
    });
    // Kept on the screen near its right and bottom edges
    menu.position.set(
      Math.min(x, this.app.screen.width - width - 4),
      Math.min(y, this.app.screen.height - height - 4),
    );
    this.menu = menu;
    this.overlay.addChild(menu);
    // A click at once, before the next frame, finds its item
    this.drawNow();
    this.menuKeys = e => {
      if (e.key === 'Escape') {
        this.closeMenu();
      }
    };
    window.addEventListener('keydown', this.menuKeys);
  }

  closeMenu() {
    if (!this.menu) {
      return;
    }
    window.removeEventListener('keydown', this.menuKeys as (e: KeyboardEvent) => void);
    this.menu.destroy({ children: true });
    this.menu = null;
  }

  // The Edit of a group: the body of its item as Markdown, which is its title, and the side of
  // the outline the title lies along
  openTitleDialog(group: string) {
    const data = this.groupData(group);
    this.openTextDialog({
      name: 'Edit',
      text: this.bodyOf?.(group) ?? data?.title,
      side: data?.titleSide,
      done: (side: string | null, text: string) => this.onGroupTitle?.(group, side as string, text),
    });
  }

  // A group as the cards or the callouts in it carry it
  groupData(group: string): GroupRef | null {
    for (const data of [...this.data, ...this.calloutList]) {
      const found = groupsOf(data).find(g => g.id === group);
      if (found) {
        return found;
      }
    }
    return null;
  }

  // The Edit of a callout: its text and the side of the character its bubble is on. A callout
  // without a key is a new one at its point.
  openCalloutDialog(callout: CalloutData) {
    this.openTextDialog({
      name: callout.key ? 'Edit' : 'Add Callout',
      text: callout.text,
      side: callout.side,
      done: (side: string | null, text: string) => {
        if (callout.key) {
          this.onCallout?.(callout.key, side as string, text);
        } else {
          this.onAddCallout?.(callout.x, callout.y, side as string, text);
        }
      },
    });
  }

  // The Edit of a card, named by its id, or the Add Card of a new one at a point: the body of
  // its item as Markdown. A card has no side to pick. It has a color to pick when the page gives
  // one to start at (colorOf): the page knows which cards take a color, and which colors.
  openCardDialog({ id, x, y }: { id?: string; x?: number; y?: number }) {
    this.openTextDialog({
      name: id ? 'Edit' : 'Add Card',
      id,
      text: id ? this.bodyOf?.(id) : '',
      sided: false,
      color: this.colorOf?.(id ?? null),
      done: (_side: string | null, text: string, color: string | null) => {
        if (id) {
          this.onEditCard?.(id, text, color);
        } else {
          this.onAddCard?.(x as number, y as number, text, color);
        }
      },
    });
  }

  // View Text of a card on a canvas that is not editable: the body of its item, to read only
  // (viewAsked).
  openViewDialog(data: CardData) {
    this.onText?.(viewAsked(data, this.bodyOf?.(data.id)), () => {});
  }

  // View Text of a callout on a canvas that is not editable: its text, to read only
  // (calloutViewAsked).
  openCalloutViewDialog(data: CalloutData) {
    this.onText?.(calloutViewAsked(data), () => {});
  }

  // A dialog of a text, with a side to pick unless it is not `sided`, and a color to pick when
  // one is given to start at, which the shell opens and draws: onText(asked, done) as setOnText
  // gives it. OK gives them to `done(side, text, color)`; the core takes an empty text as none.
  openTextDialog({
    name,
    id,
    text,
    side,
    sided = true,
    color,
    done,
  }: {
    name: string;
    id?: string;
    text?: string | null;
    side?: string | null;
    sided?: boolean;
    color?: string | null;
    done: (side: string | null, text: string, color: string | null) => void;
  }) {
    this.onText?.(textAsked({ name, id, text, side, sided, color }), done);
  }

  // A group is dragged by its frame, without Ctrl: all that is in it moves with it, and nothing
  // in it is placed anew. It keeps its cards and joins no other group.
  startGroupDrag(e: PIXI.FederatedPointerEvent, area: Area) {
    const node = this.frames.get(area.label) as Frame;
    this.groupDrag = {
      group: area.label,
      node,
      start: { x: e.global.x, y: e.global.y },
      origin: { x: node.x, y: node.y },
      // No card moves in its own frame
      origins: [],
      moved: false,
    };
    // Nothing else takes the press or shows its cursor while the group moves
    this.root.interactiveChildren = false;
  }

  moveGroupDrag(e: PIXI.FederatedPointerEvent) {
    const drag = this.groupDrag as GroupDrag;
    const dx = e.global.x - drag.start.x;
    const dy = e.global.y - drag.start.y;
    if (!drag.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) {
      return;
    }
    if (!drag.moved) {
      drag.moved = true;
      this.showFrames(drag);
      this.app.stage.cursor = 'grabbing';
    }
    // The pointer moves in pixels of the screen, the frame in units of the scaled view
    drag.node.position.set(drag.origin.x + dx / this.zoom, drag.origin.y + dy / this.zoom);
    // A plain copy: `global` is reused for the next event
    drag.pointer = new PIXI.Point(e.global.x, e.global.y);
    // Only the outlines of the groups around it change: its own moves with it. With Ctrl they
    // keep the shape they had before the drag, and the group leaves the one it is right in
    // when it is let go outside it, as a card does.
    this.showDrag(drag, e);
  }

  endGroupDrag(e: PIXI.FederatedPointerEvent) {
    const drag = this.groupDrag as GroupDrag;
    this.groupDrag = null;
    this.root.interactiveChildren = true;
    this.app.stage.cursor = 'default';
    if (!drag.moved) {
      // A click on a group, as between the cards, lets go of the selection. A double click
      // opens the dialog of its title.
      this.select([]);
      const last = this.lastGroupClick;
      if (last && last.group === drag.group && e.timeStamp - last.time < DOUBLE_CLICK_TIME) {
        this.lastGroupClick = null;
        this.openTitleDialog(drag.group);
      } else {
        this.lastGroupClick = { group: drag.group, time: e.timeStamp };
      }
      return;
    }
    this.showFrames(null);
    const mode = dropMode(e);
    const target = mode ? this.groupTargetAt(drag, e) : null;
    const join = mode === 'sibling' && !target ? this.joinAreaAt(drag, e) : null;
    this.showDropTargets(drag, null);
    // The group is placed as a card is, by the id of its item: only its own place changes.
    // With Ctrl or with Shift and Ctrl, it joins what it is let go on as a card does, with
    // all that is in it, and the same batch saves its place.
    const { x, y } = onCanvas(drag.node.outer, drag.node.x, drag.node.y);
    const pieces = [{ id: drag.group, x, y, group: chainOf(drag.node.outer)[0] ?? null }];
    this.drop(
      dropAction({
        mode,
        target: target?.cardData.id ?? null,
        join: join?.label ?? null,
        outside: drag.outside,
        pieces,
      }),
      pieces,
    );
  }

  // Tells what a drop does (dropAction). The pieces are those the action was made from, each
  // with its place on the canvas, and a callout with how its move is saved. With Ctrl, what is
  // let go on a card becomes a sibling of that card, and what is let go in the area of another
  // group goes under the item of that group. With Shift and Ctrl, what is let go on a card goes
  // under that card, and nothing else changes. One change does it and saves the places, so it
  // is undone as one.
  drop(action: DropActionResult, pieces: Piece[]) {
    const ids = (list: Piece[]) => JSON.stringify(list.map(piece => piece.id));
    const places = (list: Piece[]) => JSON.stringify(list.map(({ id, x, y }) => ({ id, x, y })));
    if (action.kind === 'group') {
      this.onGroup?.(ids(pieces), action.target, places(pieces));
      return;
    }
    if (action.kind === 'move') {
      this.onMove?.(ids(pieces), action.parent, places(pieces));
      return;
    }
    for (const piece of action.place) {
      this.onPlace(piece.id, piece.x, piece.y);
    }
    if (action.leave.length > 0) {
      this.onUngroup?.(ids(action.leave), places(action.leave));
    }
  }

  // The views of the cards, in the order they are drawn: those of a group before those of the
  // group it is in, and the later of two after the earlier
  cardViews(): CardView[] {
    const out: CardView[] = [];
    const walk = (node: Frame) => {
      node.inner.children.forEach(walk);
      out.push(...node.cardLayer.children);
    };
    walk(this.root);
    return out;
  }

  // The areas of the groups, in the order they are drawn: that of a group before those of the
  // groups in it
  areas(): Area[] {
    return framesIn(this.root)
      .map(node => node.area)
      .filter(Boolean) as Area[];
  }

  // The frame of the innermost group of a chain of groups, the outermost first; that of the
  // canvas for no group. A frame that is not there yet is made in the frame of the group above
  // it. Each lies where its group says, counted from the group above it.
  frameOf(chain: readonly GroupRef[]): Frame {
    let node = this.root;
    for (const group of chain) {
      let inner = this.frames.get(group.id);
      if (!inner) {
        inner = frame(node);
        inner.groupId = group.id;
        this.frames.set(group.id, inner);
        node.inner.addChild(inner);
      }
      // A scene made before the groups had places gives none: the group lies at the origin
      inner.position.set(group.x ?? 0, group.y ?? 0);
      node = inner;
    }
    return node;
  }

  // The ids of the groups whose outlines a drag changes, which are those it can leave with Ctrl
  // (heldGroups): those of the dragged cards and callouts, or those around a dragged group, and
  // with `own` that group itself
  groupsOfDrag(drag: DragState, own = false): Set<string> {
    const moving = [...drag.origins, ...(drag.extras ?? [])];
    const held = heldGroups({
      dragged: moving.map(o => groupsOf(dataOf(o.view)).map(g => g.id)),
      around: drag.node ? chainOf(drag.node.outer) : [],
    });
    return own && drag.node ? new Set([...held, drag.group as string]) : held;
  }

  select(ids: Iterable<string>) {
    this.selected = new Set(ids);
    this.showSelection();
  }

  showSelection() {
    for (const view of this.cardViews()) {
      const selected = this.selected.has(view.cardData.id);
      view.cardSelection.visible = selected;
      if (view.cardHandles) {
        view.cardHandles.visible = selected;
        this.layHandles(view);
      }
    }
    for (const view of this.extras()) {
      view.extraSelection.visible = this.selected.has(view.extraId);
    }
  }

  // The views that are no cards: the callouts. They are selected, dragged and scaled as the
  // cards are, but are not put into a group or taken out of one. Each knows its id, its label,
  // its selection ring, and how a move or a scale of it is saved.
  extras(): CalloutView[] {
    return framesIn(this.root).flatMap(node => node.calloutLayer.children);
  }

  // A card or a callout taken off the canvas is no longer selected
  keepSelection() {
    const ids = new Set([...this.data.map(d => d.id), ...this.calloutList.map(d => d.key)]);
    this.selected = new Set([...this.selected].filter(id => ids.has(id)));
    this.showSelection();
  }

  keepView() {
    this.onView?.(this.pan.x, this.pan.y, this.zoom);
  }

  // While the hand tool is on, the cards neither take a press nor show their own cursors
  showHand() {
    this.root.interactiveChildren = this.panning === null;
    // A press that has not moved yet may still be a click, so it keeps the plain cursor.
    // Not grab: that is the cursor of a card, which moves the card and not the view.
    const moving = this.panning !== null && this.panning.moved;
    this.app.stage.cursor = moving ? 'move' : 'default';
  }

  // The point of the card coordinates under a point of the screen, or null before PixiJS
  // has started
  toWorldX(clientX: number): number | null {
    return this.world
      ? (clientX - this.app.canvas.getBoundingClientRect().left - this.world.x) / this.zoom
      : null;
  }

  toWorldY(clientY: number): number | null {
    return this.world
      ? (clientY - this.app.canvas.getBoundingClientRect().top - this.world.y) / this.zoom
      : null;
  }

  // An unplaced card dragged over the canvas from the list beside it. With Ctrl, or with Shift
  // and Ctrl, the card or the area of a group under the pointer shows what the drop would do,
  // as for cards dragged on the canvas.
  dragOverFromList(clientX: number, clientY: number, ctrl: boolean, shift = false) {
    if (!this.world) {
      return;
    }
    this.listDrag ??= { origins: [], target: null, join: null };
    const e = this.listDragPointer(clientX, clientY, ctrl, shift);
    this.showDropTargets(this.listDrag, e);
  }

  // The unplaced card has left the canvas or been let go: nothing is shown as its group
  endDragFromList() {
    if (!this.listDrag) {
      return;
    }
    this.showDropTargets(this.listDrag, null);
    this.listDrag = null;
  }

  // The card under the pointer that takes an unplaced card let go here with Ctrl, or with Shift
  // and Ctrl. Null without Ctrl.
  groupTargetFromList(clientX: number, clientY: number, ctrl: boolean): string | null {
    if (!this.world || !ctrl) {
      return null;
    }
    const e = this.listDragPointer(clientX, clientY, ctrl);
    return this.groupTargetAt({ origins: [] }, e)?.cardData.id ?? null;
  }

  // The item an unplaced card let go here with Ctrl goes under: the one of the innermost group
  // whose area is under the pointer. Null without Ctrl, and on a card, whose group it joins.
  parentFromList(clientX: number, clientY: number, ctrl: boolean): string | null {
    if (!this.world || !ctrl) {
      return null;
    }
    const drag = { origins: [] };
    const e = this.listDragPointer(clientX, clientY, ctrl);
    return this.groupTargetAt(drag, e) ? null : (this.joinAreaAt(drag, e)?.label ?? null);
  }

  // A point of the page as the pointer events of the canvas give it
  listDragPointer(clientX: number, clientY: number, ctrl: boolean, shift = false): PointerAt {
    const rect = this.app.canvas.getBoundingClientRect();
    return { global: new PIXI.Point(clientX - rect.left, clientY - rect.top), ctrlKey: ctrl, shiftKey: shift };
  }

  // What would take the cards of a drag if they were let go now shows it, in the color of what
  // the drop would do: with Ctrl the card under the pointer, or else the area of a group there,
  // in the color of a sibling, and with Shift and Ctrl the card under the pointer in the color
  // of a child. Without `e`, or without these keys, nothing shows.
  showDropTargets(drag: DragState, e: PointerAt | null) {
    const mode = e ? dropMode(e) : null;
    const target = mode ? this.groupTargetAt(drag, e as PointerAt) : null;
    this.showJoinGroup(drag, mode === 'sibling' && !target ? e : null);
    this.showGroupTarget(drag, target, mode === 'child' ? CHILD_COLOR : SIBLING_COLOR);
  }

  // The keys of a drop may be pressed or let go while the pointer rests: what would take the
  // drop is shown again for the keys as they are now
  followDropKeys(event: KeyboardEvent) {
    const drag = this.drag ?? this.groupDrag;
    if (!drag?.moved || !drag.pointer || !['Control', 'Meta', 'Shift'].includes(event.key)) {
      return;
    }
    const e = {
      global: drag.pointer,
      ctrlKey: event.ctrlKey,
      metaKey: event.metaKey,
      shiftKey: event.shiftKey,
    };
    this.showDrag(drag, e);
  }

  // The groups and the targets of a drag of cards on the canvas, for where the pointer is and
  // the keys that are held
  showDrag(drag: DragState, e: PointerAt) {
    const mode = dropMode(e);
    // Only a drop with Ctrl alone can take the cards and the callouts out of their groups
    const ctrl = mode === 'sibling';
    this.drawGroups(drag, ctrl);
    drag.ctrlShape = ctrl;
    this.showDropTargets(drag, mode ? e : null);
    if (ctrl) {
      this.showHeldGroups(drag, e);
    } else {
      drag.outside = null;
    }
  }

  // onGroup(idsJson, targetId, placesJson) makes what was let go with Ctrl on a card siblings of
  // that card. ids names cards, callouts and groups; places is [{ id, x, y }], where each was
  // let go on the canvas, which the same change saves.
  setOnGroup(onGroup: Callback<'setOnGroup'>) {
    this.onGroup = onGroup;
  }

  // onFollow(link, newTab, newWindow) follows a link in the text of a card. link is
  // { kind, url }: kind is Page, Web or File, as the core names the links of a page.
  setOnFollow(onFollow: Callback<'setOnFollow'>) {
    this.onFollow = onFollow;
  }

  // onMove(idsJson, parentId, placesJson) puts what was let go with Ctrl in the area of another
  // group under the item of that group, and what was let go with Shift and Ctrl on a card
  // under that card
  setOnMove(onMove: Callback<'setOnMove'>) {
    this.onMove = onMove;
  }

  // onUngroup(idsJson, placesJson) takes what was let go outside its group with Ctrl out of it
  setOnUngroup(onUngroup: Callback<'setOnUngroup'>) {
    this.onUngroup = onUngroup;
  }

  // onScale(id, scale) scales a card, named as onPlace names it, or a callout, named by the id
  // of its item, around the center of its character
  setOnScale(onScale: Callback<'setOnScale'>) {
    this.onScale = onScale;
  }

  // onResize(id, x, y, width, height) resizes a card, named as onPlace names it, by a handle:
  // x and y are its new center on the canvas, and width and height its size there, as scaled
  setOnResize(onResize: Callback<'setOnResize'>) {
    this.onResize = onResize;
  }

  // onGroupTitle(groupId, side, title) gives a group a title along a side of its outline
  setOnGroupTitle(onGroupTitle: Callback<'setOnGroupTitle'>) {
    this.onGroupTitle = onGroupTitle;
  }

  // onAddCallout(x, y, side, text) adds a callout with its character centered at a point
  setOnAddCallout(onAddCallout: Callback<'setOnAddCallout'>) {
    this.onAddCallout = onAddCallout;
  }

  // onCallout(key, side, text) changes a callout; an empty text takes it away
  setOnCallout(onCallout: Callback<'setOnCallout'>) {
    this.onCallout = onCallout;
  }

  // The callouts as JSON: [{ key, x, y, scale, side, text, character, drawSize, groups }], where
  // x and y are the center of the character, counted from the group the callout is right under,
  // side is the side of it the bubble is on, and character is an SVG of drawSize pixels square.
  // groups are the groups the callout is in, as those of a card.
  setCallouts(json: string) {
    this.calloutList = JSON.parse(json);
    if (this.started) {
      this.build();
    }
  }

  // The views of the callouts, each in the frame of its group
  buildCallouts() {
    for (const data of this.calloutList) {
      const scale = (data.scale as number) > 0 ? (data.scale as number) : 1;
      const view = callout(data, this.textResolution(scale), this.iconResolution() * Math.max(1, scale), this.fonts());
      view.extraId = data.key as string;
      view.extraLabel = view.calloutText;
      view.extraSelection = view.calloutSelection;
      if (this.editable) {
        this.makeDraggable(view, data);
      } else {
        // The text only shows. A press on it goes to the bubble under it, and the right button
        // there opens View Text. Left 'passive', the text took the press for the canvas, and
        // the bubble never had it (#1427). An editable canvas leaves the text as it is: there
        // the whole callout takes the press, and the text shows the cursor to grab.
        view.calloutText.eventMode = 'none';
      }
      view.frameNode = this.frameOf(groupsOf(data));
      view.frameNode.calloutLayer.addChild(view);
    }
  }

  // onAddCard(x, y, text, color) is Add Card: a card with its center at a point, the Markdown
  // written its body. onEditCard(id, text, color) is the Edit of a card: the Markdown written is
  // the body of its item. color is the color picked in the dialog, null when it had none to
  // pick. onDeleteCard(id) is Delete Card of a link card or a plain card, which deletes its
  // item. bodyOf(id) is the body of the item of a card or a group, as Markdown, which its Edit
  // shows. colorOf(id) is the color the dialog of a card starts at, of a new card for null; null
  // for a card that takes no color. A card is named as the canvas names it: a page card by its
  // page, any other by its item.
  setOnCard(
    onAddCard: CardCallbacks[0],
    onEditCard: CardCallbacks[1],
    onDeleteCard: CardCallbacks[2],
    bodyOf: CardCallbacks[3],
    colorOf?: CardCallbacks[4],
  ) {
    this.onAddCard = onAddCard;
    this.onEditCard = onEditCard;
    this.onDeleteCard = onDeleteCard;
    this.bodyOf = bodyOf;
    this.colorOf = colorOf;
  }

  // onText(asked, done) opens the dialog of a text: the Edit of a card, a group or a callout,
  // Add Card, Add Callout, or View Text of a card or a callout on a canvas that is not editable.
  // asked is { name, id, text, side, color, mode }: id names the card of View Text and of the
  // Edit of a card, and is null for a callout, side is null for a card, which has none, color is
  // null for a dialog with no color to pick, and mode is 'edit' or 'view'. View Text gives `html`
  // too, the HTML its card shows or the text of its callout, for a page that holds no Markdown. done(side, text, color) is called on OK;
  // Cancel calls nothing. Without onText, a canvas that is not editable has no View Text.
  setOnText(onText: Callback<'setOnText'>) {
    this.onText = onText;
  }

  // onRemove(id) is Remove from Atlas of a card: the card leaves the canvas, and its item stays
  // to be placed again
  setOnRemove(onRemove: Callback<'setOnRemove'>) {
    this.onRemove = onRemove;
  }

  // The placed cards as JSON: [{ id, label, html, links, linkOnly, isDir, isLink, isPlain, tone,
  // x, y, width, height, scale, group, groups, icon, blob, iconSize, iconDrawSize, masked }],
  // where x and y are the center of the card, counted from the group it is right under, or from
  // the center of the canvas in no group. groups are the groups a card is in, the outermost
  // first: [{ id, color, title, titleSide, opens, links, icon, character, drawSize, x, y }],
  // where x and y are the place of the item of the group, counted from the group above it; group
  // is the id of the last of them. html is the whole body of the item of a card as HTML, drawn as
  // the body of a page is; a card without it shows its label. links are the links of the body,
  // in their order: [{ text, path }] for a page that a click on a page card opens, or
  // [{ text, link }] for a link that the page follows, where link is { kind, url }. linkOnly is
  // true when the body is its one link and nothing else: then a click on the text opens
  // links[0]. opens of a group is what a click on its title opens, { path } or { link }, or
  // null; links of a group are the links of the body of its item. A masked card has its label
  // hidden: its width is set, and only its blob shows, softened. The id of a link card is the
  // id of its item. width and height are its size as scaled, and a width of 0
  // leaves it to the label. icon and blob are SVGs or null, and iconDrawSize is the size of the
  // SVG, which is shown at iconSize. The core gives the color of each group, so it is the same
  // as on the tag icons. A card may also have `text`, the body of its item as Markdown, which
  // View Text shows when no bodyOf is set, as on a page that draws the canvas without the app.
  setCards(json: string) {
    this.data = JSON.parse(json);
    if (this.started) {
      this.build();
    }
  }

  // Everything on the canvas is made anew from the cards and the callouts: the frames of their
  // groups, nested as the groups are, and their views in those frames.
  build() {
    // The dragged card is destroyed with the others: a new list wins over the drag, of a
    // group too, and over a resize
    this.drag = null;
    this.stopResize();
    if (this.groupDrag) {
      this.groupDrag = null;
      this.app.stage.cursor = 'default';
    }
    // The whole tree of frames goes, with the Graphics of each view; no two share a context.
    // The textures stay: the cards made next take the same ones.
    this.root.destroy({ children: true, context: true });
    this.root = this.world.addChild(frame(null));
    this.root.interactiveChildren = this.panning === null;
    this.frames = new Map();
    for (const data of this.data) {
      const view = this.cardView(data);
      view.frameNode = this.frameOf(groupsOf(data));
      view.frameNode.cardLayer.addChild(view);
    }
    this.buildCallouts();
    this.keepSelection();
    this.drawGroups();
    this.drawNow();
  }

  // The view of a card, with what a press on it does. An editable canvas gives it its handles.
  cardView(data: CardData): CardView {
    // The icons of a card scaled up are drawn in more pixels too
    const view = card(
      data,
      this.textResolution(data.scale),
      this.iconResolution() * Math.max(1, data.scale),
      this.fonts().label,
    );
    view.position.set(data.x, data.y);
    if (data.isLink) {
      view.linkData = data;
    }
    if (this.editable) {
      this.makeDraggable(view, data);
      this.addHandles(view);
    } else {
      // The groups and the clicks find the data of a card here
      view.cardData = data;
    }
    return view;
  }

  // The handles of a card, which show while it is selected: a drag of one resizes the card
  // (#1328). A corner is a small square; an edge is a strip along it that shows nothing but its
  // cursor. Only a card has them: no callout, and no group.
  addHandles(view: CardView) {
    const handles = new PIXI.Container<Handle>();
    handles.visible = false;
    for (const way of resizeHandles()) {
      const handle = new PIXI.Graphics() as Handle;
      if (way.dx !== 0 && way.dy !== 0) {
        handle
          .rect(-HANDLE_SIZE / 2, -HANDLE_SIZE / 2, HANDLE_SIZE, HANDLE_SIZE)
          .fill(0xffffff)
          .stroke({ color: SELECTION_COLOR, width: 1 });
      }
      handle.way = way;
      handle.eventMode = 'static';
      handle.cursor = handleCursor(way);
      handle.on('pointerdown', e => {
        if (e.button !== 0) {
          return;
        }
        // The card would start a drag of its own, and the stage a pan
        e.stopPropagation();
        this.startResize(view, way, e.global);
      });
      handles.addChild(handle);
    }
    view.cardHandles = handles;
    view.addChild(handles);
  }

  // The handles lie at the corners and along the edges of the card, HANDLE_SIZE pixels on the
  // screen at any zoom and scale. While they show, the card takes a press on the half of each
  // handle that lies outside it too: a container takes no press outside its own hitArea.
  layHandles(view: CardView) {
    const handles = view.cardHandles;
    if (!handles) {
      return;
    }
    const span = handleSpan(this.zoom, view.scale.x);
    const width = view.cardWidth;
    const height = view.cardHeight;
    for (const handle of handles.children) {
      const { dx, dy } = handle.way;
      const x = (width * (1 + dx)) / 2;
      const y = (height * (1 + dy)) / 2;
      if (dx !== 0 && dy !== 0) {
        handle.position.set(x, y);
        handle.scale.set(span / HANDLE_SIZE);
      } else if (dx === 0) {
        handle.hitArea = new PIXI.Rectangle(0, y - span / 2, width, span);
      } else {
        handle.hitArea = new PIXI.Rectangle(x - span / 2, 0, span, height);
      }
    }
    const reach = handles.visible ? span / 2 : 0;
    view.hitArea = new PIXI.Rectangle(-reach, -reach, width + 2 * reach, height + 2 * reach);
  }

  // A press on a handle starts a resize. The pointer is followed on the window, not on PixiJS:
  // the card is drawn anew on each move, and the handle pressed goes with the old view.
  startResize(view: CardView, way: Way, global: PIXI.PointData) {
    this.closeMenu();
    const data = view.cardData;
    const rect = this.app.canvas.getBoundingClientRect();
    const resizing = {
      id: data.id,
      way,
      // A plain copy: `global` is reused for the next event
      from: { x: global.x, y: global.y },
      start: { x: view.x, y: view.y, width: data.width, height: data.height },
      scale: view.scale.x,
      frameNode: view.frameNode,
      shown: null,
    } as Resizing;
    const move = (e: PointerEvent) => this.moveResize(e.clientX - rect.left, e.clientY - rect.top);
    const end = () => this.endResize();
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    resizing.stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
    };
    this.resizing = resizing;
  }

  // The card follows the pointer at its new size, its body wrapped anew, and the outlines of its
  // groups follow it. The pointer moves in pixels of the screen, the card in units of the scaled
  // view; no frame is scaled.
  moveResize(px: number, py: number) {
    const resizing = this.resizing;
    if (!resizing) {
      return;
    }
    const move = { x: (px - resizing.from.x) / this.zoom, y: (py - resizing.from.y) / this.zoom };
    const least = { width: MIN_CARD_WIDTH * resizing.scale, height: MIN_CARD_HEIGHT * resizing.scale };
    resizing.shown = resized(resizing.start, resizing.way, move, least);
    const old = this.cardViews().find(v => v.cardData.id === resizing.id);
    const data = this.data.find(d => d.id === resizing.id);
    if (!old || !data) {
      return;
    }
    // A copy: the data of the list stays as the core gave it until the core gives the new size
    const view = this.cardView({ ...data, ...resizing.shown, sized: true });
    view.frameNode = old.frameNode;
    old.parent!.addChildAt(view, old.parent!.getChildIndex(old));
    old.destroy({ children: true, context: true });
    this.showSelection();
    this.drawGroups();
  }

  // The card is let go: the core saves its center on the canvas and its size, and gives the new
  // list of cards, which draws it as saved
  endResize() {
    const resizing = this.resizing;
    this.stopResize();
    if (!resizing?.shown) {
      return;
    }
    const { x, y } = onCanvas(resizing.frameNode, resizing.shown.x, resizing.shown.y);
    this.onResize?.(resizing.id, x, y, resizing.shown.width, resizing.shown.height);
  }

  stopResize() {
    this.resizing?.stop();
    this.resizing = null;
  }

  // PixiJS finds what a press lands on from the places that drawing a frame works out. Drawn at
  // once, what was just made takes a press before the ticker draws the next frame: a right
  // click on a card just drawn anew opens its menu, and not the menu of the canvas.
  drawNow() {
    this.app.render();
  }

  // Each group is a smooth closed curve around all its cards and the groups in it, one Graphics
  // for its area and one for its frame. A callout does not shape it, however deep in it: the
  // callout is drawn at its own place in the frame of its group and moves with it. A group whose
  // children are only callouts is drawn as a circle around the place of its item
  // (circleGroups), and the groups around it are drawn around that circle. A group of one child
  // is drawn around the place of its item too, as a card of no size is (loneChildGroups): around
  // its child alone, it would move as the child moves, and show the item where it is not. The outline is
  // drawn in the frame of the group: its points are counted from the
  // place of the group, so the outline moves with the group and is not drawn again for it.
  // The frame is drawn in white and colored by its tint, so a change of its
  // color needs no new geometry. Given a drag, only the groups it changes are drawn again. With `ctrl`, the
  // outline of such a group stays as it was before the drag, with the dragged cards where
  // they were, so it shows whether they are let go in it. That shape does not change, so it
  // is drawn once while Ctrl is held. They are the groups the drag can leave, even one whose
  // only child is dragged.
  // A group inside a group is drawn inside it: the outline of a group keeps a padding more
  // away from a card for each group between them, and lies behind the groups inside it.
  drawGroups(drag: DragState | null = null, ctrl = false) {
    const origins = new Map<View, Origin>(
      drag ? [...drag.origins, ...(drag.extras ?? [])].map((o): [View, Origin] => [o.view, o]) : [],
    );
    const dragged = new Set(origins.keys());
    const touched = drag ? this.groupsOfDrag(drag) : null;
    const views = [...this.cardViews(), ...this.extras()];
    const kinds = views.map(view => ({ groups: groupsOf(dataOf(view)).map(g => g.id), callout: Boolean(view.calloutData) }));
    const circles = circleGroups(kinds);
    // What shapes the outlines: each card, and the circle of each group of callouts only, which
    // lies at the origin of the frame of its group
    const shapes: Shape[] = views
      .filter((view): view is CardView => !view.calloutData)
      // A card takes its size as scaled
      .map(view => ({
        view,
        frameNode: view.frameNode,
        chain: groupsOf(dataOf(view)),
        width: view.cardData.width,
        height: view.cardData.height,
      }));
    for (const view of views.filter(view => view.calloutData)) {
      const chain = groupsOf(dataOf(view));
      const circle = chain.at(-1);
      if (circles.delete(circle?.id as string)) {
        shapes.push({
          view: null,
          frameNode: this.frames.get((circle as GroupRef).id) as Frame,
          chain,
          x: 0,
          y: 0,
          circle: true,
        });
      }
    }
    // The place of the item of each group of one child, at the origin of the frame of its group
    const lone = loneChildGroups(kinds);
    for (const view of views) {
      const chain = groupsOf(dataOf(view));
      chain.forEach((group, depth) => {
        if (lone.delete(group.id)) {
          shapes.push({
            view: null,
            frameNode: this.frames.get(group.id) as Frame,
            chain: chain.slice(0, depth + 1),
            x: 0,
            y: 0,
            width: 0,
            height: 0,
          });
        }
      });
    }
    const corners = new Map<string, Pt[]>();
    const groups = new Map<string, GroupRef>();
    for (const shape of shapes) {
      const { view, width, height, chain } = shape;
      chain.forEach((data, depth) => {
        const group = data.id;
        if (touched && !touched.has(group)) {
          return;
        }
        // Ctrl comes with a drag, and only the groups it touches are drawn for it
        const kept = ctrl;
        if (kept && drag!.ctrlShape) {
          return;
        }
        // Where the view lies in the frame of this group: its place in its own frame, moved by
        // every frame between the two
        const from = kept && dragged.has(view as View) ? (origins.get(view as View) as Origin) : (view ?? shape);
        let { x, y } = placeIn(shape.frameNode, this.frames.get(group), from.x as number, from.y as number);
        // A dragged group lies, for the outlines around it, where it was before the drag
        if (kept && drag!.node && within(shape.frameNode, drag!.node)) {
          x -= drag!.node.x - drag!.origin!.x;
          y -= drag!.node.y - drag!.origin!.y;
        }
        if (!corners.has(group)) {
          corners.set(group, []);
          groups.set(group, data);
        }
        if (shape.circle) {
          // The circle itself for its own group, and a padding more for each group around it
          const radius = CIRCLE_RADIUS + GROUP_PADDING * (chain.length - 1 - depth);
          for (let i = 0; i < CIRCLE_POINTS; i++) {
            const angle = (2 * Math.PI * i) / CIRCLE_POINTS;
            corners.get(group)!.push([x + radius * Math.cos(angle), y + radius * Math.sin(angle)]);
          }
          return;
        }
        const padding = GROUP_PADDING * (chain.length - depth);
        const left = x - width! / 2 - padding;
        const right = x + width! / 2 + padding;
        const top = y - height! / 2 - padding;
        const bottom = y + height! / 2 + padding;
        corners.get(group)!.push([left, top], [right, top], [right, bottom], [left, bottom]);
      });
    }
    if (!drag) {
      for (const node of this.frames.values()) {
        node.outline.removeChildren().forEach(c => c.destroy({ children: true, context: true }));
        node.area = null;
      }
    }
    for (const [group, points] of corners) {
      const node = this.frames.get(group) as Frame;
      let area = node.area;
      if (!area) {
        area = new PIXI.Graphics({ label: group }) as Area;
        // A press on the area drags the group. Not on its frame, which only shows the edge.
        area.eventMode = 'static';
        area.cursor = this.editable ? 'grab' : 'default';
        area.groupArea = true;
        area.frame = new PIXI.Graphics();
        // The frame shows only while a card of the group is dragged
        area.frame.visible = Boolean(drag && drag.moved);
        node.outline.addChild(area, area.frame);
        node.area = area;
      }
      const data = groups.get(group) as GroupRef;
      const color = data.color;
      // One path for the area and its frame
      const curve = new PIXI.GraphicsPath();
      const hull = convexHull(points);
      smoothClosedCurve(curve, hull);
      area.clear().path(curve).fill({ color, alpha: 0.3 });
      area.frame.clear().path(curve).stroke({ color: 0xffffff, width: 2 });
      area.frame.tint = color;
      // Not `groupColor`: a Container uses that name for the tint it passes to its children,
      // and a color written there turns the area black while it is drawn again
      area.outlineColor = color;
      // With Ctrl, what is dragged can leave each group drawn for the drag. The group dragged
      // as a whole is not drawn again: it moves with its cards.
      area.leavable = ctrl;
      const groupTitle = data.title;
      const groupTitleSide = data.titleSide;
      // A callout that cards are under stands along the outline in place of a title
      if (groupTitle && data.character) {
        area.calloutView ??= node.outline.addChild(this.groupCallout(data));
        area.calloutView.position.set(...besideOutline(hull, groupTitleSide));
        continue;
      }
      // One Text a character, made once; a drag only lays them again along the new outline
      if (groupTitle && !area.titleChars) {
        area.titleChars = new PIXI.Container<TitleChar>() as TitleChars;
        // The title opens the link that the first block of the body is, and only then
        area.titleChars.eventMode = data.opens ? 'static' : 'none';
        area.titleChars.cursor = data.opens ? 'pointer' : 'default';
        area.titleChars.titleLink = data.opens ?? null;
        area.titleChars.alpha = TITLE_ALPHA;
        const style = new PIXI.TextStyle({
          fontFamily: this.fonts().title,
          fontSize: 20,
          fontWeight: 'bold',
          fill: 0x333333,
          // The same white edge as the labels of the cards
          stroke: { color: 0xffffff, width: TITLE_STROKE, join: 'round' as const },
          padding: 2,
        });
        // Where the outline crosses the characters in the box of a Text, as a share of its
        // height: TITLE_INSET of their height from the side toward the area. The canvas draws
        // them half the white edge down from the top of the box.
        const metrics = PIXI.CanvasTextMetrics.measureText(groupTitle, style);
        const { ascent, descent } = metrics.fontProperties;
        const line = (share: number) => (TITLE_STROKE / 2 + (ascent + descent) * share) / metrics.height;
        area.titleChars.standing = line(1 - TITLE_INSET);
        area.titleChars.hanging = line(TITLE_INSET);
        // How far each character moves the next one on, from the widths of the title up to it.
        // Not the width of the character alone: that holds the white edge at both its sides.
        const chars = Array.from(groupTitle);
        if (data.icon) {
          // The icon of the page stands before the title, as one more character
          const size = metrics.height;
          const icon = iconSprite(data.icon, size, size, this.iconResolution(), 0, 0, 1) as TitleChar;
          icon.advance = size;
          area.titleChars.addChild(icon);
        }
        let before = 0;
        chars.forEach((char, i) => {
          const upTo = PIXI.CanvasTextMetrics.measureText(chars.slice(0, i + 1).join(''), style).width;
          const text = new PIXI.Text({ text: char, resolution: this.textResolution(), style }) as TitleChar;
          // A press on a character of a title that opens a link is a press on the title
          text.eventMode = data.opens ? 'static' : 'none';
          text.advance = upTo - before;
          before = upTo;
          area.titleChars!.addChild(text);
        });
        node.outline.addChild(area.titleChars);
      }
      if (area.titleChars) {
        layTitle(area.titleChars, closedCurvePoints(hull), groupTitleSide);
      }
    }
  }

  // The character of a callout that cards are under, with its text in a bubble. It is drawn as a
  // callout is, and only shows: it is moved and edited as its group.
  groupCallout(data: GroupRef): CalloutView {
    const view = callout(
      {
        key: data.id,
        x: 0,
        y: 0,
        scale: 1,
        side: data.titleSide,
        text: data.title,
        character: data.character,
        drawSize: data.drawSize,
      },
      this.textResolution(),
      this.iconResolution(),
      this.fonts(),
    );
    view.eventMode = 'none';
    return view;
  }

  // The frame of a group shows while a card of it is dragged, so it is clear where the group
  // ends; at rest, and for the other groups, only the areas show. No drag hides every frame.
  showFrames(drag: DragState | null) {
    const dragged = drag ? this.groupsOfDrag(drag, true) : new Set();
    for (const area of this.areas()) {
      area.frame.visible = dragged.has(area.label);
    }
  }

  // While cards are dragged with Ctrl, the frame of a group they can leave takes the color of
  // a held group as long as the pointer is in its area, and its own color once they would
  // leave it. The area keeps its color. The groups they would leave are kept in the drag for
  // the drop. A pointer in the area of another group takes the cards out of their own, as
  // they join that group.
  showHeldGroups(drag: DragState, e: PointerAt) {
    drag.outside = new Set();
    for (const area of this.areas()) {
      if (!area.leavable) {
        continue;
      }
      // The drawn curve itself, not the hull it is made from: the curve swells out past the
      // edges of the hull
      const holding = !drag.join && area.containsPoint(area.toLocal(e.global));
      area.frame.tint = holding ? GROUP_HOLD_COLOR : area.outlineColor;
      if (!holding) {
        drag.outside.add(area.label);
      }
    }
  }

  // While cards are dragged with Ctrl, the area of another group under the pointer is the
  // group they would join: its frame shows, in the color of a sibling. Without `e`, no
  // group is to be joined. The topmost area wins, as it is drawn over the others: of groups
  // one inside the other, the innermost.
  showJoinGroup(drag: DragState, e: PointerAt | null) {
    const join = e ? this.joinAreaAt(drag, e) : null;
    if (drag.join && drag.join !== join && !drag.join.destroyed) {
      drag.join.frame.visible = false;
      drag.join.frame.tint = drag.join.outlineColor;
    }
    if (join) {
      join.frame.visible = true;
      join.frame.tint = SIBLING_COLOR;
    }
    drag.join = join;
  }

  // The area of a group other than the dragged cards' own under the pointer, or null
  joinAreaAt(drag: DragState, e: PointerAt): Area | null {
    // Not a group the dragged views are in already, however deep. A dragged group joins
    // neither a group it is in nor one inside it.
    const views = [...drag.origins, ...(drag.extras ?? [])].map(o => o.view);
    const own = new Set(views.flatMap(v => groupsOf(dataOf(v)).map(g => g.id)));
    chainOf(drag.node ?? null).forEach(id => own.add(id));
    const inside = (area: Area) => drag.node && within(this.frames.get(area.label), drag.node);
    const areas = this.areas().filter(c => !own.has(c.label) && !inside(c));
    for (let i = areas.length - 1; i >= 0; i--) {
      if (areas[i].containsPoint(areas[i].toLocal(e.global))) {
        return areas[i];
      }
    }
    return null;
  }

  // A drag moves the selected cards and callouts, each in the frame of its group, and places
  // them where they are let go. A click on the label of a card or a link card opens its page, in a new tab with Ctrl. A
  // click with Ctrl elsewhere adds it to the selection or takes it out. Only the cards take
  // part in the groups, the link cards too.
  makeDraggable(view: View, data: CardData | CalloutData) {
    // A callout has an id of its own; a card is selected by the id of its data
    const id = view.extraId ?? (data as CardData).id;
    if (view.extraId === undefined) {
      view.cardData = data as CardData;
    }
    view.eventMode = 'static';
    view.cursor = 'grab';
    view.on('pointerdown', e => {
      // The right button is the hand tool; only the left button drags
      if (e.button !== 0) {
        return;
      }
      const ctrl = e.ctrlKey || e.metaKey;
      const wasSelected = this.selected.has(id);
      if (ctrl) {
        // Taken out only on release: a drag that starts here moves it with the others
        this.selected.add(id);
      } else if (!wasSelected) {
        this.selected = new Set([id]);
      }
      this.showSelection();
      const views = this.cardViews().filter(v => this.selected.has(v.cardData.id));
      const extras = this.extras().filter(v => this.selected.has(v.extraId));
      this.drag = {
        view,
        // Plain copies: `global` is reused for the next event
        start: { x: e.global.x, y: e.global.y },
        // The cards, which the groups follow, apart from the callouts
        origins: views.map(v => ({ view: v, x: v.x, y: v.y })),
        extras: extras.map(v => ({ view: v, x: v.x, y: v.y })),
        moved: false,
        ctrl,
        wasSelected,
        onLabel: Boolean(view.cardLabel) && e.target === view.cardLabel,
      };
      // On top of the others of their frame while they move
      for (const v of [...views, ...extras]) {
        v.parent!.addChild(v);
      }
    });
    view.on('globalpointermove', e => {
      const drag = this.drag;
      if (!drag || drag.view !== view) {
        return;
      }
      const dx = e.global.x - drag.start.x;
      const dy = e.global.y - drag.start.y;
      if (!drag.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) {
        return;
      }
      if (!drag.moved) {
        this.showFrames(drag);
      }
      drag.moved = true;
      view.cursor = 'grabbing';
      // The pointer moves in pixels of the screen, the cards in units of the scaled view. No
      // frame is scaled or turned, so a card moves as far in its frame as on the canvas.
      for (const o of [...drag.origins, ...drag.extras]) {
        o.view.position.set(o.x + dx / this.zoom, o.y + dy / this.zoom);
      }
      // A plain copy: `global` is reused for the next event
      drag.pointer = new PIXI.Point(e.global.x, e.global.y);
      this.showDrag(drag, e);
    });
    const end = (e: PIXI.FederatedPointerEvent) => {
      const drag = this.drag;
      if (!drag || drag.view !== view) {
        return;
      }
      this.drag = null;
      view.cursor = 'grab';
      if (drag.moved) {
        this.showFrames(null);
        const mode = dropMode(e);
        const ctrl = mode === 'sibling';
        const target = mode ? this.groupTargetAt(drag, e) : null;
        const join = ctrl && !target ? this.joinAreaAt(drag, e) : null;
        this.showDropTargets(drag, null);
        // The cards have moved with the pointer: they lie where they show. A position is the
        // center of a card, as the pivot is there, and the center of the character of a
        // callout. The core takes the place on the canvas, not the one in the frame: it counts
        // the place from the item the card is under, or will be. Read before telling any: a
        // change gives a new list, which destroys these views.
        const pieces = [...drag.origins, ...drag.extras].map(o => {
          const v = o.view;
          const data = dataOf(v);
          const group = groupsOf(data).at(-1)?.id ?? null;
          return { id: v.extraId ?? (data as CardData).id, ...onCanvas(v.frameNode, v.x, v.y), group };
        });
        this.drop(
          dropAction({
            mode,
            target: target?.cardData.id ?? null,
            join: join?.label ?? null,
            outside: drag.outside,
            pieces,
          }),
          pieces,
        );
      } else if (drag.onLabel && textLink(data as CardData)) {
        // The text of a card whose body is one link: Ctrl opens it in a new tab and leaves the
        // selection as it was before the press
        if (drag.ctrl && !drag.wasSelected) {
          this.selected.delete(id);
          this.showSelection();
        }
        this.openLink(textLink(data as CardData) as BodyLink, drag.ctrl, e.shiftKey);
      } else if (drag.ctrl && drag.wasSelected) {
        this.selected.delete(id);
        this.showSelection();
      } else if ((view.calloutData || (view as CardView).linkData) && !drag.ctrl) {
        // A double click on a callout, a link card or a plain card opens its Edit. The text of a
        // card whose body is one link opens the link instead.
        const last = this.lastExtraClick;
        if (last && last.id === id && e.timeStamp - last.time < DOUBLE_CLICK_TIME) {
          this.lastExtraClick = null;
          if ((view as CardView).linkData) {
            this.openCardDialog({ id: (data as CardData).id });
          } else {
            this.openCalloutDialog(data);
          }
        } else {
          this.lastExtraClick = { id, time: e.timeStamp };
        }
      }
    };
    view.on('pointerup', end);
    view.on('pointerupoutside', end);
  }

  // The card under the pointer that the dragged cards would join, only while Ctrl is held.
  // The topmost one, as it is drawn over the others.
  groupTargetAt(drag: DragState, e: PointerAt): CardView | null {
    if (!(e.ctrlKey || e.metaKey)) {
      return null;
    }
    const dragged = new Set(drag.origins.map(o => o.view));
    // The cards of a dragged group move with it
    const moving = (v: CardView) => dragged.has(v) || (drag.node && within(v, drag.node));
    const cards = this.cardViews();
    for (let i = cards.length - 1; i >= 0; i--) {
      const v = cards[i];
      const p = v.toLocal(e.global);
      if (!moving(v) && v.hitArea!.contains(p.x, p.y)) {
        return v;
      }
    }
    return null;
  }

  // The card that would take the drop shows its frame in the color of what the drop would do
  showGroupTarget(drag: DragState, target: CardView | null, color = SIBLING_COLOR) {
    if (drag.target && drag.target !== target && !drag.target.destroyed) {
      drag.target.cardFrame.visible = false;
    }
    if (target) {
      target.cardFrame.visible = true;
      target.cardFrame.tint = color;
    }
    drag.target = target;
  }

  // Whole pixels keep the lines sharp
  center() {
    this.world.scale.set(this.zoom);
    this.world.position.set(
      Math.round(this.app.screen.width / 2 + this.pan.x),
      Math.round(this.app.screen.height / 2 + this.pan.y),
    );
    // The grid stays where it is and only its pattern moves, so it covers the canvas wherever
    // the view is, and as large as the host has become
    const resolution = this.app.renderer.resolution;
    this.grid.setSize(this.app.screen.width, this.app.screen.height);
    this.grid.tilePosition.set(gridOffset(this.world.x, resolution), gridOffset(this.world.y, resolution));
  }

  destroy() {
    this.destroyed = true;
    this.closeMenu();
    clearTimeout(this.sharpenTimer);
    clearTimeout(this.scaleTimer);
    this.stopResize();
    this.resizeObserver?.disconnect();
    if (this.dropKeys) {
      window.removeEventListener('keydown', this.dropKeys);
      window.removeEventListener('keyup', this.dropKeys);
    }
    if (this.root) {
      // The texture of the grid is made here and shared with nothing: the end of the stage
      // would leave it, as it leaves the textures that others may still draw
      this.grid.destroy({ texture: true, textureSource: true });
      this.app.destroy({ removeView: true }, { children: true });
    }
  }
};

// The handles of a selected card: one at each corner and one along each edge, by the side they
// grab, as `resized` takes them. The corners come last, so they lie over the ends of the edges.
function resizeHandles(): Way[] {
  return [
    { dx: 0, dy: -1 },
    { dx: 1, dy: 0 },
    { dx: 0, dy: 1 },
    { dx: -1, dy: 0 },
    { dx: -1, dy: -1 },
    { dx: 1, dy: -1 },
    { dx: 1, dy: 1 },
    { dx: -1, dy: 1 },
  ];
}

// The cursor of a handle, which points the way it resizes
function handleCursor({ dx, dy }: Way): string {
  if (dx === 0) {
    return 'ns-resize';
  }
  if (dy === 0) {
    return 'ew-resize';
  }
  return dx === dy ? 'nwse-resize' : 'nesw-resize';
}

// How large a handle is in the card, drawn at its scale in a view at `zoom`, so that it is
// HANDLE_SIZE pixels on the screen
function handleSpan(zoom: number, scale: number): number {
  return HANDLE_SIZE / (zoom * scale);
}

// The place and the size of a card resized by a handle: `start` is its center and its size in
// its frame before the drag, `handle` the side it is grabbed by, -1 for the left or the top, 1
// for the right or the bottom and 0 for neither, and `move` how far the pointer has moved in the
// frame. The side opposite the handle stays where it was, so the center moves half as far. The
// card is no smaller than `least`, whose side stays too.
function resized(
  start: Box,
  handle: Way,
  move: { x: number; y: number },
  least: { width: number; height: number },
): Box {
  const width = Math.max(least.width, start.width + handle.dx * move.x);
  const height = Math.max(least.height, start.height + handle.dy * move.y);
  return {
    x: start.x + (handle.dx * (width - start.width)) / 2,
    y: start.y + (handle.dy * (height - start.height)) / 2,
    width,
    height,
  };
}

// What a drop does by the keys held: with Ctrl (Command on a Mac) the dragged cards become
// siblings of what they are let go on, with Shift too they become children of it, and without
// Ctrl nothing but their place changes
function dropMode(e: DropKeys): DropMode {
  if (!(e.ctrlKey || e.metaKey)) {
    return null;
  }
  return e.shiftKey ? 'child' : 'sibling';
}

// The names of the items of the menu of a card, in their order. Edit writes the body of its
// item; Remove from Atlas only takes the card off the canvas. Delete Card, which deletes the
// item, is for a link card or a plain card: the card of a page goes back among the pages. A
// canvas that is not editable only shows the body, with View Text.
function cardMenu(data: CardData, editable: boolean): string[] {
  if (!editable) {
    return ['View Text'];
  }
  const remove = data.isLink ? ['Delete Card'] : [];
  return ['Edit', 'Remove from Atlas', ...remove];
}

// The names of the items of the menu of the canvas, where nothing is
function canvasMenu(): string[] {
  return ['Add Card', 'Add Callout'];
}

// What the shell is asked to show in the dialog of a text: its name, the card it is of (View
// Text names it), its text, the side and the color to start at, and its mode. The side is the
// top unless it is one of TITLE_SIDES; a dialog that is not `sided`, or is to `view` only, has
// none. The color is the one given; a dialog given none, or to `view` only, has none to pick.
function textAsked({
  name,
  id,
  text,
  side,
  sided,
  color,
  view = false,
}: {
  name: string;
  id?: string | null;
  text?: string | null;
  side?: string | null;
  sided?: boolean;
  color?: string | null;
  view?: boolean;
}): AtlasTextAsked {
  const known = TITLE_SIDES.some(([s]) => s === side);
  return {
    name,
    id: id ?? null,
    text: text ?? '',
    side: sided && !view ? (known ? (side as string) : 'top') : null,
    color: view ? null : (color ?? null),
    mode: view ? 'view' : 'edit',
  };
}

// What View Text asks of the page for a card: its body to read only, and the HTML the card shows.
// The body is `body`, what the page holds for the card, or else the `text` of the card as
// setCards gave it. A page that holds no Markdown, as a static site, has neither, and opens the
// Preview from `html` alone.
function viewAsked(data: CardData, body: string | undefined): AtlasTextAsked {
  const asked = textAsked({ name: 'View Text', id: data.id, text: body ?? data.text, view: true });
  return { ...asked, html: cardHtml(data) };
}

// What View Text asks of the page for a callout: its text to read only, and the HTML of it. A
// callout is no card, so it names none. Its bubble draws the text as it is, not as Markdown, so
// the HTML is that text as one paragraph, with its line breaks: a static site, which opens the
// Preview from `html` alone, shows what the bubble shows.
function calloutViewAsked(data: CalloutData): AtlasTextAsked {
  const asked = textAsked({ name: 'View Text', text: data.text, view: true });
  return { ...asked, html: calloutHtml(asked.text) };
}

// The HTML of the text of a callout: one paragraph, its line breaks kept
function calloutHtml(text: string): string {
  return `<p>${escapeHtml(text).replace(/\n/g, '<br>')}</p>`;
}

// The groups that what a drag moves can be taken out of with Ctrl: every group a dragged card
// or callout is in, however deep, and every group around a dragged group. `dragged` holds the
// ids of the groups of each dragged card or callout, the outermost first, and `around` the ids
// of the groups around a dragged group. Not only those that something else stays in: the item
// of a group stays when the last of its children leaves it (ADR 053).
function heldGroups({ dragged = [], around = [] }: { dragged?: string[][]; around?: string[] }): Set<string> {
  return new Set([...dragged.flat(), ...around]);
}

// The groups drawn as a circle: those whose children are only callouts. A callout does not
// shape the outline of a group, so such a group has nothing else to be drawn around. Each view
// is { groups, callout }: `groups` the ids of the groups of a card or a callout, the outermost
// first. A group with a card under it, or a group under it, is drawn around them instead.
function circleGroups(views: GroupKinds[]): Set<string> {
  const circles = new Set<string | undefined>(views.filter(view => view.callout).map(view => view.groups.at(-1)));
  for (const view of views) {
    // A card leaves no group of its own a circle, and a callout none above its own group
    const shaping = view.callout ? view.groups.slice(0, -1) : view.groups;
    shaping.forEach(id => circles.delete(id));
  }
  circles.delete(undefined);
  return circles as Set<string>;
}

// The groups of one child, which take the place of their item into their blob, from the same
// views as circleGroups. A child is a card right in the group or a group right in it; a
// callout does not shape a blob, so it is none. A group of callouts only has no child: it is
// drawn as a circle around that place already. A blob of two children or more is drawn around
// them alone (ADR 053).
function loneChildGroups(views: GroupKinds[]): Set<string> {
  const children = new Map();
  for (const view of views) {
    view.groups.forEach((group, depth) => {
      // The child of each group the view is in: the group the view is in right under it, or
      // else the view itself, unless it is a callout
      const child = depth + 1 < view.groups.length ? view.groups[depth + 1] : view;
      if (child === view && view.callout) {
        return;
      }
      children.set(group, (children.get(group) ?? new Set()).add(child));
    });
  }
  return new Set([...children].filter(([, of]) => of.size === 1).map(([group]) => group));
}

// What a drop does, from the mode of its keys (dropMode), the id of the card under the
// pointer, the id of the group whose area is under it, the ids of the groups the drag is
// outside of, and the pieces let go, each { id, group }: `group` is the id of the group it
// is right in, or null. With Ctrl, a card under the pointer takes them as its siblings
// ('group'), and else the area of another group takes them under its item ('move'). With
// Shift and Ctrl, the card takes them under it ('move'). Else each is placed, and with Ctrl
// alone a piece let go outside its group leaves it ('place', with the pieces in `leave`).
function dropAction({
  mode,
  target = null,
  join = null,
  outside = null,
  pieces,
}: {
  mode: DropMode;
  target?: string | null;
  join?: string | null;
  outside?: Set<string> | null;
  pieces: Piece[];
}): DropActionResult {
  if (target && mode === 'sibling') {
    return { kind: 'group', target };
  }
  if (target || join) {
    return { kind: 'move', parent: (target ?? join) as string };
  }
  const leaves = (piece: Piece) => mode === 'sibling' && Boolean(outside?.has(piece.group as string));
  return { kind: 'place', place: pieces.filter(piece => !leaves(piece)), leave: pieces.filter(leaves) };
}

// The groups a card is in, the outermost first
function groupsOf(data: CardData | CalloutData | null | undefined): readonly GroupRef[] {
  return data?.groups ?? [];
}

// A frame: a Container that what lies in it is placed from. `outer` is the frame it lies in,
// null for the frame of the canvas. Its layers keep what is in it in order: the outline of its
// group lies behind the frames of the groups inside it, those behind its cards, and its
// callouts above them.
function frame(outer: Frame | null): Frame {
  const node = new PIXI.Container() as Frame;
  node.outer = outer;
  node.outline = new PIXI.Container();
  node.inner = new PIXI.Container<Frame>();
  node.cardLayer = new PIXI.Container<CardView>();
  node.calloutLayer = new PIXI.Container<CalloutView>();
  node.addChild(node.outline, node.inner, node.cardLayer, node.calloutLayer);
  // The outline of its group, once it is drawn
  node.area = null;
  return node;
}

// A frame and every frame in it, itself first: the order their outlines are drawn in
function framesIn(node: Frame, out: Frame[] = []): Frame[] {
  out.push(node);
  for (const inner of node.inner.children) {
    framesIn(inner, out);
  }
  return out;
}

// A point of the frame `from` as the frame `to` around it counts it: moved by the place of every
// frame from the one up to the other. No frame is scaled or turned, so the places only add up.
function placeIn(
  from: Frame | null,
  to: Frame | null | undefined,
  x: number,
  y: number,
): { x: number; y: number } {
  for (let node = from; node && node !== to; node = node.outer) {
    x += node.x;
    y += node.y;
  }
  return { x, y };
}

// A point of a frame as the canvas counts it, from its center
function onCanvas(from: Frame | null, x: number, y: number): { x: number; y: number } {
  return placeIn(from, null, x, y);
}

// The ids of the groups a frame is in, itself included; none for the frame of the canvas
function chainOf(node: Frame | null): string[] {
  const ids: string[] = [];
  for (let n = node; n && n.outer; n = n.outer) {
    ids.push(n.groupId as string);
  }
  return ids;
}

// The data of the view of a card or of a callout
function dataOf(view: View): CardData | CalloutData {
  return (view.cardData ?? view.calloutData) as CardData | CalloutData;
}

// What a press on the title of a group opens, from a character of the title; none for a title
// that opens nothing
function titleLinkOf(target: Hit | null): BodyLink | null {
  for (let node = target; node; node = node.parent) {
    if (node.titleLink !== undefined) {
      return node.titleLink;
    }
  }
  return null;
}

// The items of a menu that open the links of a body, as [name, link]: one for each link, also
// for one link alone
function linkMenu(links: readonly BodyLink[] | undefined): [string, BodyLink][] {
  return (links ?? []).map(link => [`Open ${link.text}`, link]);
}

// The link a click on the text of a card opens: only when its body is that one link and nothing
// else (#1306). None for a card whose label is hidden, and for a link to a page that is not
// there, which the core leaves out of the links.
function textLink(data: CardData | undefined): BodyLink | null {
  if (!data?.linkOnly || data.masked || data.links?.length !== 1) {
    return null;
  }
  return data.links[0];
}

// The HTML a card shows: the body of its item as the core drew it, or else its label as text
function cardHtml(data: CardData): string {
  return data.html ?? escapeHtml(data.label ?? '');
}

function escapeHtml(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

// Cuts the text of a Text short with an ellipsis until it is no wider than `width`
function shorten(text: PIXI.Text, width: number): void {
  if (text.width <= width) {
    return;
  }
  const chars = Array.from(text.text);
  while (chars.length > 0 && text.width > width) {
    chars.pop();
    text.text = `${chars.join('')}…`;
  }
}

// The card a press landed on, from the label or the frame inside it
function cardOf(target: Hit | null): CardView | null {
  for (let node = target; node; node = node.parent as Hit | null) {
    if (node.cardData) {
      return node as CardView;
    }
  }
  return null;
}

// The callout a press landed on, from any part of it
function extraOf(target: Hit | null): CalloutView | null {
  for (let node = target; node; node = node.parent as Hit | null) {
    if (node.extraId !== undefined) {
      return node as CalloutView;
    }
  }
  return null;
}

// Whether a display object lies inside a container
function within(target: PIXI.Container | null | undefined, container: PIXI.Container): boolean {
  for (let node = target; node; node = node.parent) {
    if (node === container) {
      return true;
    }
  }
  return false;
}

function uiFont(): string {
  return getComputedStyle(document.body).fontFamily;
}

function uiText(text: string, fontSize = UI_FONT_SIZE): PIXI.Text {
  return new PIXI.Text({ text, style: { fontFamily: uiFont(), fontSize, fill: 0x222222 } });
}

// The colors of the labels: a link out of the folder in blue, as it always was, and a link to
// a page that is not there in gray
const LABEL_COLORS: Record<string, number> = { link: LINK_LABEL_COLOR, missing: 0x888888 };

// How the body of a card is aligned: its paragraphs and its headings at the left, or, for a body
// that is one link alone, as of most page cards, centered (#1339)
function cardAlign(data: CardData): 'center' | 'left' {
  return data.linkOnly ? 'center' : 'left';
}

// The text of a card: the body of its item, laid out from its HTML as blocks of Text, wrapped
// to the width of the card (mdText). The text takes the color of the tone of the card. A link in
// it takes the color of a link; a body that is only the link of a page card or a link card keeps
// the color of its tone, as its label always had.
function cardText(data: CardData, resolution: number, fontFamily: string): BodyView {
  const color = LABEL_COLORS[data.tone as string] ?? 0x222222;
  const root = new DOMParser().parseFromString(cardHtml(data), 'text/html').body;
  return mdText(mdBlocks(root), {
    width: cardWrap(data),
    fontFamily,
    fontSize: CARD_FONT_SIZE,
    align: cardAlign(data),
    fill: color,
    linkFill: data.linkOnly && data.tone !== 'plain' ? color : LINK_LABEL_COLOR,
    fadedFill: CARD_STRUCK_COLOR,
    edge: CARD_TEXT_EDGE,
    resolution,
  });
}

// A group title stands on the outline, one character after another, each turned with the
// curve where it stands: the line crosses its characters a third of the way up, so they reach
// a little into the area. It is centered on the middle of the side it names. It runs clockwise on the screen, so it reads left to right along the
// top, downward on the right and upward on the left, its foot toward the outline. Along the
// bottom it runs the other way, so it is not upside down; there it hangs from the line by its
// head, as standing on it would put it inside the group.
function layTitle(title: TitleChars, outline: Pt[], side: string | undefined): void {
  const chars = title.children;
  if (outline.length < 2) {
    return;
  }
  // Clockwise on the screen, where y grows downward, has a positive signed area
  let area = 0;
  outline.forEach(([x, y], i) => {
    const [nx, ny] = outline[(i + 1) % outline.length];
    area += x * ny - nx * y;
  });
  const bottom = side === 'bottom';
  const path = (area > 0) !== bottom ? outline : [...outline].reverse();
  const lengths = [0];
  for (let i = 1; i <= path.length; i++) {
    const [ax, ay] = path[i - 1];
    const [bx, by] = path[i % path.length];
    lengths.push(lengths[i - 1] + Math.hypot(bx - ax, by - ay));
  }
  const total = lengths[path.length];
  // The point of the outline at a distance along it, from its first point
  const at = (distance: number): Pt => {
    const d = ((distance % total) + total) % total;
    let i = 1;
    while (lengths[i] < d) {
      i++;
    }
    const t = (d - lengths[i - 1]) / (lengths[i] - lengths[i - 1] || 1);
    const [ax, ay] = path[i - 1];
    const [bx, by] = path[i % path.length];
    return [ax + (bx - ax) * t, ay + (by - ay) * t];
  };
  // The middle of the side: where a line from the middle of the outline toward that side
  // crosses it. Not the farthest point, which on a flat side may lie at one of its ends.
  const xs = path.map(([x]) => x);
  const ys = path.map(([, y]) => y);
  const midX = (Math.min(...xs) + Math.max(...xs)) / 2;
  const midY = (Math.min(...ys) + Math.max(...ys)) / 2;
  const across =
    side === 'left' || side === 'right' ? ([, y]: Pt) => Math.abs(y - midY) : ([x]: Pt) => Math.abs(x - midX);
  const outward =
    (
      {
        top: ([, y]: Pt) => y < midY,
        bottom: ([, y]: Pt) => y > midY,
        left: ([x]: Pt) => x < midX,
        right: ([x]: Pt) => x > midX,
      } as Record<string, (p: Pt) => boolean>
    )[side as string] ?? (([, y]: Pt) => y < midY);
  let middle = -1;
  path.forEach((p, i) => {
    if (outward(p) && (middle < 0 || across(p) < across(path[middle]))) {
      middle = i;
    }
  });
  if (middle < 0) {
    middle = 0;
  }
  const width = chars.reduce((sum, c) => sum + c.advance, 0);
  let distance = lengths[middle] - width / 2;
  for (const char of chars) {
    const step = char.advance;
    // The direction over the width of the character, so it does not follow every small bend
    const [ax, ay] = at(distance);
    const [bx, by] = at(distance + step);
    const [cx, cy] = at(distance + step / 2);
    char.anchor.set(0.5, bottom ? title.hanging : title.standing);
    char.rotation = Math.atan2(by - ay, bx - ax);
    char.position.set(cx, cy);
    distance += step;
  }
}

// Where the character of a callout stands beside an outline: just outside the middle of the
// side its bubble is on, so the bubble faces away from the group
function besideOutline(hull: Pt[], side: string | undefined): Pt {
  const xs = hull.map(([x]) => x);
  const ys = hull.map(([, y]) => y);
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const midX = (left + right) / 2;
  const midY = (top + bottom) / 2;
  const away = CALLOUT_SIZE / 2;
  return (
    (
      {
        bottom: [midX, bottom + away],
        left: [left - away, midY],
        right: [right + away, midY],
      } as Record<string, Pt>
    )[side as string] ?? [midX, top - away]
  );
}

// Points along the closed curve of smoothClosedCurve, close enough to stand for it
function closedCurvePoints(points: Pt[]): Pt[] {
  const out: Pt[] = [];
  for (const [p1, c1, c2, p2] of curveSegments(points)) {
    for (let k = 0; k < CURVE_SAMPLES; k++) {
      const t = k / CURVE_SAMPLES;
      const u = 1 - t;
      const a = u * u * u;
      const b = 3 * u * u * t;
      const c = 3 * u * t * t;
      const d = t * t * t;
      out.push([
        a * p1[0] + b * c1[0] + c * c2[0] + d * p2[0],
        a * p1[1] + b * c1[1] + c * c2[1] + d * p2[1],
      ]);
    }
  }
  return out;
}

// The smallest convex polygon around the points, in order around it (Andrew's monotone chain)
function convexHull(points: Pt[]): Pt[] {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const turn = (o: Pt, a: Pt, b: Pt) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (list: Pt[]) => {
    const out: Pt[] = [];
    for (const p of list) {
      while (out.length >= 2 && turn(out[out.length - 2], out[out.length - 1], p) <= 0) {
        out.pop();
      }
      out.push(p);
    }
    out.pop();
    return out;
  };
  return [...half(sorted), ...half([...sorted].reverse())];
}

// A closed curve through every point, drawn on a Graphics or a GraphicsPath, as Bézier curves of a Catmull-Rom spline. It passes
// through the corners of the hull, so it never cuts into a card as a curve between them could.
function smoothClosedCurve(g: PIXI.Graphics | PIXI.GraphicsPath, points: Pt[]): void {
  g.moveTo(points[0][0], points[0][1]);
  for (const [, c1, c2, p2] of curveSegments(points)) {
    g.bezierCurveTo(c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]);
  }
  g.closePath();
}

// The Bézier curves of the closed Catmull-Rom spline through the points: [start, control,
// control, end] each
function curveSegments(points: Pt[]): [Pt, Pt, Pt, Pt][] {
  const n = points.length;
  const at = (i: number) => points[(i + n) % n];
  const segments: [Pt, Pt, Pt, Pt][] = [];
  for (let i = 0; i < n; i++) {
    const [p0, p1, p2, p3] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    segments.push([
      p1,
      [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6],
      [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6],
      p2,
    ]);
  }
  return segments;
}

// The icon of a card, from its SVG. The browser draws the SVG, as its hatching is a <pattern>,
// which a Graphics cannot read. The texture comes later; the card shows without it until then.
function iconSprite(
  svg: string,
  width: number,
  height: number,
  resolution: number,
  x: number,
  y: number,
  alpha: number,
): PIXI.Sprite {
  const sprite = new PIXI.Sprite();
  sprite.anchor.set(0.5);
  sprite.position.set(x, y);
  sprite.alpha = alpha;
  // The card handles the press
  sprite.eventMode = 'none';
  PIXI.Assets.load({
    src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`,
    parser: 'svg',
    data: { resolution },
  })
    .then(texture => {
      if (!sprite.destroyed) {
        sprite.texture = texture;
        sprite.setSize(width, height);
      }
    })
    .catch(e => console.warn('atlas: cannot draw a tag icon', e));
  return sprite;
}

// A callout: its character centered at its point, and a speech bubble on one side of it with
// the tail toward the character. The character faces the other way when its bubble is on the
// left or below it.
function callout(data: CalloutData, resolution: number, iconResolution: number, fonts: Fonts): CalloutView {
  const { x, y, side, text, character, drawSize } = data;
  const view = new PIXI.Container() as CalloutView;
  view.position.set(x, y);
  view.calloutData = data;
  view.scale.set((data.scale as number) > 0 ? (data.scale as number) : 1);
  // A holder is flipped, not the sprite: the sprite sets its own scale once its texture comes
  const holder = new PIXI.Container();
  holder.scale.x = side === 'left' || side === 'bottom' ? -1 : 1;
  holder.addChild(
    iconSprite(character as string, CALLOUT_SIZE, CALLOUT_SIZE, (iconResolution * CALLOUT_SIZE) / (drawSize as number), 0, 0, 1),
  );
  // The face takes the press, not the margin of its SVG. On the holder, not the callout: a
  // hit area on the callout would keep the bubble from taking a press.
  holder.eventMode = 'static';
  holder.hitArea = new PIXI.Circle(0, 0, CALLOUT_REACH);
  const label = new PIXI.Text({
    text,
    resolution,
    style: {
      fontFamily: fonts.title,
      fontSize: CALLOUT_FONT_SIZE,
      fill: 0x333333,
      wordWrap: true,
      wordWrapWidth: BUBBLE_TEXT_WIDTH,
      breakWords: true,
    },
  });
  label.anchor.set(0.5);
  const w = label.width + 2 * BUBBLE_PADDING;
  const h = label.height + 2 * BUBBLE_PADDING;
  // The center of the bubble, from the center of the character
  const away = CALLOUT_REACH + BUBBLE_GAP + BUBBLE_TAIL;
  const [bx, by] =
    (
      {
        top: [0, -(away + h / 2)],
        bottom: [0, away + h / 2],
        left: [-(away + w / 2), 0],
        right: [away + w / 2, 0],
      } as Record<string, Pt>
    )[side as string] ?? [0, -(away + h / 2)];
  const bubble = new PIXI.Graphics();
  sharpCornerCurve(bubble, wobble(bubbleOutline(w, h, side), hashText(data.key as string)));
  bubble.fill(0xffffff).stroke({ color: 0x333333, width: 1.5 });
  bubble.position.set(bx, by);
  label.position.set(bx, by);
  // The bubble takes the press too
  bubble.eventMode = 'static';
  // A ring around the face and the bubble, as around a selected card
  const left = Math.min(-CALLOUT_SIZE / 2, bx - w / 2) - 4;
  const top = Math.min(-CALLOUT_SIZE / 2, by - h / 2) - 4;
  const right = Math.max(CALLOUT_SIZE / 2, bx + w / 2) + 4;
  const bottom = Math.max(CALLOUT_SIZE / 2, by + h / 2) + 4;
  view.calloutSelection = new PIXI.Graphics()
    .roundRect(left, top, right - left, bottom - top, 10)
    .stroke({ color: 0x3b82f6, width: 2 });
  view.calloutSelection.visible = false;
  view.calloutText = label;
  view.addChild(view.calloutSelection, holder, bubble, label);
  return view;
}

// The outline of a bubble of the size, centered at the origin, as points running clockwise: a
// rounded box with a tail out of the side that faces the character. That is the bottom of a
// bubble above the character, the right of one on its left, and so on. One closed line, so it
// runs around the tail and not across it. The tip of the tail is marked, so it stays sharp.
function bubbleOutline(w: number, h: number, side: string | undefined): MarkedPt[] {
  const r = Math.min(8, w / 2, h / 2);
  const hw = w / 2;
  const hh = h / 2;
  const base = Math.min(BUBBLE_TAIL_BASE, w - 2 * r, h - 2 * r) / 2;
  const t = BUBBLE_TAIL;
  // The edge the tail leaves from, as the line runs clockwise
  const edge = (
    { bottom: 'top', left: 'right', top: 'bottom', right: 'left' } as Record<string, string>
  )[side as string] ?? 'bottom';
  const tails: Record<string, MarkedPt[]> = {
    top: [[-base, -hh], [0, -hh - t, true], [base, -hh]],
    right: [[hw, -base], [hw + t, 0, true], [hw, base]],
    bottom: [[base, hh], [0, hh + t, true], [-base, hh]],
    left: [[-hw, base], [-hw - t, 0, true], [-hw, -base]],
  };
  // A quarter circle from the angle, in degrees; y grows downward, so it turns clockwise
  const corner = (cx: number, cy: number, from: number) =>
    [0, 30, 60, 90].map((d): MarkedPt => {
      const a = ((from + d) * Math.PI) / 180;
      return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
    });
  const vertices = [
    ...(edge === 'top' ? tails.top : []),
    ...corner(hw - r, -hh + r, -90),
    ...(edge === 'right' ? tails.right : []),
    ...corner(hw - r, hh - r, 0),
    ...(edge === 'bottom' ? tails.bottom : []),
    ...corner(-hw + r, hh - r, 90),
    ...(edge === 'left' ? tails.left : []),
    ...corner(-hw + r, -hh + r, 180),
  ];
  // Points every BUBBLE_STEP or so along the straight runs, so the line has room to wander
  const points: MarkedPt[] = [];
  vertices.forEach((v, i) => {
    const [nx, ny] = vertices[(i + 1) % vertices.length];
    const n = Math.max(1, Math.round(Math.hypot(nx - v[0], ny - v[1]) / BUBBLE_STEP));
    points.push(v);
    for (let k = 1; k < n; k++) {
      points.push([v[0] + ((nx - v[0]) * k) / n, v[1] + ((ny - v[1]) * k) / n]);
    }
  });
  return points;
}

// The points of a clockwise outline, each moved out or in along the outline's normal by a slow
// wave, so the line looks drawn by hand. The wave is random, from the seed: a callout keeps its
// shape each time it is drawn. It goes round a whole number of times, so it meets itself where
// the outline closes. A marked point stays where it is, and stays marked.
function wobble(points: MarkedPt[], seed: number): MarkedPt[] {
  const random = seededRandom(seed);
  const lengths = [0];
  for (let i = 1; i < points.length; i++) {
    const [ax, ay] = points[i - 1];
    const [bx, by] = points[i];
    lengths.push(lengths[i - 1] + Math.hypot(bx - ax, by - ay));
  }
  const [lx, ly] = points[points.length - 1];
  const total = lengths[points.length - 1] + Math.hypot(points[0][0] - lx, points[0][1] - ly);
  const waves = [
    [3 + Math.floor(random() * 3), random() * 2 * Math.PI, 0.6],
    [8 + Math.floor(random() * 5), random() * 2 * Math.PI, 0.4],
  ];
  return points.map((p, i) => {
    if (p[2]) {
      return p;
    }
    const [px, py] = points[(i - 1 + points.length) % points.length];
    const [nx, ny] = points[(i + 1) % points.length];
    const length = Math.hypot(nx - px, ny - py) || 1;
    const along = (lengths[i] / total) * 2 * Math.PI;
    const offset = BUBBLE_WOBBLE * waves.reduce((sum, [k, phase, share]) => sum + share * Math.sin(k * along + phase), 0);
    // Outward from a clockwise line on the screen is to its left
    return [p[0] + ((ny - py) / length) * offset, p[1] - ((nx - px) / length) * offset];
  });
}

// A closed curve through every point, as smoothClosedCurve draws it, but with a corner at each
// marked point: the curves on both sides of it leave it straight toward their neighbors.
function sharpCornerCurve(g: PIXI.Graphics, points: MarkedPt[]): void {
  const n = points.length;
  const at = (i: number) => points[(i + n) % n];
  g.moveTo(points[0][0], points[0][1]);
  for (let i = 0; i < n; i++) {
    const [p0, p1, p2, p3] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    const c1 = p1[2] ? p1 : [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6];
    const c2 = p2[2] ? p2 : [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
    g.bezierCurveTo(c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]);
  }
  g.closePath();
}

// A hash of a text, as a seed
function hashText(text: string): number {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193);
  }
  return hash >>> 0;
}

// Numbers from 0 to 1 that are the same for the same seed (mulberry32)
function seededRandom(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// The SVG with its own size set to the given one; its view box is stretched to fit
function sizedSvg(svg: string, width: number, height: number): string {
  return svg.replace(/width="[^"]*" height="[^"]*"/, `width="${width}" height="${height}"`);
}

function cross(): PIXI.Graphics {
  return new PIXI.Graphics()
    .moveTo(-CROSS_SIZE, -CROSS_SIZE)
    .lineTo(CROSS_SIZE, CROSS_SIZE)
    .moveTo(CROSS_SIZE, -CROSS_SIZE)
    .lineTo(-CROSS_SIZE, CROSS_SIZE)
    .stroke({ color: 0x999999, width: 1.5 });
}

// How far the grid of the background is shifted along one axis, when the origin of the cards is
// at `position` of the screen: a line of the grid passes through the origin, so the grid moves
// with the cards when the view is moved. A zoom leaves the cells as they are and moves the grid
// with the origin only. The shift is rounded to the pixels of the device (`resolution` of them
// to a pixel of the screen): a line that lies across two of them would be blurred.
function gridOffset(position: number, resolution: number): number {
  const offset = ((position % GRID_CELL) + GRID_CELL) % GRID_CELL;
  return Math.round(offset * resolution) / resolution;
}

// The tile of the grid, one cell, as it is drawn for a screen of `resolution` pixels of the
// device to a pixel: `size` pixels of the device each way, with a line `line` of them thick. A
// tile has whole pixels only, so its own resolution makes it one cell on the screen.
function gridTile(resolution: number): { size: number; line: number; resolution: number } {
  const size = Math.round(GRID_CELL * resolution);
  return { size, line: Math.max(1, Math.round(resolution)), resolution: size / GRID_CELL };
}

// The grid of the background: one cell drawn on a small canvas, its lines along its top and its
// left, and laid side by side over the canvas. No picture is loaded, so a site needs nothing
// more than this script (ADR 053). The lines are drawn whole in the pixels of the device and
// taken as they are (`nearest`), so they are not blurred; the sprite makes them thin, not the
// tile, so the lines do not darken where they cross. The grid takes no press: the stage below
// takes them, as before.
function gridSprite(resolution: number): PIXI.TilingSprite {
  const tile = gridTile(resolution);
  const canvas = document.createElement('canvas');
  canvas.width = tile.size;
  canvas.height = tile.size;
  const context = canvas.getContext('2d') as CanvasRenderingContext2D;
  context.fillStyle = GRID_COLOR;
  context.fillRect(0, 0, tile.size, tile.line);
  context.fillRect(0, 0, tile.line, tile.size);
  const source = new PIXI.CanvasSource({ resource: canvas, resolution: tile.resolution, scaleMode: 'nearest' });
  const grid = new PIXI.TilingSprite({ texture: new PIXI.Texture({ source }), alpha: GRID_ALPHA });
  grid.eventMode = 'none';
  return grid;
}

// The scale of a card, 1 for none it can be drawn at
function cardScale(data: CardData): number {
  return data.scale > 0 ? data.scale : 1;
}

// The width the body of a card wraps at: its stored width, unscaled, less its padding, or else
// the widest a card grows to
function cardWrap(data: CardData): number {
  const setWidth = data.width > 0 ? data.width / cardScale(data) : CARD_MAX_WIDTH;
  return Math.max(1, setWidth - 2 * CARD_PADDING);
}

// The size of a card at scale 1 and where its body starts, given the size of the body. A resized
// card (`sized`) is as tall as it is stored, however tall its body; any other is taller when its
// body needs it. The body is in the middle of the height, or at the top when it is taller than
// the card, whose inside cuts off the rest.
function cardBox(data: CardData, text: BodyView): { width: number; height: number; textTop: number } {
  const scale = cardScale(data);
  const grown = Math.ceil(text.textHeight + 2 * CARD_TEXT_MARGIN);
  const height = data.sized ? data.height / scale : Math.max(data.height / scale, grown);
  const width =
    data.width > 0
      ? data.width / scale
      : Math.ceil(Math.max(data.icon ? data.iconSize : 0, text.textWidth + 2 * CARD_PADDING, CARD_MIN_WIDTH));
  return { width, height, textTop: Math.max(CARD_TEXT_MARGIN, (height - text.textHeight) / 2) };
}

// A card with a stored width of 0 is as wide as its label, between the width of its icon and
// CARD_MAX_WIDTH; a longer name wraps. Any other stored width is the width of the card, and the
// name wraps to fit it. A card is as tall as its stored height, or taller when the whole text
// of its body needs it: the stored height gives its scale. The card is drawn at its unscaled
// size and then scaled as a whole. The width and the height it takes on the canvas are written
// back into the data, which the outlines of the groups read.
function card(data: CardData, resolution: number, iconResolution: number, fontFamily: string): CardView {
  const { icon, blob, iconSize, iconDrawSize, masked } = data;
  const scale = cardScale(data);
  const text = cardText(data, resolution, fontFamily);
  const { width, height, textTop } = cardBox(data, text);
  data.height = height * scale;
  data.width = width * scale;
  const c = new PIXI.Container() as CardView;
  c.scale.set(scale);
  // The unscaled size, which a new scale multiplies
  c.cardWidth = width;
  c.cardHeight = height;
  // The position of a card is its center, as stored in atlas_bounds
  c.pivot.set(width / 2, height / 2);
  // A ring outside the frame, so it does not cover the frame's own color
  c.cardSelection = new PIXI.Graphics()
    .roundRect(-3, -3, width + 6, height + 6, 10)
    .stroke({ color: SELECTION_COLOR, width: 2 });
  c.cardSelection.visible = false;
  c.addChild(c.cardSelection);
  // A card has no line and no background; only the target of a Ctrl drop shows one. The whole
  // card still takes a press, though it draws nothing between its blob and its edges.
  c.hitArea = new PIXI.Rectangle(0, 0, width, height);
  c.cardFrame = new PIXI.Graphics()
    .roundRect(0, 0, width, height, 8)
    // White, so its tint is its color
    .fill({ color: 0xffffff, alpha: CARD_ALPHA });
  c.cardFrame.visible = false;
  c.addChild(c.cardFrame);
  // The icon and the label share the inside of the card, which neither may spill out of: an
  // icon may be taller than the card, and a wrapped name taller too
  const inside = new PIXI.Container();
  inside.mask = new PIXI.Graphics().roundRect(0, 0, width, height, 8).fill(0xffffff);
  c.addChild(inside.mask, inside);
  if (blob) {
    // Over the whole card, behind the icon. The SVG is drawn at the size of the card rather than
    // drawn square and stretched: a stretched line around the blob would be thicker on two sides.
    const alpha = masked ? MASKED_ALPHA : 1;
    inside.addChild(iconSprite(sizedSvg(blob, width, height), width, height, iconResolution, width / 2, height / 2, alpha));
  }
  if (icon) {
    // Rasterized in as many pixels as the icon covers at its largest, not at the size of the SVG
    const rasterResolution = (iconResolution * iconSize) / iconDrawSize;
    // Behind the label, in the middle of the card. Faint, so it stays behind the label.
    inside.addChild(
      iconSprite(icon, iconSize, iconSize, rasterResolution, width / 2, height / 2, ICON_ALPHA),
    );
  }
  // The body is in the middle of the height of the card. In a card wider than its text, by a set
  // width or by its icon, it starts at the padding of the card; a body that is one link alone is
  // in the middle of the width too (#1339).
  text.position.set(cardAlign(data) === 'center' ? (width - text.textWidth) / 2 : CARD_PADDING, textTop);
  // The card handles the press; the text only shows that it opens its link. The text is one
  // target over all its blocks, the Text of each block none of its own.
  text.hitArea = new PIXI.Rectangle(0, 0, text.textWidth, text.textHeight);
  text.interactiveChildren = false;
  text.eventMode = 'static';
  text.cursor = textLink(data) ? 'pointer' : 'default';
  c.cardLabel = text;
  inside.addChild(text);
  return c;
}

// Markdown drawn with Text
//
// The body of an item, as the HTML that a page draws from its Markdown, drawn with PixiJS Text
// alone: no HTMLText, which draws each text as an SVG picture with every font it uses inlined,
// and draws it again on each change of its resolution. Nothing here knows of the atlas: it
// takes HTML and a style, and gives a Container of Text and Graphics with its size.
//
// It goes in three steps, each with plain values between them:
//   mdBlocks(root) reads the blocks of the HTML under a DOM node: paragraphs, headings, items of
//     lists, quotes, code, rules and tables. The text of a block is a string with the tags of its
//     looks, as tagStyles of a Text read them: <b>, <i>, <s> (struck), <code> and <a>.
//   mdLayout(blocks, { width, fontSize, align }, measure) places them down a column `width` wide,
//     measured by `measure(piece, wrap)`: it knows nothing of PixiJS, so it is tested in Node.
//   mdText(blocks, style) makes the Text and the Graphics of that layout.
// A block is one Text, which PixiJS wraps with its looks mixed in it. A Text cannot strike a
// line through its letters: struck text takes a faded color instead. Underlines, marks,
// superscripts and subscripts show as plain text, an image as its alt text, a checkbox of a task
// as a character. Lines break where PixiJS breaks them: at spaces, and between any two
// characters of a word too long for the line, as of Japanese, with no rules of where a line may
// not start.
//
// A block: { kind: 'text', look, text, nest, marker }, { kind: 'rule', nest } or
// { kind: 'table', nest, rows }. look is 'body', 'heading' or 'code'. nest is what the block
// lies in, outermost first: 'list' for an item of a list, 'quote' for a quote. marker is the
// bullet or the number of the first block of an item, { text, at }, where at is the place in
// nest of the list it is of. rows are the rows of the table, each a list of cells
// { text, header }.

// The space between two blocks, in ems of the size of the text
const MD_BLOCK_GAP = 0.25;
// How far an item of a list is indented; its marker stands at the start of that room
const MD_LIST_INDENT = 1.6;
// How far a quote is indented, with its bar at the start of that room, and the width of the bar
const MD_QUOTE_INDENT = 0.8;
const MD_BAR_WIDTH = 2;
// How high a rule is, with its line in the middle
const MD_RULE_HEIGHT = 0.8;
// The space between two columns of a table, and between two of its rows, in ems
const MD_CELL_GAP = 0.8;
const MD_ROW_GAP = 0.15;
// How much larger a heading is than the text
const MD_HEADING_SCALE = 1.15;
// A column of a table shrinks to no narrower than this, in ems
const MD_MIN_COLUMN = 1;
// The width a piece of text is measured at when it is not to wrap
const MD_NO_WRAP = 100000;
// The color of the bars of the quotes and of the rules
const MD_LINE_COLOR = 0xcccccc;
// The font of code, followed by the font of the text for what it has not
const MD_CODE_FONT = 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

// The elements that are blocks of their own; any other is a part of the text of a block
const MD_BLOCK_NAMES = new Set([
  'p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'pre', 'blockquote', 'ul', 'ol', 'li', 'table', 'hr', 'div',
]);
// The tags of the looks of the text, by the elements that give them
const MD_LOOK_TAGS: Record<string, string> = { strong: 'b', b: 'b', em: 'i', i: 'i', del: 's', s: 's', strike: 's', code: 'code', a: 'a' };

// The blocks of the HTML under a node, as the browser parsed it
function mdBlocks(root: Node): MdBlock[] {
  const blocks: MdBlock[] = [];
  mdBlocksIn(root, [], blocks);
  return blocks;
}

// The children of a node as blocks: each run of text between the blocks of its own is a
// paragraph
function mdBlocksIn(node: Node, nest: Nest, blocks: MdBlock[]): void {
  let run: Node[] = [];
  const endRun = () => {
    const text = mdInline(run);
    run = [];
    if (text !== '') {
      blocks.push({ kind: 'text', look: 'body', text, nest });
    }
  };
  for (const child of node.childNodes) {
    if (child.nodeType === 1 && MD_BLOCK_NAMES.has((child as Element).localName)) {
      endRun();
      mdBlock(child as Element, nest, blocks);
    } else {
      run.push(child);
    }
  }
  endRun();
}

function mdBlock(node: Element, nest: Nest, blocks: MdBlock[]): void {
  const name = node.localName;
  if (name === 'p' || /^h[1-6]$/.test(name)) {
    const text = mdInline([...node.childNodes]);
    if (text !== '') {
      blocks.push({ kind: 'text', look: name === 'p' ? 'body' : 'heading', text, nest });
    }
  } else if (name === 'pre') {
    blocks.push({ kind: 'text', look: 'code', text: mdEscape(node.textContent.replace(/\n$/, '')), nest });
  } else if (name === 'blockquote') {
    mdBlocksIn(node, [...nest, 'quote'], blocks);
  } else if (name === 'ul' || name === 'ol') {
    const start = Number.parseInt(node.getAttribute('start') ?? '1', 10);
    let number = Number.isFinite(start) ? start : 1;
    for (const item of node.children) {
      const marker = { text: name === 'ol' ? `${number}.` : '•', at: nest.length };
      number += 1;
      const first = blocks.length;
      mdBlocksIn(item, [...nest, 'list'], blocks);
      if (blocks.length === first) {
        blocks.push({ kind: 'text', look: 'body', text: '', nest: [...nest, 'list'] });
      }
      blocks[first].marker = marker;
    }
  } else if (name === 'table') {
    const rows = [...node.querySelectorAll('tr')].map(row =>
      [...row.children].map(cell => ({ text: mdInline([...cell.childNodes]), header: cell.localName === 'th' })),
    );
    blocks.push({ kind: 'table', nest, rows });
  } else if (name === 'hr') {
    blocks.push({ kind: 'rule', nest });
  } else {
    // A div, or an item outside a list
    mdBlocksIn(node, nest, blocks);
  }
}

// The text of a run of nodes, with the tags of its looks. White space runs together into one
// space, as in HTML; a line break stays.
function mdInline(nodes: Node[]): string {
  return nodes
    .map(mdInlineOf)
    .join('')
    .replace(/[ \t\r\f]*\n[ \t\r\f]*/g, '\n')
    .trim();
}

function mdInlineOf(node: Node): string {
  if (node.nodeType === 3) {
    return mdEscape((node as Text).data.replace(/\s+/g, ' '));
  }
  if (node.nodeType !== 1) {
    return '';
  }
  const name = (node as Element).localName;
  if (name === 'br') {
    return '\n';
  }
  if (name === 'img') {
    return mdEscape((node as Element).getAttribute('alt') ?? '');
  }
  if (name === 'input') {
    return (node as Element).hasAttribute('checked') ? '☑ ' : '☐ ';
  }
  const inner = [...node.childNodes].map(mdInlineOf).join('');
  const tag = MD_LOOK_TAGS[name];
  return tag && inner !== '' ? `<${tag}>${inner}</${tag}>` : inner;
}

// Text as a Text with tagStyles reads it: a < followed by the name of a look would start that
// look, so a character of no width keeps the two apart. PixiJS has no other escape for it.
function mdEscape(text: string): string {
  return text.replace(/</g, '<​');
}

// Where each block goes: the pieces of text, each { text, look, header, align, wrap, x, y,
// width, height } to be drawn wrapped at `wrap`, the bars of the quotes { x, y, height } and the
// rules { x, y, width }, and the width and the height of them all. measure(piece, wrap) gives
// the { width, height } of a piece of text wrapped at a width. Each block lies at the left of
// its indent, its lines at the left too (#1339). With align 'center', a paragraph or a heading
// in nothing is centered in the width of the whole instead, and so are its lines; anything else
// stays at the left. The whole is no wider than its widest piece, so a body laid out again at
// the width it took breaks its lines as before.
function mdLayout(
  blocks: MdBlock[],
  { width, fontSize, align = 'left' }: { width: number; fontSize: number; align?: 'left' | 'center' },
  measure: Measure,
): MdLaidOut {
  const em = (value: number) => value * fontSize;
  const room = (kind: string) => em(kind === 'list' ? MD_LIST_INDENT : MD_QUOTE_INDENT);
  const leftOf = (nest: Nest, upTo = nest.length) => nest.slice(0, upTo).reduce((sum, kind) => sum + room(kind), 0);
  const texts: MdPlaced[] = [];
  const bars: MdLaidOut['bars'] = [];
  const rules: MdLaidOut['rules'] = [];
  let right = 0;
  let y = 0;
  const place = (piece: MdPiece, wrap: number, x: number, dy = 0) => {
    const size = measure(piece, wrap);
    const placed = { ...piece, wrap, x, y: y + dy, width: size.width, height: size.height };
    texts.push(placed);
    right = Math.max(right, x + size.width);
    return placed;
  };
  blocks.forEach((block, i) => {
    if (i > 0) {
      y += em(MD_BLOCK_GAP);
    }
    const left = leftOf(block.nest);
    const wrap = Math.max(1, width - left);
    let height;
    if (block.kind === 'rule') {
      rules.push({ x: left, y: y + em(MD_RULE_HEIGHT) / 2, width: null });
      height = em(MD_RULE_HEIGHT);
    } else if (block.kind === 'table') {
      const table = mdTable(block.rows, wrap, em, measure);
      for (const cell of table.cells) {
        place(cell.piece, cell.wrap, left + cell.x, cell.y);
      }
      right = Math.max(right, left + table.width);
      height = table.height;
    } else {
      const centered = align === 'center' && block.nest.length === 0 && block.look !== 'code';
      const placed = place({ text: block.text, look: block.look, align: centered ? 'center' : 'left' }, wrap, left);
      height = placed.height;
      if (block.marker) {
        const marker: MdPiece = { text: block.marker.text, look: 'body', align: 'left' };
        place(marker, MD_NO_WRAP, leftOf(block.nest, block.marker.at));
      }
    }
    // The bar of each quote the block is in runs on over the gap to the next block in it
    const next = blocks[i + 1]?.nest ?? [];
    block.nest.forEach((kind, k) => {
      if (kind === 'quote') {
        const goesOn = next.length > k && block.nest.slice(0, k + 1).every((n, j) => n === next[j]);
        bars.push({ x: leftOf(block.nest, k), y, height: height + (goesOn ? em(MD_BLOCK_GAP) : 0) });
      }
    });
    y += height;
  });
  for (const placed of texts) {
    if (placed.align === 'center') {
      placed.x = (right - placed.width) / 2;
    }
  }
  for (const rule of rules) {
    rule.width = right - rule.x;
  }
  return { width: right, height: y, texts, bars, rules };
}

// The cells of a table, each { piece, wrap, x, y } from its top left, and its width and height.
// A column is as wide as its widest cell, or, when the columns do not fit in `wrap` together,
// each shrinks by the share its cells take.
function mdTable(
  rows: MdCellData[][],
  wrap: number,
  em: (value: number) => number,
  measure: Measure,
): { cells: { piece: MdPiece; wrap: number; x: number; y: number }[]; width: number; height: number } {
  const gap = em(MD_CELL_GAP);
  const count = Math.max(0, ...rows.map(row => row.length));
  const natural = Array.from({ length: count }, (_, j) =>
    Math.max(0, ...rows.map(row => (row[j] ? measure(mdCell(row[j]), MD_NO_WRAP).width : 0))),
  );
  const free = wrap - gap * Math.max(0, count - 1);
  const sum = natural.reduce((a, b) => a + b, 0);
  const columns = sum <= free ? natural : natural.map(w => Math.max(em(MD_MIN_COLUMN), (free * w) / sum));
  const cells: { piece: MdPiece; wrap: number; x: number; y: number }[] = [];
  let y = 0;
  rows.forEach((row, r) => {
    if (r > 0) {
      y += em(MD_ROW_GAP);
    }
    let x = 0;
    let tallest = 0;
    row.forEach((cell, j) => {
      const piece = mdCell(cell);
      tallest = Math.max(tallest, measure(piece, columns[j]).height);
      cells.push({ piece, wrap: columns[j], x, y });
      x += columns[j] + gap;
    });
    y += tallest;
  });
  const width = columns.reduce((a, b) => a + b, 0) + gap * Math.max(0, count - 1);
  return { cells, width, height: y };
}

// A cell of a table as a piece of text
function mdCell(cell: MdCellData): MdPiece {
  return { text: cell.text, look: 'body', header: cell.header, align: 'left' };
}

// The blocks drawn: a Container of a Text for each piece of text and one Graphics for the bars
// and the rules, its top left at (0, 0). style is { width, fontFamily, fontSize, align, fill,
// linkFill, fadedFill, edge, resolution }: the width the text wraps at, 'center' to center its
// paragraphs and its headings (mdLayout), the color of the text, of its links and of its struck
// text, and the stroke around the letters, or null. The Container carries its texts as `texts`,
// and its size as `textWidth` and `textHeight`.
function mdText(blocks: MdBlock[], style: MdStyle): BodyView {
  const { fontFamily, fontSize, align, fill, linkFill, fadedFill, edge, resolution } = style;
  const codeFont = `${MD_CODE_FONT}, ${fontFamily}`;
  const tagStyles = {
    b: { fontWeight: 'bold' as const },
    i: { fontStyle: 'italic' as const },
    s: { fill: fadedFill },
    code: { fontFamily: codeFont },
    a: { fill: linkFill },
  };
  // One TextStyle for each look of a piece, shared by the pieces of that look
  const styles = new Map<string, PIXI.TextStyle>();
  const textStyle = (piece: MdPiece, wrap: number): PIXI.TextStyle => {
    const key = `${piece.look} ${piece.header ? 'th' : ''} ${piece.align} ${wrap}`;
    if (!styles.has(key)) {
      styles.set(
        key,
        new PIXI.TextStyle({
          fontFamily: piece.look === 'code' ? codeFont : fontFamily,
          fontSize: piece.look === 'heading' ? fontSize * MD_HEADING_SCALE : fontSize,
          fontWeight: piece.look === 'heading' || piece.header ? 'bold' : 'normal',
          fill,
          ...(edge ? { stroke: edge, padding: Math.ceil(edge.width / 2) + 1 } : {}),
          wordWrap: true,
          wordWrapWidth: wrap,
          breakWords: true,
          whiteSpace: piece.look === 'code' ? 'pre' : 'pre-line',
          align: piece.align,
          tagStyles,
        }),
      );
    }
    return styles.get(key) as PIXI.TextStyle;
  };
  const layout = mdLayout(blocks, { width: style.width, fontSize, align }, (piece, wrap) => {
    const metrics = PIXI.CanvasTextMetrics.measureText(piece.text, textStyle(piece, wrap));
    return { width: metrics.width, height: metrics.height };
  });
  const view = new PIXI.Container() as BodyView;
  if (layout.bars.length > 0 || layout.rules.length > 0) {
    const lines = new PIXI.Graphics();
    for (const bar of layout.bars) {
      lines.rect(bar.x, bar.y, MD_BAR_WIDTH, bar.height);
    }
    for (const rule of layout.rules) {
      lines.rect(rule.x, rule.y - 0.5, rule.width as number, 1);
    }
    view.addChild(lines.fill(MD_LINE_COLOR));
  }
  view.texts = layout.texts.map(piece => {
    const text = new PIXI.Text({ text: piece.text, resolution, style: textStyle(piece, piece.wrap) });
    text.position.set(piece.x, piece.y);
    return view.addChild(text);
  });
  view.textWidth = layout.width;
  view.textHeight = layout.height;
  return view;
}

// The canvas of atlas.js, as a page that loads it uses it: the global `AtlasCanvas`. atlas.ts
// implements it, so tsc holds the two together; a shell reads these types without the inside of
// atlas.js and without PixiJS (#1355). No import: the names are global, as atlas.js is a plain
// script.

/** A font of the canvas, loaded from `url` under the name `family` */
interface AtlasFont {
  readonly family: string;
  readonly url: string;
}

/**
 * The options of a canvas. editable is true unless it is false. labelFont is the font of the
 * labels of the cards; the cards are drawn once it has come. titleFont is the font of the group
 * titles and the callouts.
 */
interface AtlasOptions {
  readonly editable?: boolean;
  readonly labelFont?: AtlasFont | null;
  readonly titleFont?: AtlasFont;
}

/** A link that a page follows, as the core names the links of a page */
interface AtlasFollowLink {
  readonly kind: string;
  readonly url: string;
}

/**
 * The dialog of a text that the canvas asks its page to open: its name, the card it is of (View
 * Text and the Edit of a card name it), its text, the side to start at (null for none to pick),
 * the color to start at as `#RRGGBB` (null for none to pick), and its mode. View Text gives the
 * HTML its card shows too, or for a callout, which names no card, its text as one paragraph.
 */
interface AtlasTextAsked {
  readonly name: string;
  readonly id: string | null;
  readonly text: string;
  readonly side: string | null;
  readonly color: string | null;
  readonly mode: 'edit' | 'view';
  readonly html?: string;
}

/** The canvas, as its page uses it. The callbacks are told in atlas.ts beside each setter. */
interface AtlasCanvasApi {
  /** Resolves once PixiJS has started */
  readonly ready: Promise<void>;
  /** placesJson is where each was let go on the canvas: [{ id, x, y }] */
  setOnGroup(onGroup: (idsJson: string, targetId: string, placesJson: string) => void): void;
  setOnUngroup(onUngroup: (idsJson: string, placesJson: string) => void): void;
  setOnMove(onMove: (idsJson: string, parentId: string, placesJson: string) => void): void;
  /** A card is named as onPlace names it, a callout by its item */
  setOnScale(onScale: (cardId: string, scale: number) => void): void;
  /** A card resized by a handle: its center on the canvas and its size there, as scaled */
  setOnResize(onResize: (cardId: string, x: number, y: number, width: number, height: number) => void): void;
  setOnGroupTitle(onGroupTitle: (groupId: string, side: string, title: string) => void): void;
  setOnAddCallout(onAddCallout: (x: number, y: number, side: string, text: string) => void): void;
  setOnCallout(onCallout: (key: string, side: string, text: string) => void): void;
  /**
   * Add Card, the Edit of a card and Delete Card. bodyOf is the body of the item of a card or a
   * group as Markdown, which its Edit shows. A page card is named by its page, any other card
   * and a group by its item. colorOf is the color the dialog of a card starts at, as `#RRGGBB`:
   * of the card named, or of a new card for null; null for a card that takes no color. Without
   * colorOf no dialog has a color to pick. onAdd and onEdit get the color picked, null for none.
   */
  setOnCard(
    onAdd: (x: number, y: number, text: string, color: string | null) => void,
    onEdit: (cardId: string, text: string, color: string | null) => void,
    onDelete: (itemId: string) => void,
    bodyOf: (id: string) => string | undefined,
    colorOf?: (id: string | null) => string | null,
  ): void;
  /**
   * The dialog of a text that the canvas asks the page to open; done is called on OK, with the
   * side and the color picked, each null for a dialog that has none to pick
   */
  setOnText(
    onText: (asked: AtlasTextAsked, done: (side: string | null, text: string, color: string | null) => void) => void,
  ): void;
  /** link is a link of the text of a card, as the core names the links of a page */
  setOnFollow(onFollow: (link: AtlasFollowLink, newTab: boolean, newWindow: boolean) => void): void;
  /** Remove from Atlas of a card: a page card named by its page, any other by its item */
  setOnRemove(onRemove: (cardId: string) => void): void;
  setCards(json: string): void;
  setCallouts(json: string): void;
  /** The point of the cards under a point of the screen; null before PixiJS has started. */
  toWorldX(clientX: number): number | null;
  toWorldY(clientY: number): number | null;
  dragOverFromList(clientX: number, clientY: number, ctrl: boolean, shift?: boolean): void;
  endDragFromList(): void;
  groupTargetFromList(clientX: number, clientY: number, ctrl: boolean): string | null;
  /** The item of the innermost blob under a point, unless a card is there; null without Ctrl. */
  parentFromList(clientX: number, clientY: number, ctrl: boolean): string | null;
  destroy(): void;
}

interface AtlasCanvasConstructor {
  new (
    host: HTMLElement,
    onOpen: (path: string, newTab: boolean, newWindow: boolean) => void,
    onPlace: (id: string, x: number, y: number) => void,
    onView: (panX: number, panY: number, zoom: number) => void,
    panX: number,
    panY: number,
    zoom: number,
    options?: AtlasOptions,
  ): AtlasCanvasApi;
}

interface Window {
  AtlasCanvas: AtlasCanvasConstructor;
}

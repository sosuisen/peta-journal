import { WebShell } from './wasm/bridge';
import {
  AtlasCard,
  Callout,
  Changes,
  LinkCard,
  DeferredKey,
  fromJsonReplay,
  fromJsonUiOp,
  toJsonDragMove,
  toJsonEvent,
  toJsonKeyPress,
  toJsonTyping,
  toJsonUiOutput,
  type DragMove,
  type Event,
  type Heading,
  type SidebarPage,
  type KeyPress,
  type Panel,
  type Replay,
  type Row,
  type SearchEntry,
  type Typing,
  type UiOp,
  type UiOutput,
} from './border/peta-types';
import * as json from './border/serde/json';
import { panelsAfter, listAfter, type Panels } from './screen';

/**
 * What the shell draws: the rows of the outline, the lists of the sidebar and the panels, as
 * the core last told.
 */
export interface Screen {
  readonly rows: readonly Row[];
  readonly headings: readonly Heading[];
  readonly indexPages: readonly SidebarPage[];
  readonly recentPages: readonly SidebarPage[];
  readonly searchResults: readonly SearchEntry[];
  readonly panels: Panels<Panel>;
}

/**
 * The colors a plain card of an atlas can take, in the order they are offered, each by the name
 * its legend shows and its value as `#RRGGBB`; `default` is the value of a card that picked none.
 */
export interface CardColors {
  readonly colors: readonly { readonly name: string; readonly value: string }[];
  readonly default: string;
}

/** An operation of the screen that only the shell can do, with the number to answer it by. */
export interface Asked {
  readonly id: number;
  readonly op: UiOp;
}

/**
 * The core in wasm, as the components use it (ADR 079). Every call hands the core what
 * happened, and puts the changes it answers on the screen. React reads the screen with
 * `useSyncExternalStore`.
 */
export class Core {
  private screen: Screen = {
    rows: [],
    headings: [],
    indexPages: [],
    recentPages: [],
    searchResults: [],
    panels: {},
  };
  private readonly listeners = new Set<() => void>();
  private readonly shell: WebShell;

  /** `onAsk` is given each operation the core asks the shell to do. */
  constructor(onAsk: (asked: Asked) => void) {
    this.shell = new WebShell(
      () => this.take(this.shell.changes()),
      (id: number, op: string) =>
        onAsk({ id, op: fromJsonUiOp(json.parse(op)) }),
    );
  }

  /** Starts the core, which opens the page of the address bar. */
  start(): void {
    this.take(this.shell.start());
  }

  send(event: Event): void {
    this.take(this.shell.update(json.stringify(toJsonEvent(event))));
  }

  /** Hands a key to the core. False when the key means nothing to it there. */
  press(key: KeyPress): boolean {
    const changes = this.shell.press(json.stringify(toJsonKeyPress(key)));
    if (changes === undefined) {
      return false;
    }
    this.take(changes);
    return true;
  }

  typed(typing: Typing): void {
    this.take(this.shell.typed(json.stringify(toJsonTyping(typing))));
  }

  /** Hands a step of a drag to the core. False while the drag stays in the text. */
  drag(step: DragMove): boolean {
    const changes = this.shell.drag(json.stringify(toJsonDragMove(step)));
    if (changes === undefined) {
      return false;
    }
    this.take(changes);
    return true;
  }

  pasteImage(itemId: string, file: File, cursor: number): void {
    this.take(this.shell.pasteImage(itemId, file, cursor));
  }

  /** Opens a link of the app, and keeps it in the history of the browser. */
  go(url: string): void {
    this.take(this.shell.go(url));
  }

  /** Answers the operation `id` that the core asked for. */
  resolve(id: number, output: UiOutput): void {
    this.take(this.shell.resolve(id, json.stringify(toJsonUiOutput(output))));
  }

  /**
   * What a held key does in an editor with `text` and the selection from `start` to `end`,
   * in UTF-16 units. The core decides it; the shell does it.
   */
  replayOf(key: DeferredKey, text: string, start: number, end: number): Replay {
    const answer = this.shell.replayOf(
      json.stringify(DeferredKey.toJson(key)),
      text,
      start,
      end,
    );
    return fromJsonReplay(json.parse(answer));
  }

  /**
   * The text typed inside the `[[wiki link]]` that the cursor at the UTF-16 place `cursor`
   * is in. Undefined outside a link.
   */
  wikiQueryAt(text: string, cursor: number): string | undefined {
    return this.shell.wikiQueryAt(text, cursor);
  }

  /**
   * What a text typed from `before` to `text` becomes with the cursor at the UTF-16 place
   * `cursor`: an opening just typed gets its closing, as in the editor of a page. Undefined
   * when it stays as it is.
   */
  autoClosed(before: string, text: string, cursor: number): string | undefined {
    return this.shell.autoClosed(before, text, cursor);
  }

  /**
   * The text with the page name `title` put into the `[[wiki link]]` that the cursor at the
   * UTF-16 place `cursor` is in, as JSON `{ text, cursor }`, the cursor after the name.
   * Undefined outside a link.
   */
  wikiPicked(text: string, cursor: number, title: string): string | undefined {
    return this.shell.wikiPicked(text, cursor, title);
  }

  /** The URL of the page of the tag `tag`, in the folder of the tags `tagsDir`. */
  tagUrl(tagsDir: string, tag: string): string {
    return this.shell.tagUrl(tagsDir, tag);
  }

  /**
   * The placed cards of an atlas and its link cards, as `setCards` of `atlas.js` takes them.
   * The links of their bodies lead into the folder of the tags `tagsDir`.
   */
  atlasCards(
    cards: readonly AtlasCard[],
    links: readonly LinkCard[],
    tagsDir: string,
  ): string {
    return this.shell.atlasCards(
      json.stringify(cards.map(c => AtlasCard.toJson(c))),
      json.stringify(links.map(l => LinkCard.toJson(l))),
      tagsDir,
    );
  }

  /** The whole text of a card of an atlas as HTML, drawn as the body of a row of a page is. */
  bodyHtml(text: string, tagsDir: string): string {
    return this.shell.bodyHtml(text, tagsDir);
  }

  /**
   * The callouts of an atlas, as `setCallouts` of `atlas.js` takes them. The links of the
   * bodies of their groups lead into the folder of the tags `tagsDir`.
   */
  atlasCallouts(callouts: readonly Callout[], tagsDir: string): string {
    return this.shell.atlasCallouts(
      json.stringify(callouts.map(c => Callout.toJson(c))),
      tagsDir,
    );
  }

  /** The colors a plain card of an atlas can take, as the dialog of a card offers them. */
  atlasCardColors(): CardColors {
    return JSON.parse(this.shell.atlasCardColors()) as CardColors;
  }

  /** The folder above the folder `dirPath`, as the up button of an atlas names it. */
  parentDirLabel(dirPath: string): string {
    return this.shell.parentDirLabel(dirPath);
  }

  /** The path of the index page of the folder above the folder `dirPath`. */
  parentIndexPath(dirPath: string): string {
    return this.shell.parentIndexPath(dirPath);
  }

  /**
   * How far the outline scrolls in one step while a drag selects items, with the mouse at
   * `y` in a list seen from `top` to `bottom`. Below zero is up; zero outside the bands.
   */
  edgeStep(y: number, top: number, bottom: number): number {
    return this.shell.edgeStep(y, top, bottom);
  }

  /** How long one step of the scroll at an edge takes, in milliseconds. */
  edgeStepMs(): number {
    return this.shell.edgeStepMs();
  }

  /** Begins the clipboard write of a copy, while the user's key still allows it. */
  beginCopy(): void {
    this.shell.beginCopy();
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  readonly current = (): Screen => this.screen;

  private take(changes: string): void {
    const {
      rows,
      headings,
      index_pages,
      recent_pages,
      search_results,
      panels,
    } = Changes.fromJson(json.parse(changes));
    const lists = [
      rows,
      headings,
      index_pages,
      recent_pages,
      search_results,
      panels,
    ];
    if (lists.every(list => list.length === 0)) {
      return;
    }
    this.screen = {
      rows: listAfter(this.screen.rows, rows),
      headings: listAfter(this.screen.headings, headings),
      indexPages: listAfter(this.screen.indexPages, index_pages),
      recentPages: listAfter(this.screen.recentPages, recent_pages),
      searchResults: listAfter(this.screen.searchResults, search_results),
      panels: panelsAfter(this.screen.panels, panels),
    };
    for (const listener of this.listeners) {
      listener();
    }
  }
}

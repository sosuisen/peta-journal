import {
  defaultRangeExtractor,
  useVirtualizer,
  type VirtualItem,
} from '@tanstack/react-virtual';
import { useEffect, useRef, type ReactNode } from 'react';
import { useAsked } from './askedContext';
import type { PageScroll } from './border/peta-types';
import { useCore, usePanel, useRows } from './context';
import type { Core } from './core';
import { chordOf } from './keys';
import { OutlineItem } from './OutlineItem';
import WikiSuggestions from './WikiSuggestions';

/** The height of a row that was never measured. */
const ESTIMATED_ROW_PX = 28;
/** The share of the height of the list left empty below the last row. */
const BOTTOM_ROOM_RATIO = 0.5;
/** How far a scroll of the page goes, in heights of the list, and which way (#1836). */
const PAGE_SCROLL_SCREENS: Readonly<Record<PageScroll['kind'], number>> = {
  Down: 1,
  Up: -1,
  HalfDown: 0.5,
  HalfUp: -0.5,
};

interface Props {
  /** Drawn above the rows, and scrolled with them. */
  readonly header?: ReactNode;
  /** Drawn below the rows, and scrolled with them. */
  readonly footer?: ReactNode;
}

/**
 * The outline: a virtual list of the rows (ADR 080). Only the rows near the screen are in the
 * page; padding stands in for the rest.
 */
export default function Outline({ header, footer }: Props) {
  const core = useCore();
  const asked = useAsked();
  const rows = useRows();
  const outline = usePanel('Outline');
  const viewport = useRef<HTMLElement>(null);
  const headerBox = useRef<HTMLDivElement>(null);
  const editing = rows.findIndex(row => row.is_editing);
  // The app does not use the React Compiler, which this warns about: the outline is drawn
  // again whenever the rows change, and the rows memo themselves
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => viewport.current,
    estimateSize: () => ESTIMATED_ROW_PX,
    getItemKey: index => rows[index].item.id,
    overscan: 10,
    scrollMargin: headerBox.current?.offsetHeight ?? 0,
    // The edited row stays in the page while the list scrolls away from it, as by PageDown: its
    // field keeps the keyboard, and what is typed goes into it (#1836)
    rangeExtractor: range => withIndex(defaultRangeExtractor(range), editing),
  });

  // A scroll to an item puts it a tenth down the list, as the sidebar and a search ask
  useEffect(() => {
    asked.scroller = (itemId, smooth) => {
      const index = core
        .current()
        .rows.findIndex(row => row.item.id === itemId);
      const list = viewport.current;
      if (index < 0 || list === null) {
        return;
      }
      const [offset] = virtualizer.getOffsetForIndex(index, 'start') ?? [0];
      list.scrollTo({
        top: Math.max(0, offset - list.clientHeight * 0.1),
        behavior: smooth ? 'smooth' : 'auto',
      });
    };
    // At once, as a scroll that the keyboard asks for goes on with the next key
    // To a whole pixel, the same up and down: half a screen down and back up end where they began
    // The least scroll that shows the whole row, as the cursor of a selection is not drawn
    // (#1838). At once, as the next key goes on from it
    asked.revealer = itemId => {
      const index = core
        .current()
        .rows.findIndex(row => row.item.id === itemId);
      const list = viewport.current;
      const box = virtualizer.measurementsCache[index];
      if (list === null || box === undefined) {
        return;
      }
      const top = scrollToShow(box, list.scrollTop, list.clientHeight);
      if (top !== list.scrollTop) {
        list.scrollTo({ top, behavior: 'instant' });
      }
    };
    asked.pager = scroll => {
      const list = viewport.current;
      if (list === null) {
        return;
      }
      const screens = PAGE_SCROLL_SCREENS[scroll.kind];
      const distance = Math.round(list.clientHeight * Math.abs(screens));
      list.scrollTo({
        top: list.scrollTop + Math.sign(screens) * distance,
        behavior: 'instant',
      });
    };
    return () => {
      asked.scroller = null;
      asked.revealer = null;
      asked.pager = null;
    };
  }, [asked, core, virtualizer]);

  // The first and the last row that the screen shows, at least in part (#1838). From the list
  // and the rows as they are at the key, as the keys of the page are listened to from the first
  // drawing on
  const seen = (): Seen => {
    const list = viewport.current;
    if (list === null) {
      return { first: null, last: null };
    }
    const top = list.scrollTop;
    const bottom = top + list.clientHeight;
    const boxes = virtualizer.measurementsCache.filter(
      box => box.end > top && box.start < bottom,
    );
    const id = (box: VirtualItem | undefined) =>
      box === undefined
        ? null
        : (core.current().rows[box.index]?.item.id ?? null);
    return { first: id(boxes[0]), last: id(boxes[boxes.length - 1]) };
  };
  useSelectionKeys(core, outline?.selection_mode ?? false, seen);

  const drawn = virtualizer.getVirtualItems();
  const apart = apartFrom(drawn, editing);
  // The rows near the screen, which flow between the paddings
  const items = drawn.filter(item => item !== apart);
  const margin = virtualizer.options.scrollMargin;
  const first = items[0];
  const last = items[items.length - 1];
  const padTop = first === undefined ? 0 : first.start - margin;
  const room = (viewport.current?.clientHeight ?? 0) * BOTTOM_ROOM_RATIO;
  const padBottom =
    (last === undefined
      ? 0
      : virtualizer.getTotalSize() - (last.end - margin)) + room;

  const scrolled = (list: HTMLElement) => {
    const top = list.scrollTop;
    // The edited row drawn apart is not among the rows near the screen
    const now = virtualizer.getVirtualItems();
    const away = apartFrom(now, editing);
    const shown = now.filter(item => item !== away);
    const topVisible = shown.find(item => item.end > top)?.index ?? 0;
    core.send({
      kind: 'OutlineScrolled',
      scrolled_from_top: top > 0,
      top_visible_index: BigInt(topVisible),
      rendered_start: BigInt(shown[0]?.index ?? 0),
      rendered_end: BigInt((shown[shown.length - 1]?.index ?? -1) + 1),
    });
  };

  const request = outline?.focus_request ?? null;

  return (
    <app-outline>
      <cdk-virtual-scroll-viewport
        ref={viewport}
        className="outline-viewport"
        onScroll={event => scrolled(event.currentTarget)}
      >
        {header !== undefined && (
          <div ref={headerBox} className="outline-header">
            {header}
          </div>
        )}
        <div
          className="cdk-virtual-scroll-content-wrapper"
          style={{ paddingTop: `${padTop}px`, paddingBottom: `${padBottom}px` }}
        >
          {drawn.map(item => {
            const row = rows[item.index];
            return (
              <div
                key={item.key}
                className="outline-row"
                data-row-id={row.item.id}
                data-index={item.index}
                style={
                  item === apart
                    ? {
                        position: 'absolute',
                        top: `${item.start - margin}px`,
                        left: 0,
                      }
                    : undefined
                }
                ref={virtualizer.measureElement}
                onWheel={event => {
                  if (event.shiftKey) {
                    core.send({
                      kind: 'ZoomStep',
                      item_id: row.item.id,
                      up: event.deltaY < 0,
                    });
                  }
                }}
              >
                {row.date_header !== null && (
                  <div className="date-header">{row.date_header}</div>
                )}
                <OutlineItem
                  row={row}
                  request={row.is_editing ? request : null}
                />
              </div>
            );
          })}
        </div>
        {footer !== undefined && <div className="outline-footer">{footer}</div>}
      </cdk-virtual-scroll-viewport>
      <WikiSuggestions />
    </app-outline>
  );
}

/** `indexes` with `index` among them in its order, unless it is -1 or there already. */
function withIndex(indexes: number[], index: number): number[] {
  if (index < 0 || indexes.includes(index)) {
    return indexes;
  }
  return [...indexes, index].sort((a, b) => a - b);
}

/**
 * The drawn row of `index` when it is apart from the rest, with no drawn row beside it: it is
 * placed where it is in the list, as the paddings stand for the rows around it.
 */
function apartFrom(
  drawn: readonly VirtualItem[],
  index: number,
): VirtualItem | undefined {
  const kept = drawn.find(item => item.index === index);
  const joined = drawn.some(item => Math.abs(item.index - index) === 1);
  return kept !== undefined && !joined && drawn.length > 1 ? kept : undefined;
}

/** Where a row is in the list, from its top to its bottom. */
interface RowBox {
  readonly start: number;
  readonly end: number;
}

/** The ids of the first and the last row seen, or null on a page with none. */
interface Seen {
  readonly first: string | null;
  readonly last: string | null;
}

/**
 * Where the list scrolls to show `box` whole, from `top` with `height` shown: where it is,
 * when the box is seen whole; the top of the box at the top of the list, when the box is above
 * or taller than the list; and its bottom at the bottom, when it is below.
 */
function scrollToShow(box: RowBox, top: number, height: number): number {
  const tall = box.end - box.start > height;
  if (box.start < top || tall) {
    return box.start;
  }
  return box.end > top + height ? box.end - height : top;
}

/** Whether an event comes from the confirm dialog, which answers its own keys and clicks. */
function inDialog(event: Event): boolean {
  return (
    event.target instanceof Element &&
    event.target.closest('.confirm-overlay') !== null
  );
}

/**
 * The boxes that take the keys while they are open: the menus, the properties of an item and
 * the dialogs. Each box carries the mark `data-takes-keys` on its outer element; a key goes to
 * it, and not to the outline (#1838).
 */
const OPEN_BOXES = '[data-takes-keys]';

/** Whether Enter or Space presses `target`, as Enter follows a link and Space ticks a checkbox. */
function pressedBy(event: KeyboardEvent): boolean {
  const target = event.target;
  if (!(target instanceof Element)) {
    return false;
  }
  if (event.key === 'Enter') {
    return target.matches(
      'button, a[href], summary, input:is([type=button], [type=submit], [type=reset], [type=image])',
    );
  }
  if (event.key === ' ') {
    return target.matches(
      'button, summary, input:is([type=button], [type=submit], [type=reset], [type=image], [type=checkbox], [type=radio])',
    );
  }
  return false;
}

/** The fields that a key types into. */
function isTextField(target: EventTarget | null): boolean {
  if (target instanceof HTMLInputElement) {
    return !['button', 'checkbox', 'radio', 'reset', 'submit'].includes(
      target.type,
    );
  }
  return (
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/**
 * Whether a key is the outline's, from where it was pressed: of a selection, or of the page with
 * nothing selected or edited (#1838). From the page, and from a button or a checkbox that has
 * the focus, as after a click on it. Not from a field that the key types into, nor from or while
 * a menu or a dialog is open, and not Enter or Space where it presses what has the focus. Both
 * the selection and the page ask this one place.
 */
function isOutlineKey(event: KeyboardEvent): boolean {
  const target = event.target;
  // From the box too, when it took itself away on this key before the key reached the page, as
  // the confirm dialog on Escape
  const fromBox = target instanceof Element && target.closest(OPEN_BOXES);
  if (fromBox || document.querySelector(OPEN_BOXES) !== null) {
    return false;
  }
  if (target === document.body) {
    return true;
  }
  return !isTextField(target) && !pressedBy(event);
}

/**
 * The keys of the outline, and the clicks of the whole page while items are selected. With
 * nothing selected, a key goes to the core with the rows seen, and the core says what it does
 * there: Down and Up select a row, PageDown and PageUp scroll, Undo and Redo undo and redo
 * (#1836, #1838).
 */
function useSelectionKeys(
  core: Core,
  selecting: boolean,
  seen: () => Seen,
): void {
  useEffect(() => {
    const pressed = (event: KeyboardEvent) => {
      if (!isOutlineKey(event)) {
        return;
      }
      const chord = chordOf(event);
      if (chord === null) {
        return;
      }
      // As the core has it now: a key right after Escape selected the edited item comes
      // before the outline is drawn again
      const selected = core.current().panels.Outline?.selection_mode ?? false;
      // The copy of a selection; with nothing selected, Ctrl+C is the browser's
      if (selected && isCopy(event)) {
        core.beginCopy();
      }
      const { first, last } = seen();
      const taken = core.press(
        selected
          ? { kind: 'InSelection', chord }
          : { kind: 'OnPage', chord, first_seen: first, last_seen: last },
      );
      if (taken) {
        event.preventDefault();
      }
    };
    document.addEventListener('keydown', pressed);
    if (!selecting) {
      return () => document.removeEventListener('keydown', pressed);
    }
    const clicked = (event: MouseEvent) => {
      if (!inDialog(event)) {
        core.send({ kind: 'SelectionClickOutside' });
      }
    };
    const copied = (event: ClipboardEvent) => {
      event.preventDefault();
      core.beginCopy();
      const key = event.type === 'cut' ? 'x' : 'c';
      core.press({
        kind: 'InSelection',
        chord: {
          key: { kind: 'Letter', value: key },
          shift: false,
          ctrl: true,
          alt: false,
          cmd: false,
        },
      });
    };
    document.addEventListener('click', clicked);
    document.addEventListener('copy', copied);
    document.addEventListener('cut', copied);
    return () => {
      document.removeEventListener('keydown', pressed);
      document.removeEventListener('click', clicked);
      document.removeEventListener('copy', copied);
      document.removeEventListener('cut', copied);
    };
    // `seen` reads the list and the rows at the key, so the one of the first drawing serves
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [core, selecting]);
}

/** Ctrl or Command with C or X, which write the clipboard. */
function isCopy(event: KeyboardEvent): boolean {
  return (
    (event.ctrlKey || event.metaKey) &&
    ['c', 'x'].includes(event.key.toLowerCase())
  );
}

declare module 'react' {
  // eslint-disable-next-line @typescript-eslint/no-namespace
  namespace JSX {
    interface IntrinsicElements {
      'app-outline': React.DetailedHTMLProps<
        React.HTMLAttributes<HTMLElement>,
        HTMLElement
      >;
      'cdk-virtual-scroll-viewport': React.DetailedHTMLProps<
        React.HTMLAttributes<HTMLElement>,
        HTMLElement
      >;
    }
  }
}

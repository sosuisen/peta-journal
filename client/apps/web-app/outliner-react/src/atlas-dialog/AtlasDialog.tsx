import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from 'react';
import './atlas-dialog.css';

// The dialog of a text of an atlas: the Edit of a card, a group or a callout, Add Card, Add
// Callout, and View Text on a canvas that is not editable. It reads nothing of the app: what it
// shows and what it does come in through its props, so a page outside the app, such as a static
// site, can draw it as it is.

/**
 * `edit` changes the text; `view` only shows it, with Cancel alone; `preview` shows the Preview
 * alone, of an HTML given without its Markdown
 */
export type AtlasDialogMode = AtlasDialogProps['mode'];

/** What the text of the box becomes, with the UTF-16 place of the cursor in it */
export interface Rewritten {
  readonly text: string;
  readonly cursor: number;
}

/**
 * The page names offered for the `[[wiki link]]` the cursor is in, and what the dialog tells
 * of the typing. The app gives them from its core, as for the editor of a page.
 */
export interface LinkSuggestions {
  /** The names to show, where on the screen, and the selected one; null for none */
  readonly shown: {
    readonly titles: readonly string[];
    readonly selected: number;
    readonly x: number;
    readonly y: number;
  } | null;
  /**
   * The text of the box changed: `typedIn` when letters were typed in, not deleted or pasted.
   * Gives what the text becomes when the app rewrites it, as an opening just typed, as `[[`,
   * gets its closing; undefined when it stays as it is.
   */
  changed(box: HTMLTextAreaElement, typedIn: boolean): Rewritten | undefined;
  /** The cursor of the box is somewhere else, or its text is another */
  moved(box: HTMLTextAreaElement): void;
  /**
   * An arrow moves the selected name, Escape closes the names, and Enter puts the selected
   * name into the link the cursor is in: it gives what the text becomes then.
   */
  key(key: 'ArrowUp' | 'ArrowDown' | 'Escape' | 'Enter'): Rewritten | undefined;
  /**
   * The text with `title` put into the link at the UTF-16 place `cursor`, and the UTF-16
   * place after it; undefined outside a link.
   */
  picked(
    text: string,
    cursor: number,
    title: string,
  ): { readonly text: string; readonly cursor: number } | undefined;
  /** The names are done with: after a pick, and when the dialog goes */
  close(): void;
}

/** What every form of the dialog takes */
interface SharedProps {
  readonly name: string;
  /** What the Preview does to its HTML once drawn, as sizing its images */
  readonly drawn?: (content: HTMLElement) => void;
  /** Cancel, Escape and a press beside the dialog */
  readonly onCancel: () => void;
}

/** A color a card can take: the name its legend shows, and its value as `#RRGGBB` */
export interface AtlasColor {
  readonly name: string;
  readonly value: string;
}

/** The colors offered for a card, in their order, and the value of the one to start at */
export interface AtlasColors {
  readonly offered: readonly AtlasColor[];
  readonly picked: string;
}

/** The dialog of a Markdown, to edit or to view, with a Preview drawn from it */
export interface AtlasTextDialogProps extends SharedProps {
  readonly mode: 'edit' | 'view';
  /** The Markdown of the text */
  readonly text: string;
  /**
   * The side of a group title or of the bubble of a callout to start at, picked in the edit
   * mode; null or absent for a card, which has none. The view mode shows no side.
   */
  readonly side?: string | null;
  /**
   * The colors a card can take, picked in the edit mode; null or absent for none to pick, as
   * for a group, a callout and a card that takes no color.
   */
  readonly colors?: AtlasColors | null;
  /** The HTML the Preview draws for a text, as the body of a page is drawn */
  readonly previewHtml: (text: string) => string;
  /** The page names for `[[`, in the edit mode; none offers no names */
  readonly links?: LinkSuggestions;
  /**
   * OK of the edit mode, with the side picked (null without one), the text, and the value of
   * the color picked (null without colors)
   */
  readonly onOk?: (
    side: string | null,
    text: string,
    color: string | null,
  ) => void;
}

/**
 * The dialog of a Preview alone, for a page that must not be given the Markdown, as a static
 * site: no text, no tabs and nothing to OK.
 */
export interface AtlasPreviewDialogProps extends SharedProps {
  readonly mode: 'preview';
  /** The HTML the Preview draws */
  readonly html: string;
  readonly text?: never;
  readonly side?: never;
  readonly colors?: never;
  readonly previewHtml?: never;
  readonly links?: never;
  readonly onOk?: never;
}

/** The dialog by its mode: nothing of one form can be given to the other */
export type AtlasDialogProps = AtlasTextDialogProps | AtlasPreviewDialogProps;

/** The sides a group title or a bubble can take, as the core stores them, with their names */
const SIDES = [
  ['top', 'Top'],
  ['bottom', 'Bottom'],
  ['left', 'Left'],
  ['right', 'Right'],
] as const;

/** The dialog of a text of an atlas, in the form of its mode */
export default function AtlasDialog(props: AtlasDialogProps) {
  return props.mode === 'preview' ? (
    <PreviewDialog {...props} />
  ) : (
    <TextDialog {...props} />
  );
}

/** The dialog of a Preview alone: the name, the HTML drawn, and Cancel */
function PreviewDialog({
  name,
  html,
  drawn,
  onCancel,
}: AtlasPreviewDialogProps) {
  return (
    <Frame
      name={name}
      onCancel={onCancel}
      onKeyDown={event => {
        if (event.key === 'Escape') {
          event.preventDefault();
          onCancel();
        }
      }}
    >
      <Preview html={html} drawn={drawn} alone />
    </Frame>
  );
}

/**
 * The dialog takes the focus as it opens, so that the keys reach it with no box to hold them;
 * a form with a box moves the focus on to it. Out of the order of Tab, as it is no control.
 * A function of its own, called once by its ref, not on each drawing.
 */
const focus = (dialog: HTMLDivElement | null) => dialog?.focus();

/**
 * What every form of the dialog is drawn in: the overlay, whose press beside the dialog is
 * Cancel, the name, what the form shows, and the buttons: Cancel, and OK when there is one.
 */
function Frame({
  name,
  onKeyDown,
  onOk,
  onCancel,
  children,
}: {
  readonly name: string;
  readonly onKeyDown: (event: ReactKeyboardEvent) => void;
  readonly onOk?: () => void;
  readonly onCancel: () => void;
  readonly children: ReactNode;
}) {
  return (
    <div
      className="atlas-dialog-overlay"
      onMouseDown={event => {
        if (event.target === event.currentTarget) {
          onCancel();
        }
      }}
      onKeyDown={onKeyDown}
    >
      <div
        ref={focus}
        tabIndex={-1}
        className="atlas-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="atlas-dialog-name"
      >
        <div id="atlas-dialog-name" className="atlas-dialog-name">
          {name}
        </div>
        {children}
        <div className="atlas-dialog-buttons">
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
          {onOk !== undefined && (
            <button type="button" className="atlas-dialog-ok" onClick={onOk}>
              OK
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/**
 * The dialog of a text: the Markdown in a box of several lines, and a Preview that draws it.
 * Enter breaks the line. OK, or Ctrl or Command with Enter, gives the side and the text to
 * onOk; Cancel, Escape and a press beside the dialog call onCancel, as the confirm dialog of
 * the page closes on Escape.
 */
function TextDialog({
  name,
  mode,
  text: start,
  side: startSide,
  colors,
  previewHtml,
  drawn,
  links,
  onOk,
  onCancel,
}: AtlasTextDialogProps) {
  const editing = mode === 'edit';
  const [text, setText] = useState(start);
  const [side, setSide] = useState(editing ? (startSide ?? null) : null);
  const [color, setColor] = useState(colors?.picked);
  const [previewing, setPreviewing] = useState(false);
  // Where the cursor goes when the box comes back: the end, or after a picked name
  const cursor = useRef(start.length);
  const input = useRef<HTMLTextAreaElement>(null);
  const shown = editing ? (links?.shown ?? null) : null;

  useLayoutEffect(() => {
    const box = input.current;
    if (box !== null) {
      box.focus();
      box.setSelectionRange(cursor.current, cursor.current);
    }
  }, [previewing, text]);

  // The names go with the dialog, whichever links it was last given
  const latest = useRef(links);
  useEffect(() => {
    latest.current = links;
  });
  useEffect(() => () => latest.current?.close(), []);

  const ok = () => {
    if (editing) {
      onOk?.(side, text, color ?? null);
    }
  };
  /** The box takes the text as it was rewritten, with its cursor */
  const take = (rewritten: Rewritten | undefined) => {
    if (rewritten !== undefined) {
      cursor.current = rewritten.cursor;
      setText(rewritten.text);
    }
  };
  const pick = (title: string) => {
    const box = input.current;
    const picked =
      box === null ? undefined : links?.picked(text, box.selectionStart, title);
    links?.close();
    take(picked);
  };
  const pressed = (event: ReactKeyboardEvent) => {
    const composing = event.nativeEvent.isComposing;
    if (shown !== null && shown.titles.length > 0 && !composing) {
      if (
        event.key === 'ArrowUp' ||
        event.key === 'ArrowDown' ||
        event.key === 'Escape'
      ) {
        event.preventDefault();
        event.stopPropagation();
        links?.key(event.key);
        return;
      }
      if (event.key === 'Enter' && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        take(links?.key('Enter'));
        return;
      }
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      onCancel();
    } else if (
      event.key === 'Enter' &&
      (event.ctrlKey || event.metaKey) &&
      !composing
    ) {
      event.preventDefault();
      ok();
    }
  };

  return (
    <Frame
      name={name}
      onKeyDown={pressed}
      onOk={editing ? ok : undefined}
      onCancel={onCancel}
    >
      <div className="atlas-dialog-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={!previewing}
          onClick={() => setPreviewing(false)}
        >
          {editing ? 'Edit' : 'Text'}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={previewing}
          onClick={() => setPreviewing(true)}
        >
          Preview
        </button>
      </div>
      {previewing ? (
        <Preview html={previewHtml(text)} drawn={drawn} />
      ) : (
        <textarea
          ref={input}
          className="atlas-dialog-text"
          placeholder={editing ? 'Text' : undefined}
          readOnly={!editing}
          value={text}
          onChange={event => {
            const box = event.target;
            const typedIn =
              (event.nativeEvent as InputEvent).inputType === 'insertText';
            const rewritten = links?.changed(box, typedIn);
            cursor.current = rewritten?.cursor ?? box.selectionStart;
            setText(rewritten?.text ?? box.value);
            links?.moved(box);
          }}
          onSelect={event => {
            cursor.current = event.currentTarget.selectionStart;
            links?.moved(event.currentTarget);
          }}
        />
      )}
      {shown !== null && shown.titles.length > 0 && !previewing && (
        <div
          className="atlas-dialog-suggestions"
          style={{ left: `${shown.x}px`, top: `${shown.y}px` }}
        >
          {/* A name holds no state, so its place is key enough: two may be alike */}
          {shown.titles.map((title, i) => (
            <div
              key={i}
              className={
                i === shown.selected
                  ? 'atlas-dialog-suggestion selected'
                  : 'atlas-dialog-suggestion'
              }
              onMouseDown={event => {
                // The box keeps the focus and its cursor
                event.preventDefault();
                event.stopPropagation();
                pick(title);
              }}
            >
              {title}
            </div>
          ))}
        </div>
      )}
      {colors != null && (
        <div
          className="atlas-dialog-colors"
          role="radiogroup"
          aria-label="Color"
        >
          {colors.offered.map(({ name, value }) => (
            <label key={value}>
              <input
                type="radio"
                name="atlas-dialog-color"
                checked={color === value}
                onChange={() => setColor(value)}
              />
              <span
                className="atlas-dialog-swatch"
                style={{ backgroundColor: value }}
              />
              {name}
            </label>
          ))}
        </div>
      )}
      {side !== null && (
        <div className="atlas-dialog-sides" role="radiogroup">
          {SIDES.map(([value, label]) => (
            <label key={value}>
              <input
                type="radio"
                name="atlas-dialog-side"
                checked={side === value}
                onChange={() => setSide(value)}
              />
              {label}
            </label>
          ))}
        </div>
      )}
    </Frame>
  );
}

/**
 * The HTML drawn as the body of a row of a page: inside `app-item-view` and `.item-content`,
 * which the stylesheet of the page body styles. Its links open nothing here, but for a
 * Preview `alone`, whose links are plain links of HTML that the browser follows.
 */
function Preview({
  html,
  drawn,
  alone = false,
}: {
  readonly html: string;
  readonly drawn?: (content: HTMLElement) => void;
  /** Without tabs: the Preview is no panel of one, and takes no click from its links */
  readonly alone?: boolean;
}) {
  const content = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    drawn?.(content.current as HTMLDivElement);
  }, [html, drawn]);
  return (
    <div className="atlas-dialog-preview" role={alone ? undefined : 'tabpanel'}>
      <app-item-view>
        <div
          ref={content}
          className="item-content"
          onClick={alone ? undefined : event => event.preventDefault()}
          dangerouslySetInnerHTML={{ __html: html }}
        />
      </app-item-view>
    </div>
  );
}

declare module 'react' {
  // eslint-disable-next-line @typescript-eslint/no-namespace
  namespace JSX {
    interface IntrinsicElements {
      'app-item-view': React.DetailedHTMLProps<
        React.HTMLAttributes<HTMLElement>,
        HTMLElement
      >;
    }
  }
}

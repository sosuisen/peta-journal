import { DeferredKey } from './border/peta-types';
import type { Asked, Core } from './core';
import { checkWikiLink } from './WikiSuggestions';
import { focusWithoutScroll, isImeComposing } from './dom';
import { autoResize } from './layout';

/**
 * The operations of the screen that only the shell can do (ADR 080): the focus of an editor,
 * the scroll to an item, and the confirm of a deletion. Wasm does the rest with `window`.
 */
export class AskedOps {
  /** Scrolls the outline to an item; the outline sets it while it is on screen. */
  scroller: ((itemId: string, smooth: boolean) => void) | null = null;
  /** The confirm that waits for an answer: its number and its message. */
  private confirm: { readonly id: number; readonly message: string } | null =
    null;
  private readonly listeners = new Set<() => void>();
  private core: Core | null = null;
  /** True while the held keys play into an editor: a key it presses is not held again. */
  private replaying = false;

  /** The core that the answers go to. Set once, right after the core is made. */
  answerTo(core: Core): void {
    this.core = core;
  }

  /** The core asks only after it is made, so the core is always given by then. */
  private get answering(): Core {
    if (this.core === null) {
      throw new Error('answerTo is not called before the core asks');
    }
    return this.core;
  }

  readonly take = (asked: Asked): void => {
    const { id, op } = asked;
    switch (op.kind) {
      case 'FocusEditor':
        // After the render: the editor may come in this very change of the screen
        setTimeout(() => this.focusEditor(id, op.item_id, op.replay_keys), 0);
        break;
      case 'ScrollToItem':
        // A notice: the core waits for no answer
        this.scroller?.(op.item_id, op.smooth);
        break;
      case 'ConfirmDestructive':
        this.confirm = { id, message: op.value };
        this.changed();
        break;
      default:
        console.error('An operation the web shell does not do', op);
    }
  };

  /**
   * Focuses the editor, and answers once its field took the keyboard, at its `focus` event
   * (ADR 104, decision 2). The core holds the keys until then (ADR 087). An editor that is not
   * on the screen is answered at once, or the core would hold the keys for ever.
   */
  private focusEditor(
    id: number,
    itemId: string | null,
    keys: readonly DeferredKey[],
  ): void {
    const selector =
      itemId === null
        ? 'app-item-editor textarea'
        : `#item-editor-${CSS.escape(itemId)}`;
    const editor = document.querySelector<HTMLTextAreaElement>(selector);
    const answer = () => this.answering.resolve(id, { kind: 'Done' });
    if (editor === null) {
      answer();
      return;
    }
    const taken = () => {
      autoResize(editor);
      if (itemId === null) {
        answer();
      } else {
        this.replay(editor, itemId, keys, answer);
      }
    };
    // A field that has the keyboard already gets no focus event
    if (document.activeElement === editor) {
      taken();
      return;
    }
    editor.addEventListener('focus', taken, { once: true });
    focusWithoutScroll(editor);
  }

  /**
   * Plays the held keys into the editor, and answers the order. The core says what each key
   * does there: a letter goes into the text, a key that deletes or moves does that, and any
   * other key is pressed. The answer comes after the keys that only the field takes (ADR 104,
   * decision 2), and before the first pressed key: that key goes to the core, which may start
   * to hold keys for another editor, and the keys after it then belong to that editor.
   */
  private replay(
    editor: HTMLTextAreaElement,
    itemId: string,
    keys: readonly DeferredKey[],
    answer: () => void,
  ): void {
    const core = this.answering;
    const changed = () => {
      core.typed({ kind: 'Changed', item_id: itemId, body: editor.value });
      autoResize(editor);
      checkWikiLink(core, itemId, editor);
    };
    const holding = () =>
      core.current().panels.Outline?.key_relay_holding === true;
    // Whether the core held keys right after the answer; null before the answer. A hold that
    // is there then is for a later order: the keys were pressed before that move, and are this
    // editor's
    let holdingAtAnswer: boolean | null = null;
    this.replaying = true;
    try {
      for (const key of keys) {
        // A played Enter holds the keys again: those after it belong to the item it makes
        if (holdingAtAnswer === false && holding()) {
          core.send({ kind: 'KeyHeld', value: key });
          continue;
        }
        const replay = core.replayOf(
          key,
          editor.value,
          editor.selectionStart,
          editor.selectionEnd,
        );
        switch (replay.kind) {
          case 'Type':
            editor.setRangeText(
              replay.value,
              editor.selectionStart,
              editor.selectionEnd,
              'end',
            );
            changed();
            break;
          case 'Delete':
            editor.setRangeText(
              '',
              Number(replay.from),
              Number(replay.to),
              'end',
            );
            changed();
            break;
          case 'MoveTo':
            editor.setSelectionRange(
              Number(replay.value),
              Number(replay.value),
            );
            break;
          case 'Press':
            if (holdingAtAnswer === null) {
              answer();
              holdingAtAnswer = holding();
            }
            editor.dispatchEvent(
              new KeyboardEvent('keydown', {
                key: key.key,
                code: key.code,
                shiftKey: key.shift_key,
                ctrlKey: key.ctrl_key,
                altKey: key.alt_key,
                metaKey: key.meta_key,
                bubbles: true,
                cancelable: true,
              }),
            );
            break;
        }
      }
    } finally {
      this.replaying = false;
    }
    if (holdingAtAnswer === null) {
      answer();
    }
  }

  /**
   * Gives the core a key pressed while it holds keys (ADR 087, ADR 104 decision 3), on the
   * field of any item or on the page: the field that has the keyboard may be of a row put at
   * another place, or of the item before an Enter. It is the one place where the shell holds keys. Ctrl and Command
   * keys are not held: they cannot be played again. Nor is a key that the shell plays itself,
   * or it would go back to the core again and again. Says whether it held the key.
   */
  holdKey(event: KeyboardEvent): boolean {
    const core = this.answering;
    if (
      this.replaying ||
      event.ctrlKey ||
      event.metaKey ||
      isImeComposing(event) ||
      !forAnEditor(event.target) ||
      core.current().panels.Outline?.key_relay_holding !== true
    ) {
      return false;
    }
    event.preventDefault();
    event.stopPropagation();
    core.send({ kind: 'KeyHeld', value: deferredKey(event) });
    return true;
  }

  /** The message of the confirm that waits for an answer. */
  readonly confirmMessage = (): string | null => this.confirm?.message ?? null;

  answerConfirm(yes: boolean): void {
    const confirm = this.confirm;
    if (confirm === null) {
      return;
    }
    this.confirm = null;
    this.changed();
    this.answering.resolve(confirm.id, { kind: 'Bool', value: yes });
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private changed(): void {
    for (const listener of this.listeners) {
      listener();
    }
  }
}

/**
 * True when a key pressed on `target` is for an editor: on the field of an item, or on the page
 * with nothing focused. A key of another control, as a button of the confirm, is its own.
 */
function forAnEditor(target: EventTarget | null): boolean {
  return (
    target === document.body ||
    (target instanceof HTMLTextAreaElement &&
      target.closest('app-item-editor') !== null)
  );
}

/** A key as the core keeps it. */
export function deferredKey(event: KeyboardEvent): DeferredKey {
  return new DeferredKey(
    event.key,
    event.code,
    event.shiftKey,
    event.ctrlKey,
    event.altKey,
    event.metaKey,
  );
}

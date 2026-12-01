import { useCore, usePanel } from './context';
import type { Core } from './core';
import { charsOfUtf16 } from './dom';
import { caretRect } from './layout';

/**
 * Tells the core the text and the cursor of the editor. The core finds the `[[wiki link]]`
 * the cursor is in, searches the page names, and closes the popup when it is in none. Once it
 * has found a link, it is told the place of the caret on the screen too, for the popup: the
 * caret is measured only then, not at each key.
 */
export function checkWikiLink(
  core: Core,
  itemId: string,
  el: HTMLTextAreaElement,
): void {
  const start = el.selectionStart;
  const cursor = BigInt(charsOfUtf16(el.value, start));
  core.send({
    kind: 'WikiQuery',
    item_id: itemId,
    context: { kind: 'Editor', text: el.value, cursor },
  });
  if (core.current().panels.Outline?.wiki.item_id === itemId) {
    const { x, bottom } = caretRect(el, start);
    core.send({
      kind: 'WikiQuery',
      item_id: itemId,
      context: { kind: 'Caret', x, y: bottom },
    });
  }
}

/** The popup with the page names that match the text typed inside a `[[wiki link]]`. */
export default function WikiSuggestions() {
  const core = useCore();
  const wiki = usePanel('Outline')?.wiki;
  if (wiki === undefined || wiki.suggestions.length === 0) {
    return null;
  }
  const selected = Number(wiki.selected_index);
  return (
    <app-wiki-suggestions>
      <div
        className="wiki-suggestions"
        style={{ left: `${wiki.x}px`, top: `${wiki.y}px` }}
      >
        {wiki.suggestions.map((title, i) => (
          <div
            key={`${i}:${title}`}
            className={
              i === selected
                ? 'wiki-suggestion-item selected'
                : 'wiki-suggestion-item'
            }
            onMouseDown={event => {
              // The editor keeps the focus: a blur would end the edit
              event.preventDefault();
              event.stopPropagation();
              core.send({ kind: 'WikiPick', title });
            }}
          >
            {title}
          </div>
        ))}
      </div>
    </app-wiki-suggestions>
  );
}

declare module 'react' {
  // eslint-disable-next-line @typescript-eslint/no-namespace
  namespace JSX {
    interface IntrinsicElements {
      'app-wiki-suggestions': React.DetailedHTMLProps<
        React.HTMLAttributes<HTMLElement>,
        HTMLElement
      >;
    }
  }
}

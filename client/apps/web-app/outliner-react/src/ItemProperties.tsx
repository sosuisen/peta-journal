import { Fragment } from 'react';
import type { Row } from './border/peta-types';
import { useClosesOnOutside } from './menu';

/**
 * The properties of an item, as the core has them, to read only: each key with its value, or
 * each value of a list apart. It opens where the menu of the item was, and closes on its
 * button, on Escape and on a press outside it.
 */
export function ItemProperties({
  row,
  at,
  close,
}: {
  readonly row: Row;
  /** Where it opens, from the top left of the item */
  readonly at: { readonly x: number; readonly y: number };
  readonly close: () => void;
}) {
  useClosesOnOutside('.item-properties', close);
  const properties = row.item.properties;
  return (
    <div
      className="item-properties"
      data-takes-keys=""
      style={{ left: `${at.x}px`, top: `${at.y}px` }}
    >
      {properties.size === 0 && <p>No properties</p>}
      <dl>
        {[...properties].map(([key, value]) => (
          <Fragment key={key}>
            <dt>{key}</dt>
            <dd
              className={
                value.kind === 'List' ? 'item-property-list' : undefined
              }
            >
              {(value.kind === 'Text' ? [value.value] : value.value).map(
                (part, i) => (
                  <span key={i} className="item-property-value">
                    {part}
                  </span>
                ),
              )}
            </dd>
          </Fragment>
        ))}
      </dl>
      <button type="button" onClick={close}>
        Close
      </button>
    </div>
  );
}

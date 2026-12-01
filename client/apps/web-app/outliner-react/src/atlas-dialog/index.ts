// The dialog of a text of an atlas, for the app and for a page outside it. It reads React and
// the files of this folder alone; the stylesheet of the page body that its Preview needs is
// the page's own (in the app, the `app-item-view` rules of src/styles.css).
//
// A page outside the app, as a static site, copies these three files and nothing else:
// index.ts, AtlasDialog.tsx and atlas-dialog.css. Such a page has no Markdown, and opens the
// dialog in the `preview` mode with the HTML alone.
export { default as AtlasDialog } from './AtlasDialog';
export type {
  AtlasColor,
  AtlasColors,
  AtlasDialogMode,
  AtlasDialogProps,
  AtlasPreviewDialogProps,
  AtlasTextDialogProps,
  LinkSuggestions,
  Rewritten,
} from './AtlasDialog';

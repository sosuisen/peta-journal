// The global PIXI of pixi.min.js, which the pages load before atlas.js, typed by the npm package
// of the same version (8.22.0). Only the types: atlas.js reads no module, and the package is not
// loaded when it runs (#1355).
import type * as Pixi from 'pixi.js';

declare global {
  const PIXI: typeof Pixi;
  // The classes of PixiJS as types too, by the same names as their values
  namespace PIXI {
    type Application = Pixi.Application;
    type Container<C extends Pixi.ContainerChild = Pixi.ContainerChild> = Pixi.Container<C>;
    type Graphics = Pixi.Graphics;
    type GraphicsPath = Pixi.GraphicsPath;
    type Sprite = Pixi.Sprite;
    type TilingSprite = Pixi.TilingSprite;
    type Text = Pixi.Text;
    type TextStyle = Pixi.TextStyle;
    type Point = Pixi.Point;
    type Rectangle = Pixi.Rectangle;
    type Texture = Pixi.Texture;
    type FederatedPointerEvent = Pixi.FederatedPointerEvent;
    type ContainerChild = Pixi.ContainerChild;
    type PointData = Pixi.PointData;
  }
}

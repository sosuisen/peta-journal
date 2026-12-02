# swift-shared

What the two Swift apps share: the view model that the changes of the core make (ADR 076). The
core sends only what changed on the screen; `Applied.swift` keeps the whole view model from
them. The Mac app (`../stickies-mac`) and the iOS app (`../outliner-ios`) both use it.

The Android and Windows apps apply the changes in their own languages (`Applied.kt`,
`Applied.cs`). That the changes make the view model of the core is tested in Rust, in
`client-native-bridge`.

`BrowserImage.swift` makes a pasted HEIC image a PNG, or a JPEG when it has no transparency: a
browser may not show HEIC, and the web shells show the assets too (ADR 071). The iOS app gets
HEIC from Photos and the stickers of the keyboard, the Mac app from a file copied in the Finder.
Each app tests it through its own `PastedImage`.

The types that cross the border (PetaTypes) come from
`client/libs/client-native-bridge/dist/apple/swift/PetaTypes`, which the job
`client-native-bridge-apple` of `scripts/checks.mjs` publishes (ADR 101). Nothing writes into this
folder. Both apps read the types from the same place, because SwiftPM takes a package of one name
from one place only.

```sh
(cd ../../../.. && node scripts/checks.mjs run client-native-bridge-apple)   # on a Mac
swift test
../mutation-test.sh swift-shared   # the mutation tests, told of in the README of stickies-mac
```

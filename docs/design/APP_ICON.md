# App icon

The MyXterm icon is a white `>_` prompt on a blue tile: the same mark as the tile on the About screen, redrawn on
Apple's icon grid so that it sits in the macOS Dock like a native utility. This page records what Apple asks for, what
was measured on a real system, what is shipped, how to rebuild it and how to replace the design.

![The flattened Mac icon](../../packaging/icon/png/mac-1024.png)

## Goal

The owner's requirement: the icon must look natural in the macOS Dock next to Apple's own apps, not like a visitor.
That rules out custom silhouettes, full-bleed squares, badges, neon colours and flat clip-art. What is left is
deliberately plain: Apple's shape and margins, a soft top-down gradient, one glyph, the system's own lighting.

## Design

| Part | Choice | Why |
|---|---|---|
| Mark | `>_` (chevron + cursor bar), round caps, one weight | Already the app's mark (About screen, session tree). Reads as "terminal" at a glance; no letters, nothing to localise. |
| Background | Blue, `#6A8BFB` at the top to `#3549D8` at the bottom | The app's accent blue family (`#8FA6FF` in the UI). Blue separates it from Terminal (black), iTerm2 (black), Ghostty (blue ghost on dark), Warp (dark) and WezTerm (dark), which are nearly all dark tiles. |
| Glyph size | 572 of 1024 units wide (56 %), centred | About the share Mail's envelope and App Store's "A" take. Terminal's own prompt is much smaller because its icon depicts a window; ours is a symbol, not a picture of a screen. |
| Depth | Background gradient only. On macOS 26 the system adds the glass edge, highlight and shadow; in the flattened icon render.py adds a faint sheen, a top edge light and a soft glyph shadow | Apple: "let the system handle blurring and other visual effects". |
| Dark appearance | Graphite background (`#2E3240` to `#14161B`, the app's own window colour), glyph in the accent blue `#8FA6FF` | Apple: use the light icon as the basis, keep the features, make it more subdued. |
| Tinted / clear | Nothing custom: the white glyph on a plain background is what the system needs to derive them | Checked with Apple's `ictool` (see "Verified"). |

The three earlier drafts in `docs/design/logo/` (split panes, crossed chevrons, hop chain) were not used: each needs
two colours or small parts that vanish at 16 px, and none is the mark users already see in the app.

One honest weakness: a white `>_` on blue is also what PowerShell uses (on a slanted shape). On a Mac that is not
a neighbour, and the Windows build keeps its file name and tooltip; if it ever causes confusion, the background colour
is one edit away (see "Swapping the design").

## What Apple asks for (researched 2026-12-02)

Sources: Human Interface Guidelines, "App icons" (change log to 2026-10-28); "Creating your app icon using Icon
Composer" (Xcode documentation); WWDC25 sessions 220 and 361.

- **Canvas**: 1024 x 1024 px for iOS, iPadOS and macOS. Layers are **square and unmasked**; the system applies the
  rounded shape. Pre-masked layers make edges jagged and break the specular highlight.
- **Layers**: one background plus one or more foreground layers. Background should be a solid colour or gradient set
  in Icon Composer, not an imported image. Foreground layers: clearly defined edges, vector (SVG), text converted to
  outlines, no baked shadows, blurs, bevels or highlights. At most four groups.
- **Liquid Glass**: specular highlight, blur, translucency, shadow (and refraction from macOS 27) are set per group in
  Icon Composer and drawn by the system, differently per OS version.
- **Appearances**: default, dark, clear light, clear dark, tinted light, tinted dark. Icon Composer annotates
  default, dark and mono; the system derives clear and tinted from mono. Keep the same features in every appearance.
- **Simplicity**: one idea, few shapes, a simple background; avoid thin lines and sharp corners; no photos, no UI
  replicas, text only if it is the brand.
- **Format**: a layered Icon Composer file (`.icon`) is preferred. A plain bitmap still works: the system tries to
  split it into two layers itself. Xcode's `actool` compiles the `.icon` into `Assets.car` and also emits a flattened
  `.icns` for older systems.
- **The `.icon` format** is a folder: `icon.json` plus `Assets/`. Apple does not publish the JSON schema; the keys
  used here were taken from documents saved by Icon Composer and checked by loading the result in Apple's tools.

Terminal-app icons considered (only Terminal's was inspected on this machine; the others are described as commonly
shipped, from memory): Terminal (black tile, small white prompt top-left, as a window), iTerm2 (black tile,
green `$` prompt), Ghostty (dark tile, blue ghost holding a prompt), Warp (dark tile, abstract mark), WezTerm (dark
tile, letters). What the good ones share: one glyph, high contrast, no text beyond the prompt, nothing that depends
on fine detail.

## What was measured on a real system (macOS 26.6.2, Xcode's Icon Composer 1.2)

These numbers come from reading pixels, not from documentation.

| Fact | Measurement |
|---|---|
| Body on the canvas | System icons (Terminal, Finder, Mail) drawn at 1024 px: body 824 x 824 at (100, 100). Same margins as the macOS 11-15 template. |
| Shape on macOS 26 | Rounder than before: the body's corner starts 62 px in along the diagonal, against 54 px for the macOS 11-15 shape (continuous corner, radius 185.4 on the 824 body). |
| Shadow before 26 | Fitted to the system's own pre-26 `Terminal.icns`: about 10 px down, Gaussian sigma 16, black at 20 %. |
| Small sizes before 26 | Apple did not scale the template: `Terminal.icns` at 16 px has a 12 px body with 2 px margins. |
| A `.icns`-only app on macOS 26 | At large sizes the system re-masks a correctly shaped icon into the new shape and adds a glass edge. **At 16 and 32 px it puts the icon on a grey plate, shrunk** (it does this even to Apple's own old `Terminal.icns` at 16 px). |
| `Assets.car` + `CFBundleIconName` on macOS 26 | Drawn as a native layered icon at every size, no grey plate. |

The consequence: **on macOS 26 the bundle needs `Assets.car`**; the `.icns` alone is only correct before 26.

## What is shipped

Everything is generated from `packaging/icon/src/` by `packaging/icon/build.sh` and committed, so release builds need
no design tools.

| File | Use |
|---|---|
| `packaging/icon/src/background.svg`, `background-dark.svg` | Layer 1: full-bleed gradient (default, dark). |
| `packaging/icon/src/glyph.svg` | Layer 2: the `>_`, outlined, white, transparent canvas. |
| `packaging/icon/src/highlight.svg` | Layer 3: top sheen, flattened icon only. |
| `packaging/icon/src/glyph-grid12.svg`, `glyph-grid14.svg`, `glyph-grid26.svg` | The glyph redrawn heavier on a pixel grid for a 12, 14 and 26 px body (small raster sizes). |
| `packaging/icon/macos/AppIcon.icon/` | The layered Icon Composer document: gradient fill (default and dark), one glass group with `glyph.svg`, glyph recoloured in dark. Opens in Icon Composer. |
| `packaging/icon/macos/Assets.car` | `AppIcon.icon` compiled by `actool`. **macOS 26 and later.** About 1.6 MB. |
| `packaging/icon/macos/AppIcon.icns` | The flattened icon. **macOS before 26.** |
| `packaging/icon/png/mac-1024.png`, `mac-dark-1024.png` | The flattened Mac icon as PNG (README, store listings). |
| `packaging/icon/png/tile-<n>.png` | The tile without margin art or shadow, for Windows, the web and the MSIX logos (`scripts/website/icons.py` reads them). |
| `packaging/windows/myxterm.ico` | 16, 20, 24, 32, 40, 48, 64, 128, 256 px. |
| `website/favicon.ico` (16/32/48), `favicon.svg`, `apple-touch-icon.png` (180, full-bleed square) | Browser tab and iOS home screen. |

### Putting it in the macOS bundle

Copy both files into `MyXterm.app/Contents/Resources/` and set both keys in `Info.plist`:

```xml
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundleIconName</key><string>AppIcon</string>
```

`CFBundleIconName` makes macOS 26 read the layered icon from `Assets.car`; `CFBundleIconFile` is what older systems
read. The names must stay `AppIcon` (it is the name compiled into `Assets.car`).

### Sizes of the flattened icon

`AppIcon.icns` holds 16, 32, 128, 256 and 512 pt at 1x and 2x (ten images, up to 1024 px).

| Image | Body | Glyph master |
|---|---|---|
| 16 px (`icon_16x16`) | 12 px at (2, 2) | `glyph-grid12.svg` |
| 32 px (`icon_16x16@2x`) | 24 px at (4, 4) | `glyph-grid12.svg` |
| 32 px (`icon_32x32`) | 26 px at (3, 3) | `glyph-grid26.svg` |
| 64 px (`icon_32x32@2x`) | 52 px at (6, 6) | `glyph-grid26.svg` |
| 128 px and up | 824/1024 of the canvas, 100/1024 margin | `glyph.svg` |

The hinted sizes are composed at 8x and box-filtered, so the body's edges and the cursor bar land exactly on pixel
boundaries. Windows and web tiles have no grid to follow; they keep a one-sixteenth margin (a 14 px body at 16 px)
and use `glyph-grid14.svg` up to 32 px.

## Rebuilding

```sh
packaging/icon/build.sh
```

- Needs Python 3 with Pillow, and an SVG rasteriser: `rsvg-convert` on PATH, or the CairoSVG package (which needs
  libcairo, for example Homebrew's). If the Python at hand lacks them, the script creates a private venv under
  `$MYXTERM_ICON_VENV` (default `$TMPDIR/myxterm-icon-venv`) and installs Pillow and CairoSVG there. Nothing is
  installed system-wide.
- `AppIcon.icns` needs `iconutil` (macOS). `Assets.car` needs `actool` from Xcode 26 or later. Without them the script
  says so and leaves the committed file in place.
- The PNG bytes can differ between Pillow or Cairo versions, so nothing in CI compares them; review the images.
- To look at the layered icon the way Apple draws it:
  `"/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool" packaging/icon/macos/AppIcon.icon --export-image --output-file out.png --platform macOS --rendition Default --width 1024 --height 1024 --scale 1`
  (renditions: `Default`, `Dark`, `TintedLight`, `TintedDark`, `ClearLight`, `ClearDark`).

## Swapping the design

- **Colour**: edit the two stops in `src/background.svg` (and `background-dark.svg`), and the same colours in
  `macos/AppIcon.icon/icon.json` (`fill-specializations`, components 0 to 1). Run `build.sh`.
- **Glyph**: replace the path in `src/glyph.svg` (1024 canvas, outlined shapes only, no strokes or text, keep it
  inside the middle 60 %), and redraw the three `glyph-grid*.svg` files on their pixel grids. `build.sh` copies
  `glyph.svg` into the `.icon`.
- **Liquid Glass settings** (shadow, translucency, specular): open `macos/AppIcon.icon` in Icon Composer, adjust,
  save, run `build.sh` to recompile `Assets.car`. If you edit `icon.json` by hand: Icon Composer 1.2 refused the
  document ("not in the correct format") when it carried `"color-space-for-untagged-svg-colors": "srgb"`; leave that
  key out.
- **Shape or margins**: do not change them. They are Apple's, in `render.py` (`BODY`, `CORNER`, `MAC_HINTS`).

## Verified, and not

Verified on the development Mac (macOS 26.6.2, Apple silicon):

- `AppIcon.icon` loads in Apple's `ictool` and renders all six appearances; `actool` compiles it.
- A test bundle with `Assets.car` + `AppIcon.icns` + both plist keys is drawn by the system (`NSWorkspace` icon) as a
  native layered icon at 16, 32, 64, 128, 256 and 1024 px, with the same body box and corner as Terminal, Finder and Mail.
- A test bundle with only `AppIcon.icns` is re-masked correctly at large sizes and put on a grey plate at 16 and 32 px
  (the reason `Assets.car` is shipped).
- The flattened icon was compared side by side with the real Finder, Terminal, System Settings, Mail and App Store
  icons at Dock size on light and dark backgrounds, and at 16 and 32 px magnified.
- `scripts/release/msix_assets.py` writes its 40 images from the new tiles.

Not verified:

- The real `MyXterm.app` in the real Dock, Finder, Launchpad and the app switcher (the bundle is wired up separately).
- Any macOS before 26: the flattened icon follows the measured template but was not seen on such a system.
- The clear and tinted appearances on a real desktop (only `ictool` renders).
- Windows: the `.ico` in Explorer, the taskbar and Add/Remove Programs at 100 to 200 % scaling; the MSIX logos in
  the Start menu.
- Browsers: the favicon in a real tab; `apple-touch-icon.png` on an iOS home screen.
- Display P3: all colours are sRGB.

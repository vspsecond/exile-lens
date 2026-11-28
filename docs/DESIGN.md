# Exile Lens design: "Dark glass"

One look for both games (PoE 1 and PoE 2 UIs). It is a new product: the UI
should not look like Awakened PoE Trade or Exiled Exchange 2 anymore. Game
data and art stay: item / currency / gem icons, item rarity colours, the
PoE fonts for item names (`font-poe`, `font-poe-sc`) and mod text.

## Principles
- Readable over a busy game scene: dark translucent panels, high-contrast text.
- Calm: one accent colour (gold), everything else neutral; colour only for
  meaning (price up/down, errors, rarity).
- Dense but airy: compact rows, consistent 4 px spacing grid, no clutter.
- Fast: no heavy effects. `backdrop-filter` is useless (the page cannot see the
  game behind it), so "glass" = translucent fill + hairline border + subtle top
  highlight + soft shadow.

## Tokens (implement as Tailwind theme + CSS variables in one place)
| Token | Value | Use |
|---|---|---|
| `--el-bg` | `rgba(12, 14, 18, 0.86)` | panel fill |
| `--el-bg-raised` | `rgba(28, 31, 38, 0.92)` | headers, inputs, hovered rows, menus |
| `--el-bg-sunken` | `rgba(0, 0, 0, 0.28)` | table bodies, code, sliders track |
| `--el-border` | `rgba(255, 255, 255, 0.08)` | hairlines, dividers |
| `--el-border-strong` | `rgba(255, 255, 255, 0.16)` | focused inputs, active tab |
| `--el-highlight` | `inset 0 1px 0 rgba(255,255,255,0.06)` | top edge of panels |
| `--el-shadow` | `0 12px 32px rgba(0,0,0,0.45)` | floating panels |
| `--el-text` | `#E8EAED` | primary text |
| `--el-text-2` | `#A4ABB6` | secondary |
| `--el-text-3` | `#6B7280` | hints, disabled |
| `--el-accent` | `#E2B866` | gold: primary buttons, active states, focus ring, links |
| `--el-accent-ink` | `#1A1405` | text on gold |
| `--el-positive` | `#4ADE80` | price up, online |
| `--el-negative` | `#F87171` | price down, errors |
| `--el-warning` | `#FBBF24` | warnings, rate limit |
| `--el-radius` | `12px` panels, `8px` controls, `6px` chips, `999px` pills |
| font | `"Segoe UI Variable Text", "Segoe UI", Inter, system-ui, sans-serif` | UI text (system font, nothing bundled) |
| numbers | `font-variant-numeric: tabular-nums` | prices, counts, tables |

Remap the existing Tailwind `gray-*` scale to these neutrals so untouched
markup still fits; add `accent`, `positive`, `negative`, `warning` colours.
Keep other colours that carry game meaning (rarity, elemental damage, etc.).

## Components
- **Panel / widget frame**: `--el-bg`, 1px `--el-border`, radius 12, highlight +
  shadow, 12 px padding. Every overlay widget uses the same frame.
- **Title bar** (price check, settings, widget menu): 36 px, `--el-bg-raised`,
  left: small lens mark (a gold ring glyph, CSS only) + "Exile Lens" in
  `--el-text-2`, then context (league, item name); right: icon buttons
  (settings, pin, close) 28 px, round hover background, gold on active.
- **Buttons**: primary = gold fill + `--el-accent-ink`; secondary = `--el-bg-raised`
  + border; ghost = text only. Height 28 (compact) / 32. Radius 8. Visible
  focus ring `0 0 0 2px var(--el-accent)` at 60 % opacity.
- **Inputs, selects, toggles, checkboxes, radios, sliders**: `--el-bg-sunken`,
  border `--el-border`, focus `--el-border-strong` + ring; toggles/checkboxes
  gold when on.
- **Tabs / segmented controls**: pill group, active = `--el-bg-raised` +
  gold underline or gold text.
- **Tables (trade listings, bulk)**: header row `--el-text-3` uppercase 11 px
  letter-spaced; rows 28 px, zebra off, hover `--el-bg-raised`; prices bold
  tabular with the currency icon; seller online dot green; dividers hairline.
- **Price summary (top of price check)**: item icon, item name (PoE font,
  rarity colour), big price (20 px, bold, tabular) with currency icon, change %
  chip (positive/negative), confidence / listing count in `--el-text-2`.
- **Filters (stat filters)**: each filter a row with checkbox, mod text, min/max
  inputs; selected rows get a faint gold left bar (2 px).
- **Chips / tags**: radius 6, `--el-bg-raised`, 11–12 px text.
- **Menus / popovers / tooltips**: raised fill, border, shadow, radius 10.
- **Settings window**: left sidebar navigation (icons + labels, active item gold
  text + raised background), content area with section headings (14 px
  semibold) and grouped cards; same tokens.
- **Errors / empty / loading**: centred, icon + one line + secondary hint;
  loading = thin gold spinner or shimmer bar, never blocking layout jumps.
- **Scrollbars**: thin (6 px), rounded, `rgba(255,255,255,0.12)` thumb.
- **Motion**: 120–160 ms ease-out for hover/open; respect `prefers-reduced-motion`.

## Branding
- Product name in the UI: "Exile Lens" (window/page titles, title bars, about).
- About page: "Exile Lens", short description, version, "Not affiliated with
  or endorsed by Grinding Gear Games", credits to the original projects
  (Awakened PoE Trade by SnosMe, Exiled Exchange 2 by kvan7) and data sources.
- No ads, patron or support links (already removed).

## Do not change
- Behaviour, data flow, i18n keys and texts (only add keys if needed, in all
  languages with the English text as fallback), widget logic, IPC, hotkeys.
- Item/currency images, rarity colours, PoE fonts for game text.

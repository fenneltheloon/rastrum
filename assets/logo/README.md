# The Rastrum logo

A rastrum is the five-nibbed pen that rules a staff. Here rows of code run
into it, and come out as a staff. Together they draw the r of the name: the pen
is the stem, and the staff is the arm.

| Files | Use |
| --- | --- |
| `rastrum-logo-plan*` | The full wordmark, from layout to finished print. At least 420 px wide. |
| `rastrum-logo*` | The same wordmark in solid ink. |
| `rastrum-logo-short*` | With a short staff of three notes, for medium sizes. `rastrum-logo-short-plan*` has the layout. |
| `rastrum-long*` | The r alone, with the whole tune. `rastrum-long-plan*` has the layout. |
| `rastrum-logo-compact*` | One line, for headers and small sizes. |
| `rastrum-mark*` | The tool alone. |
| `rastrum-icon.svg` | The app icon. |

`-dark` is for dark backgrounds, `-mono` takes a single color, and `-paper`
brings its own background. The others are transparent.

## Accent color

The code lines and the guides take one accent color, layout blue by default:
`#2A74AD` on light backgrounds, `#7DB9E0` on dark ones and in the icon. It is
the `color` attribute of the root `<svg>`, so that is the only value to change.
In a web page that inlines the SVG, CSS can set it:

```css
svg.rastrum-logo { color: #b0352b; }
```

An `<img>` keeps the color written in the file. In the `-mono` files `color`
sets the whole logo. Ink, brass and wood stay the same with any accent.

The tune is the first line of "Simple Gifts" (Joseph Brackett, 1848). The logo
with the short staff has its first three notes.

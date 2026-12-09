# DESIGN.md

Design direction for the Uangku web app (`apps/web`). The source of identity is the
Flutter app's Airy Blue theme (`lib/core/theme/app_theme.dart`); the web app follows it
so the two clients read as one product.

**Design Read:** a signed-in personal expense tracker for one person checking where the
month's money went, in the Flutter app's Airy Blue Material language,
dial ENERGY 1 / RHYTHM 2 / MOTION 1.

- ENERGY 1: a tool opened daily to log and check spending. Calm beats loud.
- RHYTHM 2: screens share one shell, but each is composed around its own job.
- MOTION 1: hover, active, and focus states only. Nothing animates on its own.

## Palette

Light values come from the Flutter theme. One deliberate change: Flutter's primary
`#4F8CFF` with white text measures 3.22:1, below WCAG AA (4.5:1), and 2.84:1 as a bar
against its track (needs 3:1). Text-bearing fills and bars use the darker step of the
same hue, `#2563EB`. The owner can revert this; it would fail R-25.

| Token | Light | Dark | Role |
| --- | --- | --- | --- |
| `--bg` | `#F7F9FC` cool mist | `#0F1420` | page |
| `--surface` | `#FFFFFF` | `#1A2130` | cards, inputs |
| `--surface-alt` | `#EEF1F6` | `#2A3244` | bar tracks, hover |
| `--border` | `#E1E5EC` | `#2A3244` | outlines (no shadows) |
| `--text` | `#111827` | `#E5E7EB` | body |
| `--muted` | `#4B5563` | `#9CA3AF` | secondary text |
| `--action` | `#2563EB` | `#7BAAFF` | buttons, links, spend bars |
| `--on-action` | `#FFFFFF` | `#0B1F3A` | text on `--action` |
| `--selected` | `#E1ECFF` | `#244480` | current nav item background |
| `--danger` | `#DC2626` | `#FF6B6B` | over budget, destructive |
| `--pace` | `#B45309` | `#FFB84D` | the pace marker (accent) |

Measured contrast (text on its background): action on white 5.17, white on action 5.17,
muted on white 7.56, danger on bg 4.58, pace on track 4.44 (non-text, needs 3:1),
dark on-action on action 7.11, dark muted on surface 6.34, dark danger on bg 6.63.

Core colours: blue (action), neutrals, red (meaning: over budget). Accent: amber, used
only for the pace marker.

Red is a warning, not a decoration. Rows in a list never carry red buttons: removing an
item from a list is a neutral button, and deleting a transaction lives on its own page.
The one red button on a screen is the final destructive action of a detail page
("Delete transaction", "Delete list"), always behind a confirmation. Each screen has
at most one primary (blue) button for its main action; forms with several fields save
them together.

## Typography

System UI stack (`system-ui, -apple-system, Segoe UI, Roboto`). Reason: the Flutter app
uses the platform font, so the web app should look native on the same device.
Money uses `font-variant-numeric: tabular-nums` so amounts line up in lists and totals.

## Money

- Exact amounts (`formatExact`) wherever a single transaction, line, or input is shown:
  the transaction list, scanner review, shopping list lines, amount notes, and every
  money input. Rounding a ledger hides real money (Rp412.500 is not Rp413K).
- Compact amounts (`formatMoney`, K/M/B) only for summaries and charts: the dashboard,
  budget bars, analytics, and list estimates.
- Each currency keeps its own grouping, decimal mark, and minor units: `Rp1.500.000`
  with no cents, `$1,500.00`. Compact Rupiah uses the Indonesian decimal comma
  (`Rp1,23M`) so a `.` always means thousands next to exact amounts. This differs from
  the Flutter app, which shows `Rp1.23M`.
- Money inputs group digits as they are typed (`MoneyInput`); quantities stay plain
  number fields.
- A total that differs from its items is kept and explained under the field, never
  replaced by the item sum.
Headings are sentence case at normal tracking; no uppercase labels.

## Shape

Radii from the Flutter theme: cards 20px, buttons 16px, inputs 14px, chips and nav 12px.
Nothing is pill-shaped. No shadows: Flutter cards use `elevation: 0` with a 1px outline,
and the web app does the same.

## Identity motif: the pace marker

The Flutter dashboard's pacing card answers "am I spending faster than the month is
passing?". On the web, every budget bar in the current month carries a thin amber tick at
today's share of the month (day 3 of 31 sits at 9.7%). A fill that has passed the tick
means spending is ahead of pace. The same tick appears on the overall bar and on each
category bar, and nowhere else.

## Focal point per screen

- Dashboard: money left this month and what that allows per day.
- Transactions: the list itself; filters sit above it, quiet.
- Analytics: the spending chart, titled with the question it answers.
- Budgets: the limit inputs for the month shown.
- Settings: the account and display preferences.

## Copy

Plain sentence case, specific verbs ("Add transaction", "Save budget"). No em dashes.
Empty, loading, and error states say what happened and the next action.

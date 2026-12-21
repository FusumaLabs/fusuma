# Component spec

Made from `design/components.toml` by the test `design_catalog`; do not edit. Every component the toolkit exports is here, with the tokens it paints with (the same names as in `design/tokens`) and the gallery page that shows it. The values of the tokens are in the spec of each system.

## Actions

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `button` | Primary, tonal, secondary, ghost and danger looks; each has an idle, hover, pressed and disabled state, and a focus ring from `color/focus-ring`. With an icon and no label it is an icon button. | idle, hover, pressed, disabled | `button/primary-idle-bg` `button/primary-idle-border` `button/primary-idle-fg` `button/primary-hover-bg` `button/primary-hover-border` `button/primary-hover-fg` `button/primary-pressed-bg` `button/primary-pressed-border` `button/primary-pressed-fg` `button/primary-disabled-bg` `button/primary-disabled-border` `button/primary-disabled-fg` `button/secondary-idle-bg` `button/secondary-idle-border` `button/secondary-idle-fg` `button/ghost-idle-bg` `button/ghost-idle-border` `button/ghost-idle-fg` `button/radius` `size/control-height` | Buttons |
| `button_group` | Buttons joined edge to edge; each keeps the width of its label; the chosen one is filled. | - | `button/secondary-idle-bg` `button/secondary-idle-border` `button/secondary-idle-fg` `button/radius` | Buttons |
| `toggle_group` | A button group where one or more buttons are on (filled with `color/primary`). | - | `button/secondary-idle-bg` `button/secondary-idle-border` `button/secondary-idle-fg` `button/primary-idle-bg` `button/primary-idle-border` `button/primary-idle-fg` | Buttons |
| `split_button` | A primary button and, joined to it, a chevron-down icon button that opens the other choices. | - | `button/primary-idle-bg` `button/primary-idle-border` `button/primary-idle-fg` `size/control-height` | Buttons |
| `fab` | A round icon button in `color/primary`: the one thing a screen is for. | idle, hover, pressed, disabled | `color/primary` `color/on-primary` `size/elevation` | Buttons |
| `chip` | A choice that switches on and off (a filter); on it is filled with `color/primary`. | - | `color/surface` `color/border-strong` `color/primary` `color/on-primary` `text/caption` | Buttons |
| `chip_group` | Chips in a wrapping row. | - | `color/primary` `color/border-strong` | Buttons |
| `toast` | A short message that appears and goes by itself; outlined in `color/primary`. | default | `color/surface-raised` `color/primary` `radius/md` | Buttons |

## Inputs

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `text_field` | One line (or several) of editable text with a caret and a selection; the placeholder is `color/text-muted`; the outline thickens to the focus ring when it has focus. | idle, focused, disabled | `color/surface` `color/border-strong` `color/focus-ring` `color/text` `color/text-muted` `color/selection` `size/control-height` `radius/sm` | Text |
| `search_bar` | A text field in a pill with a search icon before it. | idle, focused, disabled | `color/surface` `color/border-strong` `color/text-muted` `radius/lg` | Text |
| `combobox` | A text field with a list of suggestions under it; the app filters its options. | idle, focused, disabled | `color/surface` `color/border-strong` `color/surface-raised` `color/focus-ring` | Text |
| `form_field` | A label, the control it names, and under it a hint or an error in `color/danger`. | - | `color/text` `color/text-muted` `color/danger` `text/caption` | Text |
| `select` | A field that shows the choice and opens a menu of the options; the icon is chevron-down. | idle, focused, disabled | `color/surface` `color/border-strong` `color/surface-raised` `size/control-height` | Text |
| `tag_field` | Tags as buttons with a cross that wrap, over a text field; Enter adds the typed tag, pressing a tag removes it. | - | `color/surface-raised` `radius/md` `space/md` | Pickers |
| `otp_input` | A one-time code as boxes: filled ones raised, the next one marked, the empty ones plain; typed in the field under them. | - | `color/surface` `color/surface-raised` `color/border` `radius/sm` | Pickers |
| `file_drop` | A raised card with an upload icon and what to do; sends a message when something is dropped on it. | - | `color/surface-raised` `radius/md` `space/md` | Pickers |

## Selection

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `checkbox` | A box that is on or off; on it is filled with `color/primary` with a check mark in `color/on-primary`. | off, on, disabled | `size/indicator` `color/border-strong` `color/primary` `color/on-primary` `color/text-disabled` `radius/sm` | Selection |
| `radio` | One of several; the chosen one has a dot in `color/primary`. | off, on, disabled | `size/indicator` `color/border-strong` `color/primary` | Selection |
| `switch` | An on/off track with a thumb; on the track is `color/primary`. | off, on, disabled | `size/track-height` `color/border-strong` `color/primary` `color/on-primary` | Selection |
| `slider` | A value on a track: the part up to the thumb is `color/primary`. | empty, half, full | `size/track-height` `color/border` `color/primary` `size/indicator` | Selection |
| `segmented` | Joined options where one is chosen (filled). | - | `color/surface` `color/border-strong` `color/primary` `color/on-primary` | Selection |
| `segments` | The state behind a segmented control. | - | `color/surface` `color/primary` | Selection |
| `rating` | Five stars, the first n filled in `color/warning`. | - | `color/warning` `color/border-strong` | Selection |
| `range_slider` | Two sliders, From and To, whose ends may cross while dragged (range_ordered puts them in order). | - | `color/primary` `color/border-strong` `size/track-height` `size/indicator` | Pickers |
| `swatch_picker` | The design's own colours as round swatches, the chosen one larger, with their names as chips. | - | `color/primary` `color/info` `color/success` `color/warning` `color/danger` | Pickers |

## Feedback

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `alert` | A message in a card with a bar of its tone down the side: a title and a line. | info, success, warning, danger | `color/surface` `color/danger` `color/success` `color/warning` `color/info` `radius/md` | Components |
| `dismissible_alert` | An alert with a close button. | info, success, warning, danger | `color/surface` `color/danger` `color/success` `color/warning` `color/info` | Components |
| `banner` | A solid strip of a tone with one line on it (black or white text, whichever reads). | info, success, warning, danger | `color/danger` `color/success` `color/warning` `color/info` | Components |
| `snackbar` | A line of text and the action it offers (undo, retry). | info, success, warning, danger | `color/surface-raised` `color/primary` `radius/md` | Components |
| `tag` | A short word in a pill of a tone: a status, a count. | info, success, warning, danger | `color/danger` `color/success` `color/warning` `color/info` `text/caption` | Components |
| `badge` | A small round count or dot over an icon or an avatar. | info, success, warning, danger | `color/danger` `color/primary` `color/on-primary` `text/caption` | Components |
| `icon_badge` | An icon with a badge on its corner. | - | `color/danger` `color/on-primary` | Components |
| `empty_state` | A title and a sentence, centred, when there is nothing to show. | - | `color/text` `color/text-muted` | Components |
| `skeleton` | A grey bar where something will load; still. | - | `color/border` | Components |
| `spinner` | A ring that turns while something is waiting. | - | `color/primary` `color/border` | Components |
| `progress` | A bar filled to a share; the track is `color/border-strong` so it shows on a card; dotted where the design has dots. | empty, half, full | `size/track-height` `color/border-strong` `color/primary` `decor/dots` | Components |
| `gauge` | A ring filled to a share with the value in the middle. | empty, half, full | `color/border-strong` `color/primary` `color/text` | Components |
| `loading` | A moving loading placeholder in the design's own busy look: a chase of light around the border where the design sets decor.chase_loading (Cyberdeck), a quiet shimmer band elsewhere. | - | `color/primary` `color/surface-raised` | Effects |

## Navigation

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `tab` | One tab: the chosen one has a `color/primary` bar under it. | chosen, idle, hover, pressed | `item/chosen-fg` `item/idle-fg` `item/hover-fill` `color/primary` | Navigation |
| `tab_bar` | A row of tabs on a hairline. | - | `color/border` `color/primary` | Navigation |
| `menu` | A list of choices in a card that opens over the page; the row under the pointer is `item/hover-fill`. | default | `color/surface` `color/border-strong` `radius/md` `item/hover-fill` | Navigation |
| `breadcrumbs` | The way to here: parts separated by a slash, the last is plain text. | - | `color/text-muted` `color/text` | Navigation |
| `pagination` | Page buttons with chevron arrows that stop (disabled) at the ends. | - | `color/primary` `color/border-strong` `color/text-disabled` | Navigation |
| `page_dots` | One dot per page; the current one is larger and in `color/primary`. | - | `color/primary` `color/border-strong` | Navigation |
| `carousel` | One page at a time with chevron arrows and dots under it. | - | `color/primary` `color/border-strong` | Navigation |
| `steps` | Numbered steps: done, current and still to do. | - | `color/primary` `color/success` `color/border-strong` | Navigation |
| `stepper` | A value with minus and plus buttons. | - | `color/primary` `color/border-strong` | Navigation |
| `accordion` | A heading that opens and closes what is under it. | - | `color/surface` `color/border-strong` `item/hover-fill` | Navigation |
| `hierarchy` | Groups controlled tree entries in a named hierarchy with scoped keyboard navigation. | - | - | Navigation |
| `tree_item` | One row of a tree: indented by depth, a chevron (right closed, down open) when it has children. | chosen, idle, hover, pressed | `item/chosen-fill` `item/hover-fill` `color/text-muted` | Navigation |
| `nav_row` | One row of a navigation tree, as in the sidebar of the gallery: indented by depth, a chevron when it has children, the label, and a count at the end. One press does it all. | chosen, idle, hover, pressed | `item/chosen-fill` `item/hover-fill` `color/text-muted` | Navigation |
| `top_bar` | The bar across the top: a title and actions. | - | `color/surface` `color/border` `text/title` | Navigation |
| `toolbar` | A row of tools in a raised strip. | - | `color/surface-raised` `color/border` | Navigation |
| `navigation_bar` | The bar at the bottom of a phone: destinations, the chosen one marked. | - | `color/surface` `color/primary` `color/text-muted` | Navigation |
| `navigation_rail` | The same down the side of a wide screen. | - | `color/surface` `color/primary` `color/text-muted` | Navigation |
| `item` | A row of a list: chosen, idle, hover and pressed. | chosen, idle, hover, pressed | `item/chosen-fill` `item/chosen-fg` `item/idle-fg` `item/hover-fill` `item/pressed-fill` | Navigation |
| `nav_pane` | A pane that opens and shuts on a spring and is pulled out or in by the bar beside it: it follows the hand, resists past the ends, keeps the speed of a flick and settles on the nearer end. | - | `color/surface` `color/border` | Overview |
| `nav_pane_push` | The phone's form of nav_pane: the page keeps the whole row and the pane is pushed in from the left edge, pulled out by a finger on the wide hold of its bar, or by a button, and shut by a flick back or a choice. | - | `color/surface` `color/border` | Overview |

## Data display

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `table` | Rows and columns with a header; a row on hover is `item/hover-fill`. | - | `color/surface` `color/border` `color/text` `color/text-muted` | Data |
| `timeline` | Events on a line, the last one marked. | - | `color/primary` `color/border-strong` | Data |
| `stat_card` | A number with its name and how it changed (a tag in the tone of the change). | default | `color/surface` `color/border` `color/success` `color/danger` `text/title` | Data |
| `tile` | A square card for one thing among many. | default | `color/surface` `color/border` `radius/md` | Data |
| `property_grid` | Application-owned property rows in aligned label and editor columns; the caller owns edits and state. | - | `color/text` `color/text-muted` | Data |
| `property_row` | An aligned property label and caller-supplied editor; the caller chooses when the row stacks. Use the validated, read-only or mixed-boolean row for those states. | - | `color/text` `color/text-muted` | Data |
| `key_value` | A name on the left and its value on the right. | - | `color/text` `color/text-muted` | Data |
| `code_block` | Code in the mono font, in a raised box with a small corner. | - | `color/surface-raised` `radius/sm` `font/mono` `space/md` | Data |
| `code_view` | Lines of code that live for ever, in the mono font in a raised box: a newline starts a line, the indent is kept, a long line wraps. | - | `color/surface-raised` `radius/sm` `font/mono` `space/md` | Data |
| `markdown` | Headings, bullets, fenced code and paragraphs from markdown text; no inline marks yet. | - | `text/title` `text/body` `font/mono` `color/surface-raised` | Pickers |
| `kbd` | A key cap. | - | `color/surface-raised` `color/border-strong` `font/mono` | Data |
| `avatar` | A round picture or the initials. | - | `color/primary` `color/on-primary` | Data |
| `avatar_group` | Avatars overlapped, with a +n at the end. | - | `color/primary` `color/surface` | Data |
| `image` | A picture filled and placed in a box (fit, fill, smoothing). | - | - | Data |
| `sprite` | A picture from a sheet of frames. | - | - | Data |
| `icon` | A Lucide icon in the text colour, found by name. | - | `text/icon` `color/text` | Data |
| `paragraph` | Wrapped text, optionally cut after n lines with an ellipsis. | - | `color/text` `text/body` `font/body` | Data |
| `text` | One line of text. | - | `color/text` `text/body` `font/body` | Data |
| `marks` | Flags drawn as marks. | - | `color/primary` | Data |

## Data

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `property_read_only` | Shows a labelled, non-editable property value as static text. | - | - | Data |
| `property_boolean` | Shows a controlled boolean or mixed property value with explicit set-all actions. | - | - | Data |
| `property_validated_text` | Shows a controlled property text field and associates an optional validation error with that field. | - | - | Data |

## Overlays

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `command_palette` | A dialog with a search bar over a list of commands; type to filter, press one to run it. | - | `color/surface` `color/surface-raised` `radius/md` `item/hover-fill` | Pickers |
| `side_sheet` | A panel on the left or right edge as tall as the screen, as wide as its content (at most four fifths); modal, dimmed behind. | - | `color/surface` `color/border` | Pickers |
| `dialog` | A card over a scrim that holds focus until it is closed. | default | `color/surface` `color/border-strong` `radius/md` `color/scrim` | Navigation |
| `bottom_sheet` | A card that rises from the bottom edge. | default | `color/surface` `color/border-strong` `color/scrim` | Navigation |
| `hover_card` | A card that follows the pointer (a long press on touch). | default | `color/surface-raised` `color/border-strong` `radius/md` | Navigation |
| `tooltip` | A short caption in a small panel above its anchor; it opens after the pointer has rested 400 ms and goes when it leaves. | - | `color/surface-raised` `color/border` `text/caption` | Pickers |
| `rich_tooltip` | A title and a line of detail in a panel above its anchor; opens after 600 ms. | - | `color/surface-raised` `color/border` `text/caption` | Pickers |
| `navigation_drawer` | The destinations as a rail in a sheet that slides in from the left edge; modal, dimmed behind. | - | `color/surface` `color/border` | Pickers |

## Charts

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `line_chart` | A line through the values; the axis can be log. | - | `color/primary` `color/border` `color/text-muted` | Charts |
| `area_chart` | The same with the area filled. | - | `color/primary` | Charts |
| `bar_chart` | One bar for each value. | - | `color/primary` `color/border` | Charts |

## Pickers

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `calendar` | A month of days under their weekdays; today ringed, the chosen day filled; chevron arrows change the month. | - | `color/primary` `color/on-primary` `color/text-muted` `color/border` | Pickers |
| `time_picker` | Hours and minutes with a step up and down. | - | `color/surface` `color/border-strong` `color/primary` | Pickers |

## Containers

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `card` | A box on the card colour with a hairline border; corner ticks in Cyberdeck. | default | `color/surface` `color/border` `radius/md` `decor/ticks` | Components |
| `elevated` | Children on a sheet that sits a level above the page. | default | `color/surface` `size/elevation` | Components |
| `divider` | A hairline. | - | `color/border` | Components |
| `section` | A heading over a group. | - | `color/text-muted` `text/caption` | Components |

## Layout

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `row` | Children side by side. | - | - | Foundations |
| `column` | Children one under another. | - | - | Foundations |
| `grid` | Equal or sized columns; rows are equal. | - | - | Foundations |
| `grid_tracks` | A grid from track sizes. | - | - | Foundations |
| `grid_areas` | A grid laid out by named areas. | - | - | Foundations |
| `area` | The cell of a named area. | - | - | Foundations |
| `wrap` | Children that wrap onto a new line. Inside a row it wraps at the room it has (shrink 1); shrink 0 lets it stand past its parent. | - | - | Foundations |
| `spacer` | Space that grows. | - | - | Foundations |
| `scroll` | A box that scrolls (snap, cue, padding). | - | - | Foundations |
| `scroll_x` | A row that scrolls sideways. | - | - | Foundations |
| `split_view` | Two panes with a draggable bar. | - | - | Foundations |
| `split_view_vertical` | Two panes one above the other. | - | - | Foundations |
| `splitter` | The draggable bar. | - | - | Foundations |
| `tiling` | Panes cut by bars the user moves. | - | - | Foundations |
| `virtual_list` | A long list made of the rows in view. | - | - | Foundations |
| `virtual_rows` | Rows of one height from a pool. | - | - | Foundations |
| `host_surface` | A box the host fills (a map, a video); draws nothing. | - | - | Foundations |
| `styled` | A box with a style set. | - | - | Foundations |
| `class` | A box with a style class. | - | - | Foundations |
| `named` | A box with a name for tests and assistive tech. | - | - | Foundations |

## Behaviour

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `animate` | Animates a property over time. | - | - | Interaction |
| `flipping` | Moves a box from where it was. | - | - | Interaction |
| `present` | Keeps a box while it leaves. | - | - | Interaction |
| `show` | Shows or hides a box. | - | - | Interaction |
| `draggable` | Makes a box draggable. | - | - | Interaction |
| `drop_target` | Takes a dragged box. | - | - | Interaction |
| `gestures` | Tap, long press and swipe. | - | - | Interaction |
| `each` | Builds a box for each item of a list, by key. | - | - | Interaction |
| `lazy` | Builds only when its key changes. | - | - | Interaction |
| `memo` | Builds once for a value. | - | - | Interaction |
| `imperative` | A box the app edits itself. | - | - | Interaction |
| `widget` | A custom widget. | - | - | Interaction |

## Input

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `number_stepper` | A number with minus and plus buttons that keep it in range; at an end the button does nothing. | - | `color/primary` `color/border-strong` | Pickers |

## Display

| component | look | states | tokens | page |
| --- | --- | --- | --- | --- |
| `effect` | Moving light in a block, chosen by its spec: a shimmer band (period, width, direction, strength, colour), CRT scanlines with a rolling bar, a breathing glow on the edge, a drifting aurora. A period of 0 is a still frame. | - | `color/surface` `color/surface-raised` `color/primary` `color/info` | Effects |

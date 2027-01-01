# Browser views

## One page with a list, a table and a form

Most first pages show some records and let a person add one. This whole program serves such a page:

```corvid
# src/main.cor
import "std:ui" as ui
import "std:ui" use View

type Book:
    title: String where len_between(1, 80)
    author: String where len_between(1, 80)

traces: none

calc shelf() -> List<Book>:
    return [Book("Dune", "Frank Herbert"), Book("Emma", "Jane Austen")]

server library:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        books = shelf()
        titles = ui.unordered_list(books.map(b -> ui.list_item([ui.inline_text(b.title)])))
        table = ui.table("On the shelf", ["Title", "Author"], books.map(b -> [ui.inline_text(b.title), ui.inline_text(b.author)]))
        adding = View(form_for("POST /books", "Add book"))
        return ui.page("Library", [titles, table, adding])

    route POST "/books" form Book -> html:
        return ui.page("Added", [ui.text(body.title + " by " + body.author), ui.link("Back to the shelf", "/")])
```

Run it with `corvid serve src/main.cor` and open <http://127.0.0.1:8080/>.

- `page language: "en"` says the server's pages are written in English. Each page is sent with `lang="en"`, so a screen reader reads it in the right voice. See [The language of a served page](#the-language-of-a-served-page).
- `ui.page("Library", ...)` is the whole page. Its title is the browser tab's name, and the page's heading when the content has none of its own.
- `ui.unordered_list` and `ui.table` draw the records. Each row of the table is a list of views, one per column.
- `form_for("POST /books", "Add book")` draws a field for each field of `Book`, with nothing filled in. The rule `len_between(1, 80)` makes each field required in the browser, and the server checks it again.
- The `POST /books` route reads what was sent as `body`, a `Book`. A text that breaks a rule never reaches it: the server brings the form back, holding what was typed, with a sentence under each field to fix.

Corvid's look is applied for you, in light and dark. Renaming a field of `Book` is a compile error at each line that reads it, such as `b.title` or `body.title`, and the form follows the new name by itself.

The records here live in the program. To keep what people add, put them in a table: [Your first application](21-your-first-app.md) builds the same kind of page on a database, with sign-in, an approval and a test.

The rest of this chapter is the reference. Where to look next:

- [Serve a page and an API](#serve-a-page-and-an-api): routes, how a served page looks, side panels and columns of cards.
- [Serving a form and its result](#serving-a-form-and-its-result): forms with values, forms for an action, buttons and refused forms.
- [Write a list with text and links](#write-a-list-with-text-and-links) and [Build a data table](#build-a-data-table): every option for lists and tables.
- [Package an interactive page](#package-an-interactive-page): controls that react in the browser without a round trip.
- [Displaying a streamed answer](#displaying-a-streamed-answer): a model's answer as it is written.
- [Let an assistant read part of a screen](#let-an-assistant-read-part-of-a-screen): what an assistant may see of a page.

## Preview your first web project

```sh
corvid new palette --web
cd palette
corvid check
corvid test src/main.cor
corvid serve src/main.cor --listen 127.0.0.1:8080
```

Open `http://127.0.0.1:8080/`. The page greets you and shows an AI step:
the GET route asks the `summarize` prompt and passes its answer to
`welcome_page(...)`. No model is called and no key is needed: the answer
comes from `answers/summarize.jsonl`, as in the [quickstart](02-quickstart.md),
and `corvid serve` says so when it starts. To ask a real model, set a
provider's key and `CORVID_MODEL`, and `CORVID_ANSWERS=live`.
Change the greeting and its test in `src/main.cor`, stop the preview with
Ctrl+C and start it again to see the edit. Build a distributable archive
with `corvid build src/main.cor --target web`.

After installing a component package, use a module alias such as
`import "corvid://@trial/color-picker/v1.0.0" as picker`. In a Corvid
editor, type `picker.Col` to complete exported names. Use Go to Definition
on `picker.ColorPicker` to open the installed source that matches the lock.

From the repository root, run `python -B scripts/verify_component_tooling.py --cli target/debug/corvid.exe --channel msedge` with Python Playwright and Edge installed. It exercises the locked picker with scripting enabled and disabled, then triggers a nested checkout failure, checks the reported Corvid line and retries after rebuilding the fix.

A view can be an ordinary Corvid function. Import `"std:ui"` and return a `View` to reuse a control. Pass a list of views to a container to set their order.

```corvid-fragment
# src/main.cor
import "std:ui" as ui
import "std:ui" use View
import "std:io" use io_write_text

calc search_box(initial: String) -> View:
    query = ui.text_field("Search notes", "query", initial)
    return ui.search_form([query, ui.submit("Search")])

agent main() -> Result<String, String>:
    tips = ui.disclosure("Search tips", [ui.text("Use a word from the note.")])
    html = ui.page("Notes", [search_box(""), tips])
    io_write_text("index.html", html)?
    return Ok("index.html")
```

From the project root, set `CORVID_IO_ROOT` to the directory where you want the page written, then run `corvid run --target interp src/main.cor`. Open the resulting `index.html` in a browser.

The field keeps its current text as you type. Press Enter in the field or click Search to submit a GET request to the current page with a `query` parameter. A static page reloads its initial values. The disclosure keeps its own open or closed state until navigation. Click its summary or focus it and press Space to toggle it.

To show the tips when the page first loads, use `ui.disclosure_with_initial_state("Search tips", true, [ui.text("Use a word from the note.")])`. Passing `false` starts it collapsed, like `ui.disclosure`. Readers can toggle either version with scripts disabled.

`ui.text`, `ui.text_field`, `ui.submit`, `ui.disclosure`, and `ui.page` escape their text arguments for HTML. Pass user input through those functions.

A page names itself in a top-level heading, so a screen reader can jump straight to it. When the content you pass has no `ui.h1` (and no `<h1>` in trusted markup or, for `ui.page_with_landmarks`, in the header), `ui.page` draws the title as one at the top of `<main>`. The page above shows **Notes** as its heading. A page with its own `ui.h1` gets no second one. `ui.redirect_page` is the one exception: it moves on at once and shows only its link.

Use `ui.class_group("trail-card river", children)` to give a group of views CSS classes. Pass your application stylesheet to `ui.styled_page(language, title, css, content)`. In the [trail conditions example](../../examples/trail_conditions/src/main.cor), each card sets its own `--trail-accent`. Its heading inherits the value, so the forest and river cards can share a layout and use different colors. A media query puts the same cards side by side at 42rem.

To import optional CSS, put `@import` before the style rules. The trail page embeds a small stylesheet in a data URL so it works offline. Its `screen` import sets `--trail-font` to `system-ui`. In print, or if you remove the import, `var(--trail-font, sans-serif)` selects the fallback font. For a separate stylesheet served by your site, use a rule such as `@import url("/styles/trail-font.css") screen;`.

Each trail card declares `container: trail-card / inline-size`. Inside the card, a flex column stacks the trail name above its condition. The rule `@container trail-card (min-width: 24rem)` switches that column to a row when the card's content area reaches 24rem. This lets a narrow card keep its stacked layout even on a wide screen.

The trail page uses `@media screen and (prefers-color-scheme: dark)` to set a dark background and give each card a lighter accent. The wide grid also uses a screen-only media query, so printed cards form one column at any paper width. The `@media print` rules give both cards black text and borders and use `break-inside: avoid` to keep each trail name with its condition across page breaks.

Tab to **Trail note** to see the focus outline in that card's accent color. Press Space to open the note. The browser sets the disclosure's `open` attribute, so `.trail-card details[open] > summary` makes its label bold and applies the accent. Press Space again to restore the closed style.

On screen, the open note sits below the card without moving its neighbors. The card provides the positioning context for the note, and `.trail-card:has(details[open])` raises the whole card above its closed neighbors. The list uses `isolation: isolate` to keep those stacking levels local. In print, an open note follows its summary in the normal flow.

Use `ui.trusted_markup` when you supply the HTML yourself. For example, keep a fixed heading in a trusted fragment and pass a reader's note as a separate text view. Corvid copies the fragment verbatim, so keep user input out of it. Constructing a `View` directly also treats its `html` field as trusted markup.

```corvid-fragment
calc notes_page(note: String) -> String:
    heading = ui.trusted_markup("<h1 data-topic='notes'>Field notes</h1>")
    return ui.page("Notes", [heading, ui.text(note)])
```

Use `ui.paragraph` to mix inline views in a single paragraph. Its children appear in the order you supply them. Include any spaces between words in the text itself.

Wrap important words in `ui.strong`. Pass them as `ui.inline_text` to escape the text, or include other inline views such as links.

For a multiline preview, use `ui.preformatted_text(note)`. The trail guide uses it below the **Current note** heading so that blank lines and indentation survive the trip from the text area to the preview. The browser determines the block’s writing direction from the note itself.

When a reader's note appears inline with its label, pass the note to `ui.isolated_text`. It escapes the text and wraps it in a native `bdi` element so the browser determines the note's direction independently.

```corvid-fragment
calc note_preview(note: String) -> View:
    label = ui.strong([ui.inline_text("Current note")])
    return ui.paragraph([label, ui.inline_text(": "), ui.isolated_text(note)])
```

Use `ui.query_form(path, controls)` to submit named fields to an application route with GET, and `ui.link(label, path)` to navigate there. Supply a trusted application path for each.

To give the form a landmark name, use `ui.named_query_form("Packing note preview", "/guide", [note_field, ui.submit("Preview")])`. The first argument names the whole form. Keep the field’s own label so readers can also identify the individual control.

In an interactive page, use `ui.required_combobox("Trail", "trail", "trail-options", ["River walk", "Ridge path"])` inside a native form. Type to filter suggestions, use the arrow keys to highlight one, then press Enter to accept it. Enter again submits the form. Free text is valid. Give each list a unique ID.

The [trail report](../../examples/trail_report/src/main.cor) also opens a field journal with `ui.modal_dialog("journal", "Edit notes", "Field journal", content, "Close journal")`. Give each dialog its own ID. In browsers supporting HTML button commands, opening it moves focus inside and closing it returns focus to its opener. Compose `ui.rich_text_editor("Notes", [ui.inline_text("Trail conditions")])` for a browser-editable draft with native selection, formatting and undo. Add `ui.file_drop_field("Choose or drop photos", "photos")` for a labeled multiple-file picker that also accepts drops on its label.

To show a hint when scripting is disabled, place `ui.no_script("Select Preview to reload the guide with your note.")` in the form's list of views. The server includes the escaped message in a `noscript` paragraph. The browser decides whether to display it.

When the link label includes markup, pass inline views in reading order. For example, `ui.link_with_content("#route", [ui.inline_text("Route, "), ui.abbreviation("3 km", "3 kilometres")])` makes the whole label clickable. Include any spaces between children in the text.

For an opt-in, read-only search that a compatible browser agent can discover, use `ui.agent_query_form(name, description, path, controls)`. Supply a stable unique tool name, an author-written description, and a trusted read-only GET path. The visible form and the agent use the same named fields. The user submits the form. On browsers without declarative WebMCP, the form works as a normal GET form. The server remains responsible for authorizing the request.

```corvid-fragment
calc calendar_search() -> View:
    day = ui.text_field("Day", "day", "")
    return ui.agent_query_form("find_slots", "Find available calendar slots for a day", "/slots", [day, ui.submit("Find slots")])
```

## Static view functions

A layout can give each slot a name and a `View` parameter. To fill one slot with several siblings, pass `ui.fragment(content)`. In the example below, both packing items become direct children of the list. Pass `ui.fragment([])` when there are no items.

```corvid-fragment
calc packing_list(heading: View, items: View) -> View:
    return ui.fragment([heading, ui.unordered_list([items])])

calc weekend_packing() -> View:
    items = ui.fragment([
        ui.list_item([ui.inline_text("Water")]),
        ui.list_item([ui.inline_text("Map")])
    ])
    return packing_list(ui.h2("Weekend packing"), items)
```

### Place a component's controls in another region

In the [packing actions example](../../examples/packing_actions/src/main.cor), each item creates its own checkbox with `ui.portal("packing-actions", [packed])`. The layout places `ui.portal_target("packing-actions")` in the actions section. On an interactive page, mounting each item moves its controls to that destination. Removing one item removes its checkbox from the actions section. Reattaching the item moves the same checkbox back, preserving its checked state.

Give the destination a unique HTML ID and render it in the same document or shadow root before the portal mounts. Without scripting or a matching destination, the controls appear with the item.

### Pass a browser callback and release a resource

The packing list also gives each item its own spare count. The caller chooses how a click changes that count. Declare the update in `src/events.cor`:

```corvid interp
browser callback add_pair(current: Int) -> Int:
    return current + 2
```

Import the callback in the page module and pass its binding through an ordinary typed parameter. Calling `add_pair()` creates the binding during rendering. Clicking the button runs the compiled function in the browser with that item's current count.

```corvid-fragment
import "./events" use add_pair
import "std:ui" as ui

calc spare_counter(update: ui.IntCallback) -> ui.View:
    return ui.int_state("Spare bottles", 0, [ui.callback_button("Add spares", update)])

calc packing_controls() -> ui.View:
    return spare_counter(add_pair())
```

Use `corvid build src/main.cor --target web` and serve the extracted package. To serve from the source tree, build `src/events.cor` with `--target wasm` first.

To own a resource exposed by an element, define its setup and cleanup in the same events module. A tool called from a lifecycle callback invokes the matching synchronous method on that instance. The packing page uses the native dialog methods:

```corvid interp
tool show() -> Nothing
tool close() -> Nothing

browser lifecycle open_instructions() -> Nothing:
    show()

browser lifecycle close_instructions() -> Nothing:
    close()
```

Import those two bindings and render `ui.owned_element(instructions, open_instructions(), close_instructions())`, where `instructions` is the dialog view. Removing the owner runs the cleanup on that dialog. Reattaching it runs setup again. To own a custom element's subscription, declare its subscribe and unsubscribe methods the same way. Corvid waits for the element's definition before running setup.

### Pass context across a layout

In the trail guide, the route supplies `GuideContext("/guide")` to the page. The page passes that record to the packing panel, which passes it to the note editor and the suggestions form. Both forms read `context.preview_path` for their GET action. To render the guide for a different destination, supply another record at the page call. The context belongs to that render and follows ordinary typed function arguments.

### Let the caller render a preview

The trail guide's packing panel takes a callback named `render_preview` with type `(String) -> ui.View`. The panel calls `render_preview(note)` while building the page and places the returned view below **Current note**. The guide supplies a preformatted preview to preserve line breaks. Another caller can supply a paragraph using the same panel.

```corvid-fragment
packing = packing_panel(note, context, (text: String) -> ui.text(text))
```

### Recover inside a component slot

Use `ui.recover_view` to handle a failure where the child appears. In the trail guide, `packing_preview` returns an error for an empty note. The caller renders the message under **Current note**, and the editor and footer action still use the route's context. A successful preview keeps its original formatting.

```corvid-fragment
preview = ui.recover_view(packing_preview(note), (reason: String) -> ui.text(reason))
```

The packing component returns a `Result<PackingPanel, String>`. On success, the record carries two views. The layout renders `content` inside the packing section and `footer_action` in the page footer, after the main landmark. This lets the component send its suggestions form across a layout boundary during server rendering. The form still uses the preview path from the component's context.

On failure, the layout keeps the route details and the footer's navigation link. It fills the packing section with escaped error text and supplies an empty footer action.

```corvid-fragment
panel = match packing:
    Ok(details) -> details
    Err(reason) -> PackingPanel(ui.text(reason), ui.fragment([]))
```

Run `corvid serve examples/trail_guide/src/main.cor --listen 127.0.0.1:8080` from the repository root and open `http://127.0.0.1:8080/`. The [trail guide](../../examples/trail_guide/src/main.cor) combines a navigation landmark, route marker, ordered stops, distance table and packing form. Turn off JavaScript, enter a note such as `Rain & <wind>`, and select **Preview**. The GET route renders the note as text and fills the field with the same value.

### Give the page an outline

Use `ui.h1` for the page heading, `ui.h2` for its sections, and `ui.h3`, `ui.h4`, `ui.h5`, or `ui.h6` for successively deeper subsections. Each accepts a string and escapes it, so a title such as `Maps & <trails>` appears as literal text.

```corvid-fragment
calc trail_page(title: String) -> String:
    return ui.page_in_language("en", title, [ui.h1(title), ui.h2("Equipment"), ui.text("Bring a compass.")])
```

Pass the document's primary language to `ui.page_in_language`. For example, `"en"` sets `lang="en"` on the root HTML element so readers and speech tools can identify the language of the page.

For an interactive translated screen, choose the labels in Corvid and pass the language and reading direction to `ui.localized_page`. Use logical CSS properties such as `padding-inline` to follow that direction. The event module formats units and calendar dates using the surrounding language. Supply readable fallback text for the initial HTML.

```corvid interp
import "std:ui" as ui

calc departure_summary() -> String:
    departure = ui.localized_date("2028-06-14", "١٤ يونيو ٢٠٢٨")
    stay = ui.localized_quantity(2, "day", "يومان")
    return ui.localized_page("ar-EG", "rtl", "الرحلة", "", [ui.paragraph([departure]), ui.paragraph([stay])])
```

The [trip calendar](../../examples/trip_calendar/src/main.cor) serves English at `/` and Arabic at `/ar`. Its destination field accepts composition input and keyboard selection. The selected option has a visible outline in forced colors. The list appears without animation when the reader requests reduced motion.

**Device-dependent checks (pending)**. On a device with an Arabic input method, compose a city name, commit it, and select the suggestion. With a screen reader, check pronunciation, the field label, expanded state and selected suggestion in both languages. At native browser zoom of 200% and 400%, check reading order, clipping and keyboard focus. In an OS contrast theme, inspect focus and selection. Record the device, OS, browser, assistive technology, settings and observations. The automated [Edge checks](../../scripts/verify_trip_calendar.py) exercise browser semantics, emulated media preferences, zoomed layout and composition events.

Use `ui.page_with_landmarks` when navigation or footer links belong to the whole document. It places the three lists of views in a page-level header, main region and footer, in that order.

```corvid-fragment
calc trail_guide_page() -> String:
    header = [ui.h1("Trail guide"), ui.navigation("Guide sections", [ui.link("Route", "#route")])]
    route_section = ui.section("route", "Route", [ui.text("Follow the green markers.")])
    return ui.page_with_landmarks("en", "Trail guide", header, [route_section], [ui.link("Back to route", "#route")])
```

### Give each trail stop a shareable address

Run `corvid serve examples/trail_itinerary/src/main.cor` and open `/trails/river/stops/lookout?days=2`. The route pattern `/trails/{trail}/stops/{stop}` supplies two strings. Its `query VisitPlan` declaration requires an integer named `days`. Refreshing or opening the address in a new tab supplies the same three values to the renderer.

Use `ui.navigation_page("en", title, description, content)` to put the stop name in the tab title and the visit summary in the document description. Build destinations with ordinary `ui.link` calls. Follow **Ridge bridge** and use Back to return to the lookout. The browser restores the scroll position. The page remembers the focused element by HTML ID or a link's unique destination and restores focus without scrolling. Give controls stable IDs when several links share a destination.

For a moved page, return `ui.redirect_page("en", "River lookout", "/trails/river/stops/lookout?days=2")` from the old route. The server answers `303 See Other` with the new address in `Location`, so a program is redirected as a browser is; the document is still sent, with an HTML refresh that works with scripting disabled and a link, for a reader that follows neither. Unmatched paths receive the server's ordinary 404 response. For a document that displays live text, `ui.stream_text` closes its active stream on departure. [Trail itinerary source](../../examples/trail_itinerary/src/main.cor)

### Group navigation links

To link to a named section, pair `ui.link("Packing note", "#packing")` with `ui.section("packing", "Packing note", [form])`. The section starts with an `h2`. Its ID gives the link a destination, and the heading supplies the region's name through `aria-labelledby`. Choose a unique, nonempty ID without whitespace. Child views follow the heading in list order.

Use `ui.aside("Suggested supplies", [checklist])` to group supplementary material in a named complementary landmark. The trail guide uses this for the packing checklist alongside the note editor.

Use `ui.navigation(label, content)` to group links in a native `nav` landmark. Give the group a name that describes its destinations. Corvid escapes the label for `aria-label` and renders the children in list order.

```corvid-fragment
calc trail_navigation() -> View:
    links = [ui.link("Map", "/map"), ui.link("Trails", "/trails")]
    return ui.navigation("Trail guide", links)
```

### Include an image

Use `ui.image("/images/trail-map.png", "The trail forks left at the bridge")` to place an image in a list of views. Choose a trusted source URL and describe what the image contributes to the page. For a purely decorative image, pass an empty string as the second argument. Corvid escapes both attribute values.

When you know the image size, pass its width and height in CSS pixels. The trail guide uses `ui.image_with_dimensions(marker_url, "Green circle trail marker", 24, 24)` so the browser can reserve space before the marker loads.

If your layout displays a map at the viewport width up to 640 CSS pixels, pass that expected width in `sizes`. The browser can use it to choose between the image files listed in `srcset`. The `320w` and `640w` descriptors give the files’ actual pixel widths.

```corvid-fragment
calc trail_map() -> View:
    candidates = "/images/map-320.png 320w, /images/map-640.png 640w"
    return ui.responsive_image("/images/map-320.png", "Trail forks left at the bridge", candidates, "(max-width: 640px) 100vw, 640px")
```

To show a visible caption below an image, use `ui.figure("Follow this marker to the lookout.", [marker])`, where `marker` is the image view. The image's alternative text describes the marker. The caption tells readers where it leads.

### Draw a scalable SVG graphic

This direction marker uses a 12-by-4 coordinate system. The shaft and arrowhead share those coordinates. Translating the arrowhead eight units to the right places it at the end of the shaft.

```corvid-fragment
calc direction_marker() -> ui.View:
    shaft = ui.svg_path("M0 1 H8 V3 H0 Z", "")
    arrowhead = ui.svg_path("M0 0 L4 2 L0 4 Z", "translate(8 0)")
    return ui.svg_graphic("Trail continues east", "0 0 12 4", [shaft, arrowhead])
```

`ui.svg_graphic` renders an inline image at the width of its container. Give the whole graphic a name that conveys its meaning. The four numbers in the view box specify its left edge, top edge, width and height. Use `ui.svg_path` for each shape in paint order. Pass an empty transform to use the original coordinates.

The [trail junction example](../../examples/trail_junction/src/main.cor) turns two arrows into a route diagram. Each arrow sits inside a native link and its SVG label names the destination. Both arrows use the same two paths. Rotating the west arrow 180 degrees around the center of its view box points it toward the bridge. The links share the available width as the diagram scales.

Run `corvid serve examples/trail_junction/src/main.cor` and open the displayed address. Click an arrow, or Tab to it and press Enter. The link selects the matching trail heading and the stylesheet underlines it.

### Package a trail map and animate the selected destination

Place the map images and font in the project's top-level `assets/` directory alongside `src/`. The trail junction passes two local PNG URLs and their pixel widths to `ui.responsive_image`. Its `sizes` accounts for the page margins and the 640-pixel map width limit. The heading uses the local Barlow Condensed font through an authored CSS `@font-face` rule. Keep the font license alongside the font.

Selecting a destination moves its heading half a rem. The stylesheet enables the transform transition inside `@media (prefers-reduced-motion: no-preference)`. Selecting another destination during the movement cancels the original CSS transition. With reduced motion, the selected heading takes its final position immediately.

Run `corvid build examples/trail_junction/src/main.cor --target web` to package the sources and local assets in the example's `target/web.tar`. Extract it into an empty directory and run `corvid serve src/main.cor` there. The [Edge check](../../scripts/verify_trail_junction.py) exercises the extracted package at two viewport widths and with both motion preferences.

### Attach application data to a group

`ui.data_group` wraps child views in a `div` with a custom data attribute. Supply the name after `data-`. For example, `trail-id` produces `data-trail-id`. The name must contain at least one character and may use lowercase ASCII letters, digits and hyphens. An invalid name returns `Err`. The value can contain quotes or other text because Corvid escapes it.

```corvid-fragment
calc trail_card(id: String, title: String) -> Result<View, String>:
    return ui.data_group("trail-id", id, [ui.h2(title), ui.link("Map", "/map")])
```

### Write a list with text and links

If a route lists only selected stops, use `ui.numbered_list_item(3, [ui.inline_text("Lookout")])` inside an ordered list to keep the lookout's original stop number. The next ordinary item continues at 4.

Use `ui.inline_text` for text alongside a link. It escapes the string and preserves surrounding spaces. Put each item's children in reading order with `ui.list_item`. Use `ui.unordered_list` for bullets or `ui.ordered_list` for numbering. The first argument to `ui.ordered_list` sets the first item's number, so a second page can continue an earlier list.

```corvid-fragment
calc reading_plan(topic: String) -> View:
    introduction = ui.list_item([ui.inline_text("Read "), ui.link(topic, "/guide")])
    supplies = ui.unordered_list([ui.list_item([ui.inline_text("Notebook")])])
    exercise = ui.list_item([ui.inline_text("Bring these supplies"), supplies])
    return ui.ordered_list(3, [introduction, exercise])
```

### Build a data table

Pass a caption, column names, and a list of rows to `ui.table`. The caption and column names are escaped text. Each column name becomes a header with `scope="col"`. Supply one view per cell in column order. Use `ui.inline_text` for a plain value or a view such as `ui.link` for a navigable cell.

The table is drawn inside a region of its own, named by the caption, that scrolls sideways when the table is wider than the window. With Corvid's own look, an edge the table goes on past is shaded. The page itself never scrolls sideways, so a table with many columns can be read on a phone. The region is in the keyboard's order, and the arrow keys scroll it. You write nothing for this.

A `button_for` button in a row is named for its row. With "Ask to give away" in every row, a screen reader says "Ask to give away Lamp", "Ask to give away Television": the button's own words and then the row's header cell, or its first cell when it has no header. What is drawn stays "Ask to give away".

When the first cell names the row, use `ui.table_with_row_headers` with the same arguments. In the trail guide, “Bridge” becomes a `th` with `scope="row"`, identifying the stop that the distance describes.

For a distance cell, `ui.abbreviation("3 km", "3 kilometres")` displays “3 km” and puts the expanded wording in the native `abbr` element’s `title` attribute. Both arguments accept ordinary text.

To give the distance a machine-readable value in metres, use `ui.data_value("3000", [ui.abbreviation("3 km", "3 kilometres")])`. Readers see “3 km” and the HTML carries `<data value="3000">` around the abbreviation.

For a walking time, use `ui.time_value("PT45M", [ui.inline_text("45 minutes")])`. Readers see “45 minutes”. The native `time` element carries the same duration in its `datetime` attribute. You can also supply a date such as `"2026-11-23"` and choose the date wording your readers will see.

```corvid-fragment
calc reading_table(topic: String) -> View:
    guide = [ui.link(topic, "/guide"), ui.inline_text("Ready")]
    notes = [ui.inline_text("Field notes"), ui.inline_text("Draft")]
    return ui.table("Reading queue", ["Title", "Status"], [guide, notes])
```

### Keep the page when one row cannot be drawn

A row's drawing can stop: an amount with more places than its currency shows cannot be formatted, because formatting never rounds. In a list drawn with `map` or a `for` loop, that one row stops the whole page, for everyone who opens it. Draw the rows with `show_each` and a calc to keep the page:

```corvid-fragment
calc expense_row(e: Expense) -> List<View>:
    return [ui.inline_text(e.what), ui.inline_text(e.amount.format_currency("USD", "en-US"))]

agent expenses_page() -> String:
    rows = Expense.all().take(200).show_each(expense_row)
    return ui.page("Expenses", [ui.table("Expenses", ["What", "Amount"], rows)])
```

A row whose drawing stops is replaced, where it stands, by "This row could not be shown.", which `ui.table` draws as one cell across the table and a screen reader reads in the row's place. The rest of the page is drawn. The run's trace records a `row_not_shown` event with the row's place and why it stopped, and the server's log has one line; the person is shown neither the value nor the reason.

The row is drawn by a calc, named, because a calc only computes: a row that stopped changed nothing. The calc gives a `View` or a table's row (`List<View>`). Showing part of a list is your decision, so a list drawn any other way still fails whole. `show_each` runs on `corvid serve`, `corvid run` and a built server alike.

### Arrange views

Use layout functions to arrange any list of views. `ui.stack(content)` places children vertically. `ui.row(content)` places children horizontally and wraps to another line when needed. `ui.grid(content)` fits as many equal-width columns as the container allows, aiming for a minimum of 16rem per column. A narrower container gets a single column. All three preserve the order of their children and use a 1rem gap.

For example, a project board can use the same column function for each status.

```corvid-fragment
calc column(name: String, tasks: List<View>) -> View:
    return ui.stack([ui.text(name)] + tasks)

calc board() -> View:
    return ui.grid([column("Planned", [ui.text("Design navigation")]), column("Done", [ui.text("Create project")])])
```

Import `"std:ui" as ui`. A `View` contains an HTML fragment in its `html: String` field.

| Function | Result |
| --- | --- |
| `text(value: String) -> View` | A paragraph containing the escaped value. |
| `text_field(label: String, name: String, initial: String) -> View` | A labeled text input with a form name and initial value. |
| `text_area(label: String, name: String, initial: String) -> View` | A labeled multiline field. Use `ui.text_area("Your note", "note", note)` to show a submitted packing note for further editing, including any leading blank line. |
| `checkbox_field(label: String, name: String, checked: Bool) -> View` | Use `ui.checkbox_field("Trail map", "map", false)` for a box the reader can tick with scripts disabled. Pass `true` to start with the box checked. |
| `checkbox_field_with_value(label: String, name: String, value: String, checked: Bool) -> View` | Put `ui.checkbox_field_with_value("Trail map", "supply", "map", false)` inside a form to submit `supply=map` when checked. An unchecked box leaves the field out of the submission. |
| `text_area_with_requirement(label: String, name: String, initial: String, required: Bool) -> View` | Use `ui.text_area_with_requirement("Your note", "note", note, true)` when the browser should require a value before submitting the form. Pass `false` for an optional field. |
| `text_area_with_rows(label: String, name: String, initial: String, rows: Int, required: Bool) -> View` | The trail guide uses `ui.text_area_with_rows("Your note", "note", note, 4, true)` to show four lines while editing. Longer notes can scroll. Pass zero or a negative row count for the browser default. |
| `submit(label: String) -> View` | A submit button for its enclosing form. |
| `option_group(label: String, options: List<View>) -> View` | Group related choices inside a select with `ui.option_group("Navigation", [ui.option("Pack a map", "Trail map", false)])`. The group label describes the choices. Selecting “Trail map” still submits “Pack a map”. |
| `select_field(label: String, name: String, options: List<View>) -> View` | Put `ui.select_field("Suggested note", "note", [ui.option("Pack a map", "Trail map", true)])` beside a submit button. The reader sees “Trail map”. Submitting the form sends “Pack a map” as the note. |
| `reset_button(label: String) -> View` | Put `ui.reset_button("Restore note")` beside Preview. After editing the note, select Restore note to return the form controls to the values rendered on the current page. This works with scripts disabled. |
| `search_form(controls: List<View>) -> View` | A GET form targeting the current page. |
| `query_form(path: String, controls: List<View>) -> View` | A GET form targeting the supplied application path. |
| `disclosure(label: String, content: List<View>) -> View` | Expandable content with a summary. |
| `fieldset(legend: String, controls: List<View>) -> View` | Group related form controls under a visible legend. For example, pass `ui.fieldset("Contact details", [name_field, email_field])` as a child of a form. |
| `link(label: String, path: String) -> View` | A link to the supplied application path. |
| `page(title: String, content: List<View>) -> String` | An HTML document that renders the views in order. |

## Serve a page and an API

In a project created by `corvid new notes`, use this as `src/main.cor`.

```corvid interp
import "std:ui" as ui

traces: none

server notes:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return ui.page("Notes", [ui.text("Ready & listening")])

    route GET "/api/status" -> json String:
        return "ready"
```

From the project directory, run `corvid serve src/main.cor --listen 127.0.0.1:8080`. Open `http://127.0.0.1:8080/` to see the page. Request `/api/status` to read the JSON string `"ready"`. An `html` handler returns a `String` and the server sends it as HTML. Use view helpers to escape text inserted into the page.

### How a served page looks

A page served by `corvid serve` has a look without any CSS in your program. The server adds one stylesheet, Corvid's own, to every HTML page that brings no styling of its own. It styles the plain elements `std:ui` emits: the page's width and type, headings, lists, tables, forms and their labels, buttons, and status messages. A `ui.section` is a part of the page under its heading, and a `ui.section` inside another is a card. A button is drawn as a button, a filled shape with its words in ink; the button of a form with fields is the one solid button. A table wider than the window scrolls inside its own region. A word too long for its line, such as a file's path, an address or a token, is wrapped where it is drawn, so text never makes a page wider than its window; in a table the word stays whole and the table scrolls. `ui.badge("Selected")` puts a small label on the card it is in. It follows the person's light or dark setting. There are no class names to learn.

The pages Corvid makes around your application use the same stylesheet: the local sign-in page, the page that says you need to sign in, an action's error page, and the approvals page. Each says its viewport, as a page from `ui.page` does, so a phone draws it at its own width.

Every page with this look has one live region, first in its `main` and empty until the page has something to say. After a form made by `form_for` or `button_for` is sent and accepted, the page it returns to says so there ("Add to inventory: done.", the button's words), a screen reader reads it out, and focus goes back to the control the form was sent from, or to the notice when that form is no longer on the page. The page script does this; with no script the page loads again as it always did. The address the browser returns to carries `#corvid-done` for a moment, which the script removes.

To keep the look and make it yours, change a value of it. `ui.accent` gives links, the solid button, the selected card and the focus ring your colour; `ui.corners` sets how round cards, fields and buttons are; `ui.typeface` names the page's typeface. Each draws nothing and can sit anywhere on the page:

```corvid interp
import "std:ui" as ui

traces: none

server shop:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        ours = [ui.accent("#7c3aed"), ui.corners(6), ui.typeface("Georgia")]
        return ui.page("Shop", ours + [ui.h1("Shop"), ui.link("See the orders", "/orders")])

    route GET "/orders" -> html:
        return ui.page("Orders", [ui.accent("#7c3aed"), ui.text("No orders yet.")])
```

An accent is a hex colour (`#7c3aed` or `#73e`); the text on a solid button is made white or near-black, whichever reads on it. Corners are 0 to 32 pixels. A value that cannot be used is refused: the page answers `500` with a sentence naming it, and is never sent with the default in its place. Without these, nothing changes: buttons stay in the page's ink. An application that builds its pages through one function of its own names its values once, there. Declaring them once for a whole program is not built yet.

To take the look over, pass your CSS to `ui.styled_page(language, title, css, content)`. Corvid's stylesheet is then left out, and the page is exactly what you wrote. A page with a `style` element anywhere in it, or one that links a stylesheet, is also left alone. `ui.styled_page(language, title, "", content)` is a page with no look at all.

The stylesheet is served with the page. A page's HTML written to a file by a program and opened from disk has no look, because nothing serves the stylesheet; exporting a page with its look is planned.

### The language of a served page

A screen reader reads a page in the voice of the language the page names, and a browser offers to translate it from that language. Say once, in the server, what language its pages are written in:

```corvid interp
import "std:ui" as ui

traces: none

server bibliotheque:
    timeout: 30s
    page language: "fr"

    route GET "/" -> html:
        return ui.page("Bibliothèque", [ui.text("Bienvenue")])

    route GET "/english" -> html:
        return ui.page_in_language("en", "Library", [ui.text("Welcome")])
```

- The text is a language tag: `"en"`, `"fr"`, `"pt-BR"`, `"sw"`. It is checked when the program is checked, as a `Locale` is, and a tag that is not a language is an error that names it (`E0743`).
- Both `corvid serve` and a built server write `lang="fr"` on each page whose `<html>` says no language of its own, such as one from `ui.page`.
- A page that already says its language keeps it: `ui.page_in_language("en", ...)` above is sent with `lang="en"`, and so is HTML you write with its own `<html lang="...">`.
- A route that returns only part of a page, such as `"<h1>Bonjour</h1>"`, is sent as a whole page that says the language too. See [A part of a page](#a-part-of-a-page).

A server whose routes answer `html` and that says no language is warned about once, by `corvid check` (`W0702`):

> the pages of server `library` do not say their language: add `page language: "en"` (or the language they are written in) to the server

Add the line with the language your pages are written in. Corvid never guesses it: a guess of English would be wrong for a program written for Swahili speakers. The pages Corvid writes itself, such as the sign-in page, still say `lang="en"`, which is true of their words.

### A part of a page

A route can return only part of a page: a heading, a sentence, a form.

```corvid interp
traces: none

server greetings:
    timeout: 30s
    page language: "fr"

    route GET "/" -> html:
        return "<h1>Bonjour</h1>"
```

Both `corvid serve` and a built server send it as a whole page, so a screen reader knows what to call it and which voice to read it in:

```html
<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Bonjour</title>…</head><body><main><h1>Bonjour</h1></main></body></html>
```

- The title is the text of the part's first heading. With no heading it is the part's own text, cut at a word to about 70 characters; with no text at all, the route's path. A part with a `<title>` of its own keeps it.
- The part is put in a `main` element, unless it has one of its own, and gets Corvid's look as any page does.
- The language is the server's `page language`. A server that declares none sends the page with no language, and `corvid check` says so (`W0702`).
- A page refused with a status (`return status 422 "<h1>…</h1>"`) keeps its status.
- A document that has an `<html>`, `<head>` or `<body>` tag, or begins with a doctype, is a whole page and is sent as you wrote it. HTML lets a whole page leave out its `<html>` and head tags (`<!doctype html><title>Shop</title><p>Open</p>`); those are written in where a browser reads them as being, so the page is the same to a browser and still says the server's language and gets Corvid's look: `<!doctype html><html lang="fr"><head><title>Shop</title>…</head><p>Open</p>`.

A page script that fetches part of a page to put into the page it is on gets the part alone. A browser names what it is loading in the header `Sec-Fetch-Dest`, which a script cannot change: `empty` for every `fetch` and `XMLHttpRequest`, `document` for a page a person opens. Only a page a person reads (`document`, or `iframe`, `frame`, `embed`, `object`) is finished; htmx's `HX-Request: true` also gets the part alone. A request that says nothing, such as `curl`, gets the whole page. Each page a route sends says `Vary: Sec-Fetch-Dest, HX-Request`, so a cache never gives one the other's answer.

### A panel at the side

`ui.side_panel(label, panel, content)` puts a narrow panel beside the page's main content: the things a person does to the content, or reads about it, next to it and out of its way. The panel stays in view while the content scrolls. On a narrow screen the panel comes first and the content follows. The board made by `corvid new board` keeps its forms and its activity there, with the cards beside them.

### Columns of cards

`ui.card_columns(columns)` lays out columns of cards a person can move between, by dragging a card or with the card's own buttons. Each column is a `ui.section`, and each card is a `ui.section` inside its column. A move is announced in a status line under the columns. The board made by `corvid new board` is built from it, with no CSS or HTML in its source.

```corvid-fragment
columns: List<View> = []
for column in [Planned, InProgress, Done]:
    columns.append(ui.section("column-" + column_label(column), column_label(column), cards_in(column)))
return ui.page_in_language("en", "Project board", [ui.h1("Project board"), ui.card_columns(columns)])
```

## Package an interactive page

Run `corvid new counter`. In the new project, put the server in `src/main.cor`.

```corvid interp
import "std:ui" as ui

traces: none

server counter:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        count = ui.int_state("Count", 0, [ui.action("Add one", "increment")])
        echo = ui.text_state("Message", "", "echo")
        return ui.interactive_page("Counter", [count, echo])

    route GET "/api/status" -> json String:
        return "ready"
```

Define the browser handlers in `src/events.cor`.

```corvid-fragment
agent increment(current: Int) -> Int:
    return current + 1

agent echo(message: String) -> String:
    return message
```

Run `corvid build src/main.cor --target web`. Extract `target/web.tar` into an empty directory. From that directory, run `corvid serve src/main.cor --listen 127.0.0.1:8080` and open `http://127.0.0.1:8080/`. Click **Add one** or focus it and press Enter. Type into **Message** to see the text handler's result. Both handlers run in the browser. The server handles `/api/status`.

| Function | Behavior |
| --- | --- |
| `action(label: String, handler: String) -> View` | Creates a button bound by name to an `(Int) -> Int` handler in `src/events.cor`. |
| `int_state(label: String, initial: Int, controls: List<View>) -> View` | Groups controls around one integer. Each action receives its current value and returns the next one. |
| `text_state(label: String, initial: String, handler: String) -> View` | Calls a `(String) -> String` handler on initial load and on each input event. |
| `interactive_page(title: String, content: List<View>) -> String` | Renders the page and loads its compiled browser handlers. |

For a browser-local reading counter, place this control inside `ui.int_state` on an interactive page:

```corvid-fragment
record = ui.assistant_action("Read one page", "read_page", "record_page_read", "Add one page to this session's reading count.")
```

The visible label can change independently of the tool name. The binding takes the current count from its owning control and invokes the compiled `read_page(Int) -> Int` handler. An assistant supplies an empty object. The returned decimal string preserves the full Corvid integer. A second button created with `ui.action` stays available to keyboard and pointer users. Tool registration uses the browser's optional WebMCP interface. [Reading counter](../../examples/reading_list/src/progress.cor) · [WebMCP imperative API](https://developer.chrome.com/docs/ai/webmcp/imperative-api)

To let an assistant edit a single-line reading note, put this handler in `src/events.cor`:

```corvid
public agent edit_note(note: String) -> String:
    return note
```

Place `ui.assistant_text_state("Reading note", "", "edit_note", "update_reading_note", "Edit the reading note.")` on an interactive page. Typing into the field or calling `update_reading_note` with `{"note":"Chapter two"}` passes the text to the same handler. The compiled signature supplies the required field name and string result schema. The counter instead owns its input and publishes a decimal-string result schema.

With Node 22.7 or newer on the path, run `python scripts/verify_shared_actions.py target/debug/corvid.exe --package-only` to check the CLI, durable worker and extracted archive. From the extracted project, `corvid jobs enqueue --task read_page --payload '[40]'` queues the call. `corvid jobs run --source src/events.cor --max-runtime-ms 1500` executes it. Inspect the returned job ID with `corvid jobs inspect --job <id>` to see the result type and fingerprint. The full trial requires Playwright and a browser with WebMCP discovery and execution enabled.

The shelf-review example exposes `apply_reviewed_titles` on the proposal form. The user confirms the three edited titles and the form posts to `/proposals/apply`. The server checks the session, reviewer permission and proposal owner on submission. Retrying the same edits with the same proposal key returns the recorded outcome. Run `python scripts/verify_reading_list.py target/debug/corvid.exe --http-only` for the packaged permission and retry checks. On a WebMCP-enabled browser, the trial option `--webmcp --channel chrome` exercises discovery, fills the form through the discovered tool and confirms submission through the visible button. It checks the reply and shelf state after revocation and after access is restored. Chrome 157 passed the packaged trial. Keep the registered form available until its tool reply is delivered. The example guards duplicate submissions and renders the reply in a separate status region because altering or removing the form during execution can cancel the browser's pending reply.

The archive includes application sources and compiled browser assets. Static applications can omit `src/events.cor`. A build error preserves the previous successful archive.

### Edit a keyed cart and reuse a color picker

The [storefront](../../examples/storefront/src/main.cor) renders its catalog links, quantity inputs and checkout form on the server. The input name identifies the product in the submitted record. Its row key identifies the same product in the browser. Checkout computes the receipt from the two submitted quantities and the server's prices.

After the event module attaches, each line total reads the current input value, including edits made while the module was loading. Use the move buttons, or press Alt+Up or Alt+Down in a quantity field. The move handler shifts the adjacent row so the active input stays attached. A status message gives the row's new position.

The packaged cart loads a small module for quantity fields. It attaches the handlers it contains immediately. If another field needs Wasm, the module requests the runtime from the same build. A missing result element produces a diagnostic beside that field when its alert is present. Other quantities can still update and the native checkout form can still submit.

The standard interactive page footer carries a SHA-256 integrity value when served by `corvid serve`. An old page can submit its native form if its matching script is unavailable. For the JavaScript quantity handlers, a CSP of `script-src 'self'` permits the module. Pages that execute Wasm also need `'wasm-unsafe-eval'` in that directive. HTML styles have their own CSP directive.

Inspect the inline source map in the packaged JavaScript to match a generated quantity calculation to its Corvid return line. Use the source tree from that build. Keep Python, database, file, environment and secret access in the server route. Browser handlers can import ordinary Corvid functions such as a shared price calculation.

The notebook and pencil screens each import `ColorPicker` and `Color` from [the same local module](../../examples/storefront/src/color_picker.cor). Each supplies an initial value and a form destination. For example, the notebook starts with `Color(0)` and calls `ColorPicker(value, "/notebook")`. With scripting enabled, the select's change event submits the form. **Apply color** submits it before enhancement. Each POST route decodes the selected shade into a `Color` and passes it to its screen handler. This example uses server-owned color previews and browser-local cart edits.

From the repository root, run `python scripts/verify_storefront.py --cli target/debug/corvid.exe --http-only` to scaffold, check, test, package and serve the example on loopback. The verifier uses Node.js to read the emitted source maps and check their Corvid line numbers. Replace `--http-only` with `--channel msedge` to run the hydration, script integrity, CSP, keyboard and focus checks with Python Playwright and Edge. The browser test uses 320 px and 960 px viewports.

The verifier edits the notebook price in the scaffold, rebuilds it and serves the two extracted archives separately. Twelve notebooks and one pencil total 5,525 cents in the original and 5,825 cents after the edit. It fetches the rebuilt JavaScript and Wasm over HTTP and checks their content types and bytes. To repeat the same keyboard journey with installed Playwright engines, run the command once each with `--browser chromium`, `--browser firefox` and `--browser webkit` in place of `--http-only`.

To check a shared edit across both screens, add `--lsp target/debug/corvid-lsp.exe` to the storefront trial command. The trial opens both callers and the picker over stdio. Go to Definition at either call opens the declaration in `color_picker.cor`. The trial changes `change_path` from `String` to `Int` and converts it back to a string inside the picker body. The component stays well typed, and both callers report the incompatible destination on the binding line. Restoring the original buffer clears both errors without saving.

To exercise editor feedback, open `src/notebook.cor` with the Corvid language server. Change the first argument of `ColorPicker(value, "/notebook")` to `"Moss"`. In the stdio trial the server reported that the argument required `Color` and received `String` on line 7. Restoring `value` cleared the diagnostic before saving.

### Compare a local action with the save form

The step 3 experiment adds **Read one page** beside the reading-list edit form. Its handler takes the displayed integer and returns the next value. **Save to shelf** submits a typed record to the server and updates SQLite. To build the experiment from the repository root, pass the path to your CLI executable and a new directory whose parent exists.

```powershell
python scripts/build_component_trial.py target/debug/corvid.exe target/pages-trial functions wasm
```

Extract the resulting web archive and migrate and serve it as in the reading-list example below. Open shelf 2, activate **Read one page**, and reload to see which value lasts. Use `indented` in place of `functions` to try the block grammar, or `js` in place of `wasm` to try the experimental JavaScript lowering. Each build needs its own output directory. The two small view files are inputs to the trial script. The ordinary CLI checks, tests and packages the generated Corvid project. [Source examples and measured sizes](../frontend-component-design.md#reading-list-prototype)

### Install the picker in a second app

Run `python scripts/verify_picker_package.py target/debug/corvid.exe --work-dir target/picker-trial` from the repository root on Windows. Choose a new directory for each run. The trial signs the storefront's original picker, publishes it into a local directory, runs `corvid new palette`, then installs `@trial/color-picker@1.0.0`. The [palette app](../../examples/palette/src/main.cor) imports the versioned package and declares its own typed POST route.

The picker imports the compiler's bundled UI module with `import "std:ui" as ui`. The trial disconnects the registry after verifying the lock and cached source, then checks, tests, packages and serves the palette offline. The extracted web archive includes the locked package. The picker arranges the select and submit button with `ui.row`. The extracted app serves their wrapping flex layout and the standard change-event module. The HTTP trial submits `shade=1` and checks that Moss is selected, then submits `shade=3` and checks for HTTP 400. The compiler check passes a string to the installed picker and verifies that the diagnostic points to the binding line in the palette source.

On a runner with Playwright and Edge, add `--browser-channel msedge` to the trial command. It checks the computed wrapping style, tabs to the select and chooses Moss with the arrow key. With scripting disabled, it tabs to Apply color and presses Enter. Both paths should post the same shade. The HTTP and diagnostic checks passed locally. The browser run stopped at Playwright import on this runner.

### Display state in more than one view

`ui.shared_int_state(name, label, initial, controls)` creates an integer control with a page-wide name. Give each owner a unique name. `ui.state_output(name, label)` adds a labeled, read-only display anywhere on that page. It picks up the initial value when the browser handlers load and updates after each successful action. Reloading the page restores the initial value.

For example, place the quantity control in a product card and the item count in a header. Use the `increment` browser handler shown above.

```corvid interp
import "std:ui" as ui

traces: none

server shop:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        header = ui.state_output("items", "Cart items")
        quantity = ui.shared_int_state("items", "Quantity", 0, [ui.action("Add one", "increment")])
        return ui.interactive_page("Shop", [header, quantity])
```

## Serving a form and its result

A route declared with `-> html` returns a Corvid `String`. The server sends it as an HTML document. Use a typed query record to validate submitted values before the result page renders. The rules a field can carry, such as `between(1, 50)` below, are listed in [the reference](../reference/field-rules.md).

```corvid-fragment
# src/search.cor
public type Search:
    term: String shown as "Search for"
    limit: Int shown as "Number of results" where between(1, 50)
```

The form shows “Search for” and “Number of results”. If someone asks for 51 results, the refusal uses “Number of results” too. The address and the submitted fields still use `term` and `limit`. Leave out `shown as` to let Corvid make the label from the field name.

An option of a `choice` is shown in words too: `BusinessCards` is “Business cards” in the form, and the form sends `BusinessCards`.

```corvid-fragment
# src/main.cor
import "std:ui" as ui
import "./search" use Search
import "std:ui" use View
import "std:io" use io_write_text

calc search_page(request: Search) -> String:
    search = View(form_for("GET /search", request, "Search"))
    save = View(form_for("POST /save", request, "Save search"))
    return ui.page("Notes", [search, save, ui.text(request.term)])

traces: none

server notes:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return search_page(Search("", 5))

    route GET "/search" query Search -> html:
        return search_page(query)

    route POST "/save" form Search -> html:
        return match io_write_text("saved-search.txt", body.term):
            Ok(_) -> ui.redirect_page("en", "Saved", address_for("GET /search", body))
            Err(message) -> ui.page("Save failed", [ui.text(message)])

    route POST "/preview" body Search -> html:
        return search_page(body)
```

Set `CORVID_IO_ROOT` to the project directory for the saved search. Run `corvid serve src/main.cor --listen 127.0.0.1:8000` and open the root URL. Pressing Search navigates to the result page. The browser URL carries the submitted values, so reloading preserves them. An invalid integer returns HTTP 400. Save search submits the fields in the POST body and writes the term to `saved-search.txt`.

The save route does not answer with the page itself. A browser showing the answer to a `POST` sends the form again when the person reloads, and the term would be saved twice. `ui.redirect_page` moves the browser on to an address it can safely reload, here the search for the term just saved. The server answers it as an HTTP redirect, `303 See Other` with the address in `Location`, so a program that posts the form is redirected too. Answer every form that changes something this way; a form that only shows a result, like `/preview` below, can answer with the page.

`address_for("GET /search", body)` is that address: the route's path with its query written from the route's own query record, here `/search?term=owls&limit=5`. The compiler checks it as it checks a form's target: the route must be declared, must be a `GET`, and what follows it must be what the route takes. Rename the route or a field of `Search` and this line is an error, never a dead link. A route that reads no query takes none: `address_for("GET /")`. A path with parts to fill in takes them after the route, in the order the path names them, then the query if it reads one: `address_for("GET /notes/{id}", note.id)` is `/notes/n42`, and a part is encoded so that it stays one part. Use it wherever a page needs an address of your own program, such as `ui.link("Owls", address_for("GET /search", Search("owls", 5)))`. It runs under `corvid serve` and `corvid run`, and in a built program, as `form_for` does.

`form_for(target, initial, submit_label)` returns HTML for a fixed-path route declared in the same module. Use a literal such as `"GET /search"` or `"POST /save"`. Corvid checks the route and the initial record at compile time. It derives field names, labels and controls from the record in declaration order. A label is the field's name as a person reads it: `due_date` is shown as "Due date". A rule on a field reaches its control where the browser's check is exactly the server's: `where len_between(1, 80)` makes a text field `required` with its least length and gives it a `pattern` that holds both lengths, counted in characters as the server counts them, `where not_blank` makes it `required` and, on a one-line field, refuses text that is only white space, a rule of your own that refuses empty text makes it `required`, and `where between(1, 13)` gives an `Int` its `min` and `max`. A range on a `Decimal` is checked by the server only: its control is text, which a browser's `min` and `max` do not apply to. `where at_most_places(2)` on a `Decimal` gives its control a `pattern` that takes no more than two digits after the point, so the browser stops `1.005` before it is sent. The server checks every value again. A text field carries no `maxlength`, which counts an emoji as two characters and cuts a paste short without saying so; its `pattern` refuses the whole text in the rule's sentence instead, and a box of several lines, which HTML gives no `pattern`, is checked by the page's forms script. When the browser refuses a value before it is sent, it says the sentence the server would answer for the same text, not its own words: with `seats: Int where between(1, 99)`, typing `100` shows "Write a number between 1 and 99." where a browser would say "Value must be less than or equal to 99", a blank number shows "Write a whole number.", and a rule with `else "..."` shows your words. The page's forms script sets that message, the one the browser shows beside the field and a screen reader reads; without the script the browser still refuses the value, in its own words. A form sent back after a refusal says the same sentences. A text field that allows more than 100 characters is drawn as a box that grows with what is written in it, so a long sentence stays in view; Enter sends and Shift+Enter starts a new line. Supported field types are String, Int, Float, Bool, Decimal, Instant and a choice of plain options, and an `Option` of any of them. An optional field is the same control without `required`, and a choice of options gets an empty option that can be chosen; left empty, the field is `None`. A rule on an optional field, `note: Option<String> where len_between(1, 80)`, is drawn as on its type, with its `minlength`, `min`, `max` or `pattern`, which a browser checks only when the field holds something, so the person may leave it empty or fill it in by the rule. A `Decimal` is a text control that keeps what was typed (`12.50` stays `12.50`), and an `Instant` is written with its offset, such as `2026-01-31T09:30:00Z`, so the form never guesses a time zone; a date and time picker is planned. Text that is not a number or a time is refused with the field named. A field the server reads but a form cannot show yet, such as a `Duration`, is a compile error naming it. GET uses a `query` record. POST uses a `form` record and the browser's standard URL-encoded request body. The route reads the submitted record as `body`.

The save example uses a public route. A route that requires a signed-in person also checks the session's CSRF token on every request that changes something. A program sends it in the `x-csrf-token` header. A plain HTML form cannot set a header, so a form made by `form_for` for any method but `GET` carries a hidden `corvid_csrf` field: the page script fills it from the `corvid_csrf` cookie on submit, and the server checks it like the header. Without the script the field stays empty and a signed-in route refuses the post. A `GET` form carries no token, because its fields go in the address. `corvid_csrf` is reserved, and so is `corvid_form`, the name a form says which `form_for` call drew it under: a route's form record may not have a field of either name. A form written by hand in your own HTML still has to send the token itself.

A posted form may carry the fields its record or action declares, and the ones Corvid adds. Any other is refused by its name, as JSON's is: a form that sends `ttle` for `title` is told "Ttle: This is not a field of what is expected here." and not accepted without it. In a form written by hand, a button with a `name` sends a field: leave the name out, or declare the field, as the [reading list](../../examples/reading_list/src/handoff.cor)'s `command` button does. A `GET` route ignores a parameter it does not declare, since a shared link gathers them (`utm_source`).

When a route refuses a form's values (a value its types or rules refuse, a missing field), a browser gets the form back with status `400`, on `corvid serve` and in a built server alike. The page counts what to fix in its heading ("New ticket: two things to fix"), lists every refused field with a link to it, and draws the form again holding what was typed, with a sentence under each refused field and focus on the first. The sentence says what to write and stands alone under the field ("Write a number between 1 and 6.", "Fill this in.", or the words after a rule's `else`, built-in or your own: with `seats: Int where between(1, 6) else "Book 1 to 6 seats"` it is "Book 1 to 6 seats"), because the field's label is drawn just above it; the list at the top puts the label in front ("Seats: Write a number between 1 and 6."). It is the same sentence whichever rule refused the value. When the person changes what a refused field holds, that field's mark, its sentence and its line in the list go, and the heading counts what is left: the refusal was about the text that was sent. Refused for anything else, such as a missing token, a browser gets a page that names what was refused, with the same status and a link back. A caller that does not ask for `text/html`, such as `curl` or a program, gets the same words as JSON: ``{"error": "invalid_form", "detail": "`text`: Fill this in.", "refused": [...]}``, where the `refused` list names each refused value with its `path`, its `label` and the same sentence as `message`, as [the reference](../reference/field-rules.md#where-a-rule-is-checked) describes. To see the page from the command line, send `-H 'Accept: text/html'`.

### Refuse a request with its own status

A form can be well formed and still be one your application cannot accept: more seats than one person may book, a date that is full. Return the page that says why with the status that says so:

```corvid interp
traces: none

type Booking:
    seats: Int

server tickets:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return form_for("POST /book", "Book seats")

    route POST "/book" form Booking -> html:
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Seats available</h1>"
```

Four seats are answered `200` with the second page. Five are answered `422` with the first, so a browser shows the page and a program reading the status sees the refusal, on `corvid serve` and in a built server alike. The status is one from 400 to 499, the statuses that refuse a request; any other number is a compile error, and only a route that answers `html` can send one. The page is any page, one drawn with `ui.page` included, and it keeps Corvid's look. A part of a page, like the two above, is sent as a whole page named by its heading (see [A part of a page](#a-part-of-a-page)). A refusal page stays where it is. `return status 409 ui.redirect_page("en", "Booked", "/book")` is a compile error (E0744): return the refusal without the move, or the move without a status. A page that moves on and reaches the status some other way, such as one kept in a name first, is not sent, and the server answers `500` saying why. `status` is read this way only straight after `return` and before a number, so a value named `status` keeps its meaning. Returning a page does not undo what the handler already wrote, so check the request before you change anything. A request that waited for an approval and was then refused says so to the reviewer and to the person who asked: the approval's answer carries `result_status`.

A route that answers `json` refuses by returning `Err(...)` from a declared `Result<T, E>`: it is answered `422`, or `409` for a conflict, with the error as its body. See [A route or an action that returns an error](12-errors.md#a-route-or-an-action-that-returns-an-error).

The button of a form drawn again says the words you gave `form_for`: `form_for(place_hold, "Hold this book")` comes back with a button that says "Hold this book", from `corvid serve` and from a built server alike. Each `form_for` call has a number, and a form that posts carries it in a hidden `corvid_form` field. The server looks the number up in the program, and when that form posts to the address the request came to, draws the button with that form's label; the words are always the program's own, never anything the request carried. A `GET` form carries no number, because its fields go in the address and a refused query is answered in JSON. A label that is worked out as the program runs, such as a variable, is not kept: that button says the action's name as words ("Place hold"), or "Send" for a route's form.

A form an action refuses comes back the same way, and so does one written by hand for an action that takes one field per parameter, such as `print_copies(copies: Int where between(1, 9), note: String where not_blank)`. A rule written on a parameter reaches its control as the same rule on a record's field does: `copies` comes back as a number control with its `min` and `max`, and `note` as a `required` field that refuses text that is only white space, on `corvid serve` and in a built server alike.

A form can call an action in place of a route. The action is named, and the compiler checks the initial record against its input, so renaming a field of `MoveCard` is an error at the form:

```corvid-fragment
calc board_page(card: Card) -> String:
    move = View(form_for(move_card, MoveCard(card.id, Done, 0), "Move"))
    archive = View(button_for(archive_card, card.id, "Archive"))
    return ui.page("Board", [move, archive])
```

To open a form with nothing filled in, leave the values out: `form_for(move_card, "Move")` or `form_for("POST /save", "Save")`. Text starts empty; a number, a `Bool` and a choice of variants must be filled in before the browser sends the form, and a choice opens on no variant, so nothing is picked on the person's behalf. Use it for a form that creates something, and the form with values for editing what exists. The server checks what arrives against the record's types and `where` refinements either way. The record, and a choice among its fields, may be declared in another module and imported, as `import "./kinds" use Card`.

`form_for(move_card, ...)` needs an action whose input is one record, and posts to `/actions/move_card`. `button_for(action, value, label)` is a single button that posts `value` as the action's input, in hidden fields: either the action's one input record, or its one input of a form type, such as `archive_card(card: Int)`. Both forms carry a hidden `corvid_csrf` field. The page script fills it from the `corvid_csrf` cookie on submit, and the server checks it like the header. Without the script, the field stays empty and a signed-in action refuses the post. `corvid_csrf`, `corvid_form` and `corvid_back` are reserved, so no action input may use any of them. A form drawn again after a refusal carries the page it first came from in `corvid_back`, so that once it is corrected and accepted the person is returned to that page. A form submitted without the page script gets a page back: `303` to the page it came from when the action succeeds, or a page naming the refused field or the error, with a link back.

Every action says who may call it, after its return type. There is no default, and leaving it out is an error that lists the four forms:

| Written | Who may call |
| --- | --- |
| `requires anyone` | Anyone, signed in or not. Use it for a public form, such as a contact form. |
| `requires authenticated` | Any signed-in person. |
| `requires role("manager")` | A signed-in person with that role. |
| `requires permission("board.edit")` | A signed-in person whose role grants that permission. |

A program can call an action too, with JSON at the same address. An action with one parameter of a record type takes the record as its whole input: an action `submit_ticket(new: NewTicket)` is sent the record's own fields, `{"name": "Anna", "message": "The site is down"}`, with no `new` around them. Any other action takes an object with one field per parameter: `archive_card(card: Int)` is sent `{"card": 4}`, not a bare `4`.

The separate preview route accepts the same record as JSON. Posting `{"term":"meeting","limit":2}` to `/preview` returns its rendered page.

Open `/openapi.json` on the running service to inspect the form's contract. In this example, the query and POST body both reference the `Search` schema, whose properties are `term` (string) and `limit` (integer). Use `corvid contract openapi src/main.cor --out -` to inspect the same schema before starting the server. Imported records keep their nested field definitions and field constraints. Follow the emitted schema reference when different modules declare the same type name.

## Package and restart a reading list

When one request writes a shelf and displays the updated list, open the database once. In the example, `save_and_show` passes the same `DbHandle` to `update_shelf` and `read_shelves`. The update commits before the query runs. Callers that only need to list or save can still use `list_readings()` or `save(reading)`. [Reading-list source](../../examples/reading_list/src/main.cor)

The [reading list](../../examples/reading_list/src/main.cor) renders three shelves from SQLite. Select a shelf to open the typed `Reading` form. The submitted shelf number chooses the row to update. The POST handler binds the title and shelf as SQL parameters, then lists the stored rows again.

From the repository root, run these commands in PowerShell with the Corvid CLI on your path. Use new directories for the project and extracted package.

```powershell
corvid new reading-list
Copy-Item examples/reading_list/src/*.cor reading-list/src
Copy-Item examples/reading_list/migrations reading-list -Recurse
cd reading-list
corvid check
corvid build src/main.cor --target web
mkdir installed
tar -xf target/web.tar -C installed
cd installed
corvid migrate up --dir migrations --database reading.sqlite
corvid serve src/main.cor --listen 127.0.0.1:8080
```

Open `http://127.0.0.1:8080/`. Tab to a shelf link and press Enter. Tab to the title, replace it, and activate **Save to shelf**. Stop the server with Ctrl+C and repeat the serve command from the same directory. Open the list again to read the saved title.

The compiler supplies the standard modules and the scaffold configures a project-relative I/O root. The archive includes the SQL migration. Running it in the extracted directory creates and seeds the database there. Reuse that directory across restarts. No model setup is required.

The [verification script](../../scripts/verify_reading_list.py) repeats the scaffold, package, migration and restart in fresh directories. With Python 3.12+, Python Playwright and its Chromium browser installed, run `python scripts/verify_reading_list.py path/to/corvid` from the repository root. It reports list and save navigation durations from the browser and separate HTTP save round trips. Use `--channel msedge` for installed Edge or `--http-only` for the server checks alone.

### Search saved shelves

Choose **Search shelves**, enter part of a title and press Enter. The resulting URL, such as `/search?term=ody`, opens directly with the saved matches. The native GET form works with scripting disabled. With scripting enabled, typing previews matches and submitting adds the query to browser history. Back and Forward restore the submitted term.

Both routes call `find_titles`. The HTML route renders links on the server. The live preview calls `GET /search/results` and reads the Corvid `SearchResult` variant. `Matches` carries shelf numbers and titles. `Unavailable` lets the page offer another search after a database failure. Each edit aborts the preceding fetch. The callback checks its own signal after decoding the response so an obsolete search cannot replace newer links. Leaving the page aborts the pending request.

The verification script changes the required save field from `title` to `book_title` in a disposable installation and restarts the server on the same port. It compares the OpenAPI schemas and submits the old fields. The replacement service returns HTTP 400 with `invalid_form` and identifies the missing field before the save handler runs. The full trial keeps the old form open in a browser. The HTTP-only trial sends its encoded fields directly.

### Review edits to three shelves

The archive includes a second entry point, `src/reviews.cor`, for a shared reading list. Run the verification script for a local exercise with seeded sessions and a loopback model. For a configured service, start `corvid serve src/reviews.cor` from the migrated package, with the identity provider and durable session store configured. Use this entry point alone for a shared database. The starter in `src/main.cor` deliberately permits anonymous manual saves for the local exercise.

To discover the action for an existing proposal, POST its `proposal_key` as a form field to `/proposals/context` with the reviewer's session cookie and CSRF header. An owner with current review permission receives the same `apply_reviewed_titles` form with three empty title fields. Discovery keeps the key bound to that proposal and leaves the titles and revisions in storage. A peer reviewer gets a page without the form. An expired session receives HTTP 401 and loss of review permission produces HTTP 403. To expose this proposal to a local MCP host, run `python scripts/reading_review_mcp.py --app-port PORT` and enter its key at the prompt. Configure the printed loopback endpoint with the calling reviewer's session cookie and CSRF header. The adapter binds the proposal when it starts. It discovers the three editable string fields from the named form and rechecks discovery before each call. Have the host show the three edits for confirmation before submitting them. The adapter submits the same `/actions/apply_reviewed_titles` form as the reviewer. It returns the action's typed `result` as JSON text. The browser displays the companion `message`. Existing HTML and JSON routes preserve their original responses.

To exercise the adapter in a disposable installation, install `mcp==1.30.0` in a Python environment and run `python scripts/verify_reading_list.py PATH_TO_CORVID --http-only --remote-mcp`. The SDK client negotiated protocol version 2025-06-18. The packaged trial exercised revocation after discovery, a concurrent shelf edit and retry after restarting both processes.

Choose **Suggest three titles** in a reviewer session. The review page shows each original title beside its editable replacement. Keep that page open, save a manual edit to shelf 2 in an editor session, then choose **Apply reviewed titles**. The receipt identifies each saved shelf and each shelf whose title changed during review.

The server reads all three revisions in one query before calling the model. Migration `002_proposals.sql` adds revisions to existing shelves and stores the review key with each shelf's original revision. Applying a review checks the revisions, updates eligible titles and records the submitted titles and per-shelf outcomes in one SQLite write transaction. Resubmitting the same review returns the recorded outcomes. Starting another review generates a new key. The HTML receipt and typed JSON result both call `apply_result`.

The packaged HTTP exercise discarded the committed response body, restarted the server and retried. Shelf 2 kept the manual edit, shelves 1 and 3 advanced once, and changing a submitted title on retry returned `KeyConflict`. The review and both apply routes require `shelves.review` at execution. Manual save requires `shelves.edit`. Migration `003_proposal_owner.sql` binds new previews to the verified actor ID. Older anonymous previews require a new review. The page sends the session's CSRF token with each form POST. The HTTP trial revoked the reviewer's role between preview and apply, observed HTTP 403 on both apply routes, and verified unchanged titles and revisions. A different reviewer presenting the key received `InvalidProposal`. Revoking the original reviewer's role also denied access to the saved receipt.

### Pause and revise a shelf extraction

From **Shelf extraction progress** in a reviewer session, enter a field to extract from each title and a maximum number of model operations. Starting the job saves all three source titles and their revisions in one transaction. The progress page shows the latest job for the signed-in reviewer. Use **Refresh progress** to read the next checkpoint.

From the same migrated package directory, configure a loopback model and run the worker in a second terminal. The schedule gives the worker one extraction opportunity per minute. To process one shelf immediately, run the CLI entry point once.

```sh
corvid schedule run --source src/extract.cor --workers 1
# One shelf through the CLI
corvid run --target interp src/extract.cor
```

Choose **Pause** while a shelf is in flight. A reserved extraction can finish, and each new worker checks the pause before reserving a shelf. Refresh after the current extraction finishes. Enter a correction for the completed shelf and a revised instruction, then choose **Save revision**. Restart the worker from the same directory and choose **Resume**. The page keeps the original model field, instruction and source revision beside the human correction. Remaining shelves use the revised instruction. Closing the progress page leaves the saved job available to its worker.

Each attempt reserves one operation before the prompt runs. Concurrent workers and retries use the same counter. A worker that loses its 45-second reservation cannot overwrite a later result. Recovery spends another operation if one remains. An exhausted budget marks remaining shelves as skipped. The optional per-operation price displays an estimate in millionths of a US dollar. Provider billing is unavailable for this prompt.

The packaged HTTP trial used two operations across three shelves. It verified a paused worker restart, a source edit after extraction, the saved correction and a skipped shelf. A separate job retried an empty result through the CLI and exhausted the same job budget. Browser verification of the close-and-reopen workflow is pending.

### Try a typed suggestion

Run the verification script above for a credential-free exercise. Its loopback Chat Completions fixture can return a typed action, produce malformed output, or hold a request open until the client cancels. To choose your own titles interactively, start a local OpenAI-compatible model that supports structured output. Set `CORVID_MODEL` to `openai-compat:http://127.0.0.1:8080/v1:local-model` before starting the packaged server, substituting your local port and model name.

Open a shelf and choose **Suggest a title**. The original edit form stays available while the request runs. Cancel a pending request with **Cancel suggestion**. After a malformed response, choose **Suggest a title** again. On success, review the second form, edit the proposed title if desired, and choose **Apply suggestion**. Returning to the list without submitting discards the preview. Follow the decision from the typed prompt to the save handler in the [first-agent exercise](10-agents.md#your-first-agent-in-the-reading-list).

### Trace a suggestion and replay its preview

Open **Suggestion trace** beneath the proposed title. For a two-call suggestion, the first `recommend` chose `Lookup`. The trace shows the shelf number, the title read from the request's snapshot and the final `Suggest` result. A direct suggestion skips the lookup. The disclosure belongs to that preview, so two open tabs can be inspected separately.

To make a regression from a successful suggestion, save the HTML response body for that one `POST /suggest` request from the browser's Network panel as `preview.html`. Keep the raw response local because the form and trace contain the original titles. From the repository root, run the following commands with your scaffolded project in `reading-list` and a new output directory named `regression`.

```powershell
python scripts/promote_reading_suggestion.py preview.html regression
Copy-Item regression/suggestion.jsonl reading-list/src
Get-Content reading-list/src/main.cor,regression/suggestion-test.cor -Encoding utf8 | Set-Content reading-list/src/suggestion-test.cor -Encoding utf8
cd reading-list
corvid test src/suggestion-test.cor
```

The exporter keeps the recorded action sequence, shelf arguments, title equality and HTML-escaping cases. It substitutes example text for the titles. The generated test supplies an in-memory shelf snapshot and runs the same suggestion agent and form renderer as the HTTP route. Corvid's `from_trace` runtime matches the prompt inputs, supplies the recorded decisions and quarantines external writes. Inspect the assertions for the selected shelf, escaped title, save action and lookup branch.

The browser trial captures the response to the click that displayed the trace. It generates the regression from that response and runs it after shutting down the loopback model. Run `python scripts/verify_reading_list.py path/to/corvid --channel chrome --work-dir browser-trial` to keep the files. Changing the second prompt's context failed the regression. Adding a call to the save handler also failed, and every shelf retained its title and revision. Run `python scripts/verify_reading_list.py path/to/corvid --http-only --work-dir reading-trial` to retain the generated fixture and suite for inspection.

## Displaying a streamed answer

```corvid interp
# src/main.cor
import "std:ui" as ui

prompt answer(topic: String) -> Stream<String>:
    "{topic}"

traces: none

server help:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return ui.page("Help", [ui.stream_text("Answer", "/answer")])

    route GET "/answer" -> json Stream<String>:
        return answer("Explain the search feature")
```

Set `CORVID_MODEL` to your streaming provider and run `corvid serve src/main.cor`. Open the root page and press Start. The answer appears as chunks arrive. Cancel closes the connection and keeps the text already received. If the connection fails, Start again makes a fresh request and clears the old answer. Leaving the page closes an active stream. The path argument is an application-relative GET URL on the same origin. Each message must carry a JSON string. The Corvid server sends the completion and error events and serves the browser module.

Each answer view owns its connection. Removing the view while an answer is arriving closes the stream and leaves the received text in the view. If you mount that view again, press **Start again** to request a fresh answer.

## Displaying typed stream rows

Pass a named row function to `ui.stream` when each item needs its own view. Given a declared `GET /review/issues` route returning `json Stream<Issue>`, the page can include this view.

```corvid-fragment
calc issue_row(issue: Issue) -> ui.View:
    return ui.link(issue.file + ": " + issue.message, "#details")

calc findings() -> ui.View:
    return ui.stream("GET /review/issues", issue_row)
```

Start opens the declared route. Each arriving item adds one row, so a link in the first row is usable while later rows are pending. Cancel closes the read. A failure keeps delivered rows and displays the terminal status. Removing the view closes its connection. Starting again clears the rows and makes a fresh request.

The first version accepts fixed GET routes without inputs. Items may be strings or local records and choices composed of those types. Renderers can read record fields, concatenate strings, bind locals, match choice payloads and call local row helpers and compatible `std:ui` builders such as `ui.text` and `ui.link`. The compiler reports unsupported expressions and server calls at the renderer. Other item shapes, functions in imported application modules and parameterized routes are planned. [Choice renderer and runnable checks](../proposals/typed-stream-views.md)

## Packaging an interactive application

Place the server in `src/main.cor`. Use `ui.link` with a trusted application path to navigate between pages.

```corvid interp
import "std:ui" as ui

prompt answer(topic: String) -> Stream<String>:
    "{topic}"

traces: none

server notes:
    timeout: 30s
    page language: "en"

    route GET "/" -> html:
        return ui.page("Notes", [ui.link("Open workspace", "/notes/workspace")])

    route GET "/notes/workspace" -> html:
        count = ui.int_state("Notes reviewed", 0, [ui.action("Review", "increment")])
        answer_view = ui.stream_text("Answer", "/answer")
        return ui.interactive_page("Workspace", [count, answer_view, ui.link("Home", "/")])

    route GET "/answer" -> json Stream<String>:
        return answer("Explain the search feature")
```

Define the button handler in `src/events.cor`.

```corvid
agent increment(current: Int) -> Int:
    return current + 1
```

Run `corvid build src/main.cor --target web` from the project root. The build checks the staged application, compiles the browser handler, and writes `target/web.tar`. Extract the archive into an empty directory. From that directory, set the model configuration and run `corvid serve src/main.cor` with the matching Corvid CLI. Open the root page and follow **Open workspace** to use the counter and the streamed answer.

The archive includes Corvid and Python source files under `src/`, the project manifest and lockfile when present, root `tools.py` when present, SQL files under `migrations/`, and the compiled JavaScript and WebAssembly pair when `src/events.cor` exists. The CLI supplies the streaming module. Supply external providers, runtime credentials, host dependencies and application data in the destination environment.

## A component with named state (prototype)

The compiler accepts the short counter directly in a project's `src/main.cor`. From `examples/reading_counter`, run `corvid check` and `corvid build src/main.cor --target web`. The web package gives a single component its own page and includes its compiled click handlers. A project with an explicit server can compose the component as a view. [Native counter](../../examples/reading_counter/src/main.cor)

Each copy of a component owns its state. In this example both buttons update the same count. Mounting a second counter gives it its own count. Reloading starts each counter at zero.

```text
component ReadingCounter:
    state pages_read = 0

    text("Pages read this session: {pages_read}")

    button("Read one page") on click:
        pages_read += 1

    button("Read two pages") on click:
        pages_read += 2
```

The initializer `0` gives the state its integer type. You can also write `state pages_read: Int = 0`. The braces in the text display the current value. Each assignment runs when its button is activated, including by keyboard. To count five pages per click, change the label to `Read five pages` and the assignment to `pages_read += 5`.

The prototype supports one nonnegative integer initializer, one labeled output ending in the state reference, and one or more buttons that add a nonnegative integer literal. It generates an ordinary Corvid view and typed browser handlers, then uses Corvid's web packager. The generated host composes two instances using ordinary function calls. The click handlers run locally. AI action exposure is a separate design decision.

From the repository root, use a new output directory and the path to your built CLI (shown here for Windows).

```shell
python scripts/prototype_named_state.py examples/named_state/reading_counter.view counter-app --cli target/debug/corvid.exe
```

The package is written to `counter-app/target/web.tar`. With Python Playwright and Edge installed, run `python scripts/verify_named_state.py target/debug/corvid.exe` to exercise the packaged page. [Editable example](../../examples/named_state/reading_counter.view)

### Navigation and visibility design

For future component examples, use a link when the reader chooses a destination, as in `link("Reading history", to: ReadingHistory)`. Use an ordinary `if` around content that appears conditionally. Reserve `open ReadingHistory` for navigation initiated by code and `on open:` for work that should run once when a component instance first appears. These are design directions for a future navigation example. The counter prototype implements named state, text, buttons and click handlers.

### Sharing a component with another app

Use `import "std:ui" as ui` inside a component that will be published. The compiler supplies the standard library even after the component moves to a registry. Export the component and its input type with `public`. The consuming screen can pass a typed value and its own form action. On an interactive page, standard change-submit selects work without a custom browser module. [Publisher exercise](../reference/package-imports.md#publishing-a-component-with-standard-library-dependencies)

### Use a browser calendar in a Corvid form

The booking screen imports its picker on one line.

```corvid-fragment
import "./pickers" use calendar_picker as picker
```

Change `calendar_picker` to `native_picker` to use the browser's date control. Both pickers take the saved date and return a view. The server receives the same `Booking` value and checks the date before writing to SQLite. [Booking application](../../examples/booking/src/main.cor)

Use `ui.date_field(label, name, initial)` for a required date input. On an interactive page, `ui.bind_field(field, component)` connects that input to a custom element with a string `value` property and a `change` event. The example loads a pinned Cally module with an integrity hash. The native input remains usable if the download fails. [Picker definitions](../../examples/booking/src/pickers.cor)

The picker owns its event listeners. Removing the bound view disconnects the calendar from the field and the form. When you put the view into another form, the calendar reads the field's current value and follows resets on that form.

Wrap the picker and submit button in `ui.agent_post_form(name, description, path, controls)` to expose the form in a WebMCP-capable browser. Chrome derives the tool argument from the named field. The person can review the filled date and submit it. The tool receives the server's receipt. Run `python scripts/verify_booking.py target/debug/corvid.exe --channel chrome` with Python Playwright, Chrome and network access to the calendar module. [Browser trial](../../scripts/verify_booking.py)

### Embed a Corvid counter in a JavaScript app

Write the initial view in `src/component.cor`. Its entry agent returns the HTML from ordinary Corvid view helpers. Put browser handlers in `src/events.cor`. In the [reading counter](../../examples/embedded_counter/src/component.cor), the button calls a Corvid handler that adds one to the current count.

From the checkout root, export the component with a CLI built from this branch:

```shell
python scripts/export_browser_component.py examples/embedded_counter --cli target/debug/corvid.exe
```

Copy the resulting `target/wasm/` directory into your site's static assets, for example at `./widgets/counter/`. Register its default export once in your JavaScript entry module:

```js
import ReadingCounter from "./widgets/counter/index.js";
customElements.define("reading-counter", ReadingCounter);
```

Place `<reading-counter></reading-counter>` wherever the control belongs. Each instance owns its shadow DOM and count. Moving an instance preserves its state. Reloading creates fresh instances. The host serves static files over HTTP, including the generated JavaScript and WebAssembly. It needs no running Corvid service. [Complete HTML host](../../examples/embedded_counter/index.html)

The exporter renders trusted component markup at build time. The generated events module provides `componentElement(html)`, which returns a custom element class and binds Corvid state controls when an instance first connects. This example covers locally managed state and keyboard actions. To run the browser trial with Python Playwright and Chrome, use `python scripts/verify_embedded_counter.py target/debug/corvid.exe`.

### Read a compressed note with a typed JavaScript package

Return a file importer as the root view of an exported component. The module path is relative to the generated `events.js`. Pass the JavaScript export name and a typed Corvid callback.

```corvid-fragment
import "std:ui" as ui
import "std:ui" use View
import "./events" use imported_text

agent main() -> String:
    picker = View("<label>Import a compressed note<input type='file'></label>")
    field = ui.module_field(picker, "./read_note.js", "readNote", imported_text())
    return field.html
```

Define `browser callback imported_text(text: String) -> String` in `src/events.cor`. The example returns the note verbatim. Calling `imported_text()` while building the view supplies a `ui.TextCallback` binding. In the TypeScript reader, import `CorvidFieldReader` from the generated `events.js` declarations. Its first argument is the control's string value, or for a file input, the first `File` or `null` when cleared. Its second argument calls your compiled Corvid handler. Return a string directly or return a promise for it.

The note reader imports `Gunzip` and the `FlateStreamHandler` type from `fflate` 0.8.2. It awaits the file bytes, passes a `Uint8Array` to the decoder and calls the Corvid handler with the decoded UTF-8 text. A damaged archive leaves the previous note in place and shows the reader name, Corvid handler location and underlying error. [TypeScript reader](../../examples/compressed_note/read_note.ts)

Register the default export from `target/wasm/index.js` as `compressed-note`. Pass a hint as light DOM and bind the element to an editable field:

```corvid-fragment
field = ui.text_area("Note", "note", "Draft")
importer = View("<compressed-note><span slot='hint'>Choose a gzip file.</span></compressed-note>")
return ui.interactive_page("Import a note", [modules, ui.bind_field(field, importer)])
```

The host writes the element's string `value` when someone edits the text area. A successful import emits a bubbling, composed `change` event so the host can read the new value. The host's import map resolves `fflate` to the local browser ESM file copied from the locked npm package. Corvid renders the host HTML at build time. The file, package and callback run in the browser. [Complete host](../../examples/compressed_note/src/host.cor)

From the repository root, use Node.js 22 or newer, npm, Python and a built Corvid CLI to prepare and serve the standalone example:

```shell
python scripts/verify_compressed_note.py --cli target/debug/corvid.exe --build-only
python -m http.server 8000 --bind 127.0.0.1 --directory examples/compressed_note/target/note-host
```

Open `http://127.0.0.1:8000/` and choose a gzip-compressed UTF-8 note. To run the same build and exercise the field in Edge, use `python scripts/verify_compressed_note.py --cli target/debug/corvid.exe --channel msedge` with Python Playwright installed.

## Draw pixel strokes in a worker

From `examples/drawing_editor`, build the stroke module and serve the example on loopback.

```sh
corvid check src/stroke.cor
corvid build src/stroke.cor --target wasm
npm ci
npm test
python -m http.server 8000 --bind 127.0.0.1
```

Open `http://127.0.0.1:8000/` and drag across the canvas when “Drag to draw” appears. A tap should paint one cell. The page maps pointer coordinates onto a 96 × 64 grid and captures the pointer until the stroke ends. The module worker loads the generated Wasm wrapper, calls Corvid to interpolate the cells between consecutive positions, and transfers a typed array back to the canvas.

Wait for “Drawing saved.” before reloading. Each worker response writes its painted coordinates to IndexedDB in one transaction. Repainting the same cell reuses its key, so two tabs can add strokes without overwriting each other's saved marks. The editor loads the keys before enabling pointer input. If storage is unavailable, you can still draw for the current session.

To try offline drawing, wait for “Ready for offline reload.” and stop the local HTTP server. Reload the same URL, add another mark, wait for the save and reload again. The service worker caches the HTML, JavaScript modules and compiled Wasm. When changing those files, bump the cache version in `offline.js`, restart the server and close older editor tabs so the update can activate. Offline setup requires a first online visit over HTTPS or loopback.

The first time you open an older sketch, close other sketchbook tabs if prompted. The editor keeps its existing marks and queues them for upload in the same database upgrade. Each subsequent stroke saves its marks and queues them together. A newer database version requires reloading a compatible editor.

To share a sketch, the host must serve a writable `./sketch.json` with conditional HTTP writes. A static file server supports local drawing and offline reloads. When an upload fails, the sync message explains the failure and the queue survives a reload. Reconnect or choose **Sync drawing** to retry. When two people paint the same pixel, it stays painted. Distinct marks from both sketches survive a revision conflict.

The browser adapter in `drawing-store.js` opens storage with `openDrawing(onBlocked)`, reads saved coordinate pairs with `restoreCells(db)`, and saves a worker's flat coordinate array with `saveCells(db, cells)`. On startup and reconnect, `synchronizeDrawing(db, resource)` reads the shared sketch, merges queued marks, and acknowledges the upload. The [drawing storage reference](../reference/reference-apps.md#drawing-editor-storage) describes the host contract.

The Node tests use the generated worker and an in-memory IndexedDB. With Python Playwright and Edge installed, run `python scripts/verify_drawing_editor.py --cli target/debug/corvid.exe --channel msedge` from the repository root. The script builds the Wasm module and serves a conditional HTTP test resource. It checks a blocked upgrade, two offline tabs, a conflicting write on reconnect, and recovery after a shell update fails to install.

## Edit landscape tiles with a WebGL canvas

From the repository root, build the example and serve it on loopback.

```sh
python scripts/verify_scene_editor.py --cli target/debug/corvid.exe --build-only
python -m http.server 8000 --bind 127.0.0.1 --directory examples/scene_editor
```

Open `http://127.0.0.1:8000/`. Drag to pan, zoom in, then click a tile. Move it with the directional buttons and choose **Undo move** to return it to its previous world coordinates. Undo works across tile selections and preserves the current view. The labeled selector, pan and zoom buttons, and tile position list let you make the same edits with a keyboard, including while graphics are unavailable.

The module worker loads the Corvid viewport from Wasm. For each axis, `screen_position(world, scale, offset)` multiplies the world coordinate by the zoom level and adds the pan in CSS pixels. The worker uses `contains_pixel(pixel, start, size)` on both axes to pick the topmost tile. The far edge belongs to the next cell. `zoom_level(current, change)` limits magnification to 1–4. The main thread schedules a single pending animation frame for scene, size and density updates. WebGL draws the tiles in device pixels. After context restoration it redraws from the worker's latest scene.

Choose **Start camera** for a local muted preview. Denying access leaves the editor usable. **Stop camera** releases the tracks. To exercise the browser paths with Python Playwright and Edge, run `python scripts/verify_scene_editor.py --cli target/debug/corvid.exe --channel msedge`. The trial uses a synthetic camera, a display scale factor of two and the WebGL context loss extension. [Example source](../../examples/scene_editor)

### Check the storefront across browsers and devices

Run the packaged storefront trial with Python Playwright. Install its Firefox and WebKit engines with `python -m playwright install firefox webkit` and use an installed Google Chrome for the Chromium check.

```shell
python scripts/verify_storefront.py target/debug/corvid.exe --channel chrome
python scripts/verify_storefront.py target/debug/corvid.exe --browser firefox
python scripts/verify_storefront.py target/debug/corvid.exe --browser webkit
```

Each engine checks keyboard navigation, checkout at widths of 320 and 960 pixels, and the two picker screens with and without scripting. Chrome and WebKit also run touch-device simulations. Corvid's `ui.link` uses a native anchor with `tabindex="0"` so a link participates in normal keyboard focus order in the tested WebKit configuration.

For a physical iPhone trial, open the packaged storefront on a reachable test origin in Safari. Tap **Open cart**, then **Notebook quantity**. Check that the numeric keyboard appears. Replace the quantity with **12**, leave the pencil quantity at **1**, dismiss the keyboard, tap **Move Notebook later**, then **Checkout**. Expect **Total: 5525 cents**. Record the iOS version, whether each control was reachable and the displayed total.

For a screen-reader trial, listen for **Open cart**, **Notebook quantity**, the move button's label and the updated position when the notebook moves. The Windows Narrator run on November 23 confirmed the link, quantity and position. The move button's exact spoken label still needs confirmation. Narrator's speech recap can be used to check a phrase. [Microsoft Narrator guide](https://support.microsoft.com/en-us/accessibility/windows/narrator/complete-guide-to-narrator)

### Debug a browser calculation

When a browser handler hits a failing integer division or remainder, the message identifies the expression that failed. For example, entering two notebooks in the deliberately broken storefront trial gives this message in Chrome.

```text
Corvid handler notebook_cents failed: divide by zero at src/pricing.cor:4:12 in line_total (integer division)
```

Open `src/pricing.cor` at line 4, column 12. The cart called `notebook_cents`, which called `line_total` in that file. Its divisor was `quantity - 2`. For this cart the line total is simply `quantity * unit_price`. After changing that line and rebuilding, the same two notebooks cost 900 cents and checkout with one pencil totals 1,025 cents.

With Python Playwright and its three browser engines installed, run `python scripts/verify_browser_diagnostics.py target/debug/corvid.exe` from the repository root. Pass `--channel chrome` to use installed Chrome. The trial triggers both operations, checks their individual source locations and completes checkout with the corrected calculation in Chromium, Firefox and WebKit.

### Browser asset caching

Build the web package and serve its extracted contents with `corvid serve`. The loader keeps its stable URL, `/target/wasm/events.js`. Browsers can send its ETag on subsequent visits. When the bytes are unchanged, the server responds with HTTP 304 and an empty body.

When the page needs Wasm, the loader requests `events.wasm?v=<SHA-256>`, where the version identifies the exact compiled bytes. Corvid serves that URL with a one-year immutable cache policy. A backend-only edit can reuse both assets. A change to the Wasm produces a new URL and updates the loader automatically. Keep the full query string in any CDN cache key. An uncached request for a previous build's hash receives HTTP 404 from the new server. Reloading the page retrieves the current loader.

Run `python scripts/verify_browser_cache.py target/debug/corvid.exe --channel chrome` with Python Playwright, installed Chrome, Firefox and WebKit. The trial serves three extracted packages at one local origin and records the actual browser requests using persistent profiles.

### Small integer handlers in the browser

Write the calculation once in `src/events.cor`. For example:

```corvid
public agent line_cents(quantity: Int) -> Int:
    return quantity * 450
```

The compiler can emit JavaScript for a single return expression using integer parameters, integer literals, addition, subtraction and multiplication. Each operation keeps the browser backend's signed 64-bit result. Calls, branches, division, remainder and other operations use the existing Wasm implementation. The application author uses the same Corvid syntax for either path.

A packaged standard page containing quantity fields, optional keyed lists, and the standard event script at the end of its content can load `events.quantity.js`. It binds the fields and reordering controls and can run eligible handlers directly, even if another function in the module needs Wasm. A field referencing a different handler can load the general entrypoint. Pages that also use state panels, form enhancements, assistant controls or custom scripts keep the general bindings.

From JavaScript, the public `instantiate(hostOrImports, options)` function still returns the handler object. An eligible events module uses JavaScript automatically if all its handlers qualify. Use `instantiate({}, {backend: "wasm", trace: events})` to force Wasm for comparison or `instantiate({}, {trace: events})` to record the automatic path, where `events` is an array. Both report run arguments, results and failures. Browser integer arguments and results use `bigint`. [Performance measurements](../guides/performance.md#compiled-browser-handlers)

### Reordering long lists

The standard keyed list keeps keyboard focus on the moved row and announces its current position. In generated lists the browser runtime obtains an interior row's position directly from the DOM, avoiding a JavaScript copy of all sibling elements on every move. It counts only elements when hand-authored markup introduces whitespace or comments. The position follows the live order even after application code moves rows. [Browser measurements](../guides/performance.md#reordering-long-lists)

## Drawing and resizing with a Stroke

A drag handler receives two points measured in local pixels. Read their integer coordinates as `stroke.start.x`, `stroke.start.y`, `stroke.end.x`, and `stroke.end.y`. Each mounted component owns its integer state. Reloading the page restores the initial value.

```corvid interp
component Sketch:
    state marks = 0
    text("Brush marks: {marks}")
    canvas(320, 160)
    on drag(stroke: Stroke):
        line(stroke.start, stroke.end)
        marks += 1
```

On a canvas, pressing the pointer makes a dot. Moving it emits a segment from the previous sample. Arrow keys move the drawing cursor one pixel, or ten with Shift. The optional `line` statement paints the segment. The state assignment runs once per segment.

```corvid interp
import "std:ui" as ui

component Sidebar:
    state width = 200
    text("Panel width: {width}")
    panel(width, 96, 480, [ui.text("Notes")])
    on drag(stroke: Stroke):
        width += stroke.end.x - stroke.start.x
```

The panel takes its width state, minimum and maximum widths, and a list of child views. Drag its separator or focus it and use Left and Right to resize. The width stays inside the declared bounds.

To expose a mounted instance to a compatible assistant, wrap it in `ui.assistant_drag(Sketch(), "add_stroke", "Draw a line between two canvas points.")`. Choose a unique tool name per instance on the page. The tool accepts the same start and end points as the local handler and returns the updated state as decimal text. See the [complete app](../../examples/pointer_components/src/main.cor).

## Build a color picker from a record

The [RGB picker](../../examples/rgb_picker/src/color_picker.cor) is an ordinary function returning a view. Its author chooses the record, layout, controls, and preview. Each slider name matches a field of the record.

```corvid-fragment
public type Color:
    red: Int where between(0, 255)
    green: Int where between(0, 255)
    blue: Int where between(0, 255)

public calc ColorPicker(color: Color, path: String) -> ui.View:
    red = ui.slider("Red", "red", color.red, 0, 255)
    green = ui.slider("Green", "green", color.green, 0, 255)
    blue = ui.slider("Blue", "blue", color.blue, 0, 255)
    return ui.selection(path, ui.stack([red, green, blue]), selected_color(color))
```

The page mounts the picker inside `ui.interactive_page`. A pointer or keyboard change sends the three current values to the same-origin form route. Corvid decodes and validates the record, then calls the application's renderer.

```corvid-fragment
route POST "/color" form Color -> html:
    return selected_color(body).html
```

Return a trusted view fragment from this route. The browser updates only that picker's preview and keeps keyboard focus. A failed request restores the last accepted values. Treat the route as a preview calculation because multiple selections can overlap in flight.

Use `ui.assistant_selection(picker, "select_color", "Choose an RGB color.")` to publish a mounted instance's selection action to a compatible browser assistant. The assistant supplies all three named integers and receives the preview's text. Each picker can use its own action name. The [complete page](../../examples/rgb_picker/src/main.cor) shows how to mount it.

## Keep a record in browser memory

The [RGB picker](../../examples/rgb_picker/src/color_picker.cor) opens with a local editor at `/`. Declare the record once, including each field's valid range. Inside the component, `browser state selected = color` takes the initial value and its declared bounds from the record. Backend code can use the same `Color` type.

```corvid interp
import "std:ui" as ui

public type Color:
    red: Int where between(0, 255)
    green: Int where between(0, 255)
    blue: Int where between(0, 255)

public calc LocalColorPicker(color: Color) -> ui.View:
    browser state selected = color
    controls = ui.stack([
        ui.local_slider("Red", bind selected.red),
        ui.local_slider("Green", bind selected.green),
        ui.local_slider("Blue", bind selected.blue)
    ])
    preview = ui.row([
        ui.record_swatch(bind selected.red, bind selected.green, bind selected.blue),
        ui.record_text("RGB {red}, {green}, {blue}")
    ])
    return ui.local_selection(selected, controls, preview)
```

Mount it on an interactive page. Each instance owns a separate record in browser memory. Slider movement updates the preview during the gesture. Wrapping the editor with `ui.assistant_selection` exposes one action taking a complete record. Both input paths validate the candidate before updating the preview. The initial page and runtime must load online. Edits then work disconnected until you close or reload the page. For a server-computed preview, the same app offers the earlier form example at `/server`.

## Edit agent settings offline

The [agent settings editor](../../examples/agent_settings/src/main.cor) defines one model for both human and assistant input.

```corvid
choice RunMode:
    Manual
    Scheduled

type AgentProfile:
    name: String where len_between(1, 60)

type AgentTools:
    web_search: Bool
    search_limit: Int where between(1, 20)

type AgentSettings:
    profile: AgentProfile
    tools: AgentTools
    mode: RunMode
    interval_minutes: Int where between(1, 60)
    retries: Int where between(0, 5)
```

Declare the state in the component and bind each control to a field. Editing `profile.name` preserves the other settings. Preview text can read the same path with `{profile.name}`.

```corvid-fragment
browser state settings = initial
controls = ui.grid:
    ui.field("Agent name", bind settings.profile.name)
    ui.checkbox("Allow web search", bind settings.tools.web_search)
    if settings.tools.web_search:
        ui.field("Search result limit", bind settings.tools.search_limit)
    ui.segmented_choice("Run mode", bind settings.mode)
    if settings.mode == Scheduled:
        ui.field("Interval in minutes", bind settings.interval_minutes)
    ui.field("Retry limit", bind settings.retries)
```

A typo such as `bind settings.mdoe` fails compilation. Binding the checkbox directly to `settings.profile.name` also fails because that field is text. For a dropdown, use `ui.field("Run mode", bind settings.mode)`. For adjacent radio options, use `ui.segmented_choice` as above. Both edit the same `RunMode` value and expose the same assistant action.

Select **Allow web search** to reveal the search result limit. Clearing the checkbox hides the limit and preserves its value. Choose **Scheduled** to reveal the interval, change it, then switch to **Manual**. Tab skips the hidden interval. Choose **Scheduled** again to recover its value. An assistant changing the mode triggers the same update.

An opted-in assistant supplies a complete record in one call. For example, `{"profile":{"name":"Scout"},"tools":{"web_search":true,"search_limit":5},"mode":"Scheduled","interval_minutes":15,"retries":3}` updates every control and the preview together. Invalid values leave the committed record intact. The editor keeps its values in browser memory until reload. A run mode entered in this example represents a setting. Connecting a scheduler to it is application code.

### Derive two views from a reading plan

The reading plan editor shows a time estimate and a list of page notes. Both read the same `ReadingPlan` record. Change the page count to add or remove pages, select **Review even pages only** to filter them, or select **Newest first** to reverse their order. A note on a page that stays in the list keeps its input element. Removing that page discards its note. [Reading plan](../../examples/reading_plan/src/main.cor)

```corvid-fragment
minutes = ui.derived_value("reading_minutes", [bind plan.pages])
reminder = ui.conditional_view("needs_break", [bind plan.pages, bind plan.even_only], [ui.text("Schedule a break")])
fields = [bind plan.pages, bind plan.even_only, bind plan.newest_first]
notes = ui.projected_rows("Page notes", "visible_pages", "page_number", fields, [
    ui.row_key(), ui.text_field("Note", "note", "")
])
```

Place these views inside `ui.local_selection` on an interactive page. Define the named agents in `src/events.cor`. Each receives the current field values in the order supplied. For example, `needs_break(pages: Int, even_only: Bool) -> Bool` evaluates a compound condition. The sessions output uses a guarded `match` on the page count. For the list, `visible_pages` returns the count and `page_number` takes one additional zero-based index and returns the stable key shown by `ui.row_key()`. [Reading plan projections](../../examples/reading_plan/src/events.cor)

Synchronous edits update the record immediately. The projections render the latest values together at the next microtask checkpoint. Each mounted editor owns its record. Removing a projection unsubscribes it, and reattaching it reads the current record.

### Edit and reorder a list of agents

Open `/agents` in the packaged agent settings example. Each row starts with a record from the application's typed list. The browser keeps its editable values and position until reload.

```corvid-fragment
calc agent_rows(initial: List<WorkspaceAgent>) -> ui.View:
    browser state members = initial
    return ui.stack:
        for agent in members by agent.id:
            ui.field("Agent name", bind agent.name)
            ui.checkbox("Enabled", bind agent.enabled)

calc agent_list(workspace: Workspace) -> ui.View:
    new_agent = WorkspaceAgent("agent", "New agent", true)
    editor = ui.list_editor(agent_rows(workspace.agents), agent_rows([new_agent]), "Add agent", "Remove agent")
    return ui.assistant_reorder(editor, "move_agent", "Move an agent up or down by its ID.")
```

Give each agent a unique, nonempty string ID. Use editable fields such as the name for the controls and keep the ID stable. Start editing the second name and press Alt+Up. The row moves with the caret. An assistant can call the opted-in action with `{"key":"writer","direction":"up"}` to make the same move while the user is typing. On an editable list, calling the reorder action with `{}` returns the current IDs in display order.

The context contains only string IDs. Names and enabled settings stay in the editor. Disabling a row's **Move earlier** button also disables that move through Alt+Up and the assistant. Removing the row invalidates requests for its ID. Moving the list outside its exposing wrapper invalidates the cached tool.

**Add agent** creates a row from the supplied template, including its initial name and enabled setting. The template key supplies the prefix for new IDs such as `agent-1` and `agent-2`. **Remove agent** removes just that row. If you remove the last row, the Add button remains available. Use `ui.value(bind agent.id)` when displaying the generated ID.

### Show a field in a custom live preview

Use `ui.value` to place an editable field's current value inside a view you design. For example, a nameplate can accept a view and place it beside a label.

```corvid-fragment
calc nameplate(name: ui.View) -> ui.View:
    return ui.row:
        ui.text("Agent name")
        name

calc name_editor(initial: AgentProfile) -> ui.View:
    browser state profile = initial
    control = ui.field("Agent name", bind profile.name)
    preview = nameplate(ui.value(bind profile.name))
    return ui.local_selection(profile, control, preview)
```

The nameplate updates as the user types or an opted-in assistant submits a valid change. The browser writes the name as plain text and keeps the input focused. Use the same pattern for nested fields, booleans, bounded integers, and named choices. The layout function runs when the page is rendered. Only the bound text needs to change during editing.

A field may be optional. Declare `note: Option<String> where len_between(1, 80)` and bind it with `ui.field("Note", bind profile.note)`. Its control is never required: emptying it leaves the field holding `None`, as an empty control on a posted form does, and a value the rule refuses is told the same sentence the posted form says, "Note: Write text of 1 to 80 characters." An optional whole number is a number field with the rule's range, and an optional choice or `Bool` is a list whose first option is empty. An assistant sends `null` for a field that holds nothing.

### Give a custom container the same syntax

A child block passes one list to the function named before the colon. Each line adds one child. A nested block adds the view returned by its container.

```corvid interp
import "std:ui" as ui

calc settings_panel(children: List<ui.View>) -> ui.View:
    return ui.stack(children)

calc panel_preview() -> ui.View:
    return settings_panel:
        ui.text("Agent settings")
        ui.row:
            ui.text("Manual")
            ui.text("Scheduled")
```

Use `settings_panel(children)` or `ui.grid(children)` when you already have a list, including a list built in a loop. Use `ui.grid([])` for an empty grid.

### Use a browser API newer than Corvid

The file preview reads a selected UTF-8 file, decodes its bytes in a worker, and lets the reader copy the preview. The Corvid page supplies the controls and owns the element that uses the browser APIs. Its events module declares two synchronous element methods and calls them from lifecycle handlers. [Page](../../examples/file_preview/src/main.cor) · [Lifecycle handlers](../../examples/file_preview/src/events.cor)

```corvid interp
tool start_preview() -> Nothing
tool stop_preview() -> Nothing

browser lifecycle open_preview() -> Nothing:
    start_preview()

browser lifecycle close_preview() -> Nothing:
    stop_preview()
```

Implement those methods on the custom element registered by your browser module. Pass the element and the two handlers to `ui.owned_element(panel, open_preview(), close_preview())`. In this example, setup subscribes to file selections and observes preview text changes to enable the Copy button. Release removes the listeners, disconnects the observer, terminates the worker, and invalidates pending reads and clipboard completions. [Browser module](../../examples/file_preview/file_preview.ts)

To add a browser operation, copy its signature from the platform specification into a partial interface. The example derives `BlobBinding.arrayBuffer()` and `ClipboardBinding.writeText(data)` from its IDL file. Assigning a browser object to the generated interface checks the adapter against that contract. The browser still controls availability and permission. Call clipboard methods from the click handler and handle promise rejection while the selectable text is still on screen. [IDL input](../../examples/file_preview/file_access.webidl) · [Binding reference](../reference/function-usage.md#browser-api-extension-bindings)

For example, a browser may ship `Blob.bytes()` before your installed toolchain declares it. In your browser module, declare a local capability with `type ReadableBytes = Blob & { bytes?: () => Promise<Uint8Array> }`. Accept a `ReadableBytes` value, check `typeof blob.bytes === "function"` before calling it, and otherwise read `new Uint8Array(await blob.arrayBuffer())` where available. Handle a rejected read just like the existing preview. The Corvid lifecycle declarations stay the same when you extend the adapter. [File API](https://w3c.github.io/FileAPI/#blob-section)

From the repository root, build the example with `python scripts/verify_file_preview.py --cli target/debug/corvid.exe --build-only`. This requires Node, npm and a built Corvid CLI. Serve it with `python -m http.server --directory examples/file_preview/target/site --bind 127.0.0.1 8000` and open `http://127.0.0.1:8000`. To run the browser assertions, replace `--build-only` with `--channel msedge`.

## Read order activity and upload a CSV

The [orders server](../../examples/orders_api/src/main.cor) declares its request and receipt types in Corvid. Generate their TypeScript definitions with `corvid contract ts-client examples/orders_api/src/main.cor --out generated`. Start the example with `corvid serve examples/orders_api/src/main.cor --mode mock`. In a browser client using the same origin, pass the generated item type when reading a stream and the generated receipt type when sending a file.

```ts
import { CorvidClient } from "@corvid-lang/client";
import type { ImportReceipt, OrderEvent } from "./generated/types";

const client = new CorvidClient({ baseUrl: location.origin });
const controller = new AbortController();
for await (const event of client.routeStream<OrderEvent>("/orders/activity", controller.signal)) {
  console.log(event.id, event.status);
}

// file is a File selected by the user. A progress event counts multipart bytes.
const receipt = await client.upload<ImportReceipt>("/orders/import", file, (loaded, total) => {
  console.log(total ? Math.round(100 * loaded / total) + "%" : loaded + " bytes sent");
}, controller.signal);
console.log(receipt.filename, receipt.bytes);
```

The loop yields one order update per `chunk` and ends on `completed`. Catch a rejected iteration to show an error alongside any updates already received. To handle terminal events individually, iterate the generated `api.route("GET /orders/activity")` and switch on `event.kind`. Call `controller.abort()` when the user cancels. Create a fresh controller for a retry. The upload promise resolves when the server sends its receipt. If the route answers a `Result`, pass the status of its returned error last, `client.upload<...>(path, file, onProgress, signal, 422)`, to receive the `Err` as a value; without it, the `Err` is thrown as a `CorvidError`. `client.request` takes the same last value. The status is `422`, or `409` for a `Conflict`. When cases of the error name statuses of their own with `@status`, pass every one as a list, `[404, 422]`. A search can use the same cancellation mechanism through `client.request<OrderPage>("GET", path, undefined, controller.signal)`. With React, pass the signal from `useCorvidPaginated((cursor, signal) => ...)` to the page request. Its `reset()` discards accumulated items and starts a fresh first page. An older response arriving afterward cannot append items or replace the new error state.

## Display a live board in Corvid

Use the subscription declared by the server as the source of a child loop.
The table supplies the key, including every column of a composite key.

```corvid-fragment
calc card_list(board: Int) -> ui.View:
    return ui.stack:
        for card in ui.live(board_app.cards, board):
            ui.value(bind card.title)
            ui.text_field("Local note", "note", "")
```

The compiler checks `board` against the path declaration and `title` against
the delivered row type. On a server with the WebSocket transport, mounting
the view subscribes with the current session. A new snapshot supplies the
query order. Rows whose keys and revisions match keep their DOM elements,
including the local note input. Removing the view releases its subscription.
A terminal error clears the rows and displays the reason.

The compiler calls `ui.live_rows(server_name, subscription, arguments, content)`
to render the component and its template. Generated TypeScript uses the SDK
function `livePath(template, values)` to encode named path arguments. Run the
markup example with `corvid test sdk/typescript/client/test/boards.cor`.
[Subscription fixture](../../sdk/typescript/client/test/boards.cor)

## Subscribe to a board from TypeScript

For rows from a live database query, the generated TypeScript client gets its
row type and key from the table. For example, in the board fixture the path
segment `{board: Int}` makes `path.board` an integer in the handler. Generate
the client with `corvid contract ts-client sdk/typescript/client/test/boards.cor --out generated`.
Pass the board number and an observer to the resulting method:

```ts
const stop = api.live.board_app.cards(7, {
  rows(cards) { renderTitles(cards.map(card => card.title)); },
  error() { renderTitles([]); },
});
// When the board view unmounts:
stop();
```

Here `renderTitles` is the application's display function. Each update
contains the whole ordered result. The returned function releases this
observer. Live delivery needs a server that answers `live` subscriptions, as `corvid serve` does. [Live client transport](../reference/cli.md#live-client-transport)

## Window a long inventory

For a list of 10,000 storage bins, give each row a fixed height of 32 CSS pixels. Call `first_row(scroll, height)` and `end_row(scroll, viewport, height, count)` to get the half-open range to mount. A spacer the height of the whole inventory keeps the scrollbar stable. Position each row at its index times its height and keep the focused link mounted until focus moves. The example calls `stock(bin)` for the visible quantity using the one-based bin number. [Corvid source](../../examples/windowed_inventory/src/inventory.cor) · [Function reference](../reference/function-usage.md#windowed-inventory-example)

Use Tab to enter the list or table, Page Down to advance one viewport, End to visit the last bin, and Enter to inspect its stock. Back returns to the saved row and offset. The Receive shipment button subscribes to a loopback event stream which appends 32 bins. [Browser adapter](../../examples/windowed_inventory/inventory.js)

Run `python scripts/verify_windowed_inventory.py --cli target/debug/corvid.exe --prepare-only` to build the model, compare it against TypeScript and check the HTTP fixture. The full check uses Node 22.13 or later, Python with Playwright and psutil, installed Firefox and WebKit builds matching Playwright and a Chromium browser. Replace `--prepare-only` with `--channel msedge` for hosted Windows. [Protocol and budgets](../proposals/frontend-windowed-collections.md#measurement-protocol)


## Submit an action from a live page

A form made with `form_for(rename_card, change, "Rename card")` and a generated
TypeScript call such as `await api.rename_card(change)` can share the socket
that supplies the page's live list. Both use the action's declared input and
the signed-in caller's current permissions. Other users see its committed
changes through their subscriptions. Without a compatible live connection the
page still calls the ordinary action endpoint. A stream keeps its stream
endpoint. A lost reply is an unknown outcome: refresh the live state before
deciding to submit again. The generated client rejects that call with
`ActionOutcomeUnknown`.

## Move a project card

Create the example with `corvid new board` and follow its README to start the server. As an editor, Tab to **Move to Done** and press Enter, or drag the card to **Done**. Both submit the same `button_for(move_card, MoveCard(...), label)` form with the revision from the displayed card. The page announces the outcome. If another editor moved first, the form receives a conflict and the board refreshes from the server. The assistant can read the current revision through `list_cards` and propose the same move for confirmation.

## Let an assistant read part of a screen

The board made by `corvid new board` does this for a selection. Each card has a **Select** button, and `read_board` returns the cards and the card the signed-in person has selected as one typed record, `BoardScreen`. The page is built from that action and an assistant may call it, so "move this one to Done" needs no card number and no screenshot. The selection is kept per person, not per browser tab; state that exists only in a tab, such as a half-typed form, does not reach an assistant yet.

On the review desk, the reviewer sees a document, its review status and a personal note. Choose what an assistant may read by returning a smaller record from a protected action.

```corvid-fragment
type ReviewState:
    document: String
    reviewed: Bool

calc review_state(desk: Desk) -> ReviewState:
    return ReviewState(desk.document, desk.reviewed)

action read_review_desk(by: Caller) -> Option<ReviewState> requires permission("desk.use"):
    assistants: allow "Read the current document and review status on my review desk."
    return match current_desk(by):
        Some(desk) -> Some(review_state(desk))
        None -> None
```

The page and the read action both look up the desk using the signed-in person's ID. The page renders the shared fields with `review_state` and displays the note separately. A person can grant their assistant access to `read_review_desk`. After the person presses **Finish review**, calling the same tool again reads the saved change. Revoking the grant makes the next read return HTTP 401. This example shares saved state for one desk per reviewer. [Review desk source](../../examples/review_desk/src/main.cor)

From the repository root, run `python scripts/verify_declared_screen_state.py --cli PATH_TO_CORVID --channel msedge` with Python Playwright and Edge installed. The trial creates two desks in a disposable database. Use `--http-only` to exercise the page, action and assistant protocol over loopback HTTP.

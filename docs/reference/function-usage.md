# Function usage notes and examples

See the [function index](functions.md) for signatures by type and standard-library module.

## String

The encoders and decoders work on the text's UTF-8 bytes. A regex pattern must be a string literal, which the compiler checks. A `RegexMatch` has the fields `text: String`, `start: Int`, `end: Int` and `groups: List<Option<String>>`. `parse_uuid` returns the canonical lowercase hyphenated form. See [Text and encoding](text-and-encoding.md).

## Decimal

- `Decimal.round_half_even(places: Int) -> Decimal`
- `Decimal.round_half_up(places: Int) -> Decimal`
- `Decimal.round_toward_zero(places: Int) -> Decimal`
- `Decimal.round_away_from_zero(places: Int) -> Decimal`
- `Decimal.round_floor(places: Int) -> Decimal`
- `Decimal.round_ceiling(places: Int) -> Decimal`

## Currency and Locale

A string literal where a `Currency` or `Locale` is meant is one the compiler checks against CLDR: `total.format_currency("EUR", "de-DE")`. See [Formatting money](decimal.md#formatting-money).

A number literal is a `Decimal` where a `Decimal` is meant: `price: Decimal = 19.99`, `price * 1.08`. `/` on decimals is written with its rounding, `(total / 3).round_half_even(2)`. Mixing `Decimal` and `Float` is a compile error. See [Exact decimals](decimal.md).

## Duration

- `Duration.whole_hours() -> Int`
- `Duration.whole_minutes() -> Int`
- `Duration.whole_seconds() -> Int`
- `Duration.whole_milliseconds() -> Int`
- `Duration.whole_microseconds() -> Int`
- `Duration.whole_nanoseconds() -> Int`

## ZonedTime

- `ZonedTime.year() -> Int`, `month()`, `day()`, `hour()`, `minute()`, `second()`, `nanosecond()`, `weekday()`, `offset_seconds()`

## TimeZone

A string literal where a `TimeZone` is meant is a zone the compiler checks: `at.in_zone("Europe/Berlin")`. See [Time zones](stdlib/time.md#time-zones).

Instants subtract to a `Duration` and move by one; `time_now()` in `std/time` reads the clock. See [Durations and instants](stdlib/time.md#durations-and-instants).

## Bytes

- `Bytes.hmac_sha256(key: Bytes or Secret) -> Bytes`
- `Bytes.hmac_sha512(key: Bytes or Secret) -> Bytes`

`==` and `!=` on `Bytes` are constant-time, and `Bytes` has no ordering and no `+`. An HMAC key is `Bytes` or a `Secret`. `verify_ed25519` checks a 64-byte Ed25519 signature against a 32-byte public key strictly, and is `false` for any other length. In JSON a `Bytes` value is unpadded base64url text. See [Cryptography](cryptography.md).

## Secret

No method returns a secret's text. `decode_base64_after` returns another secret, the key written in base64 after a literal `prefix` such as `"whsec_"`. `verify_password` says whether the secret is the password an Argon2id hash in PHC format was made from, using the cost and salt the hash records; it is `false` for a malformed hash, and it is pure. `==` and `!=` between two secrets are constant-time, and a secret can key `hmac_sha256` and `hmac_sha512`; nothing else applies, and a secret cannot be printed, turned into text, encoded as JSON, stored, or passed to a prompt. `secret(name)` in `std/secrets` reads one and `random_token(bytes)` in `std/crypto` draws one. See [Cryptography: secrets](cryptography.md#secrets).

## Built-in functions

- `form_for(target: String | action, initial: Record, submit_label: String) -> String`: a form for a declared route (`"POST /save"`) or an action, named (`move_card`)
- `button_for(action, value: T, submit_label: String) -> String`: one button calling an action with `value` as its whole input

## Response

- `Response<Body>.header(name: String) -> Option<String>`

A connector operation that declares `-> Response<Body>` (or `Result<Response<Body>, E>`) returns one: the decoded body, the HTTP status and the response headers. `header` compares names without case and returns the first match. `Set-Cookie` is never passed on. A `HEAD` operation returns `Response<Nothing>`. In mock mode, the operation's `mock:` is the body, answered with status 200 and no headers. A `Response` stays in the program that made the call: it cannot be a record field, a route, tool or prompt type, JSON, or part of `main`'s signature. It works the same in native code, which holds it as a record of the status, the headers and the body, and answers `header` with the lookup the interpreter uses. See [connector declarations](grammar.md#connector-declarations).

## Every type

Call `from_json` on a type name, such as `Order.from_json(text)`. Use a type alias to decode a list or map, such as `type Orders = List<Order>`. A `JsonError` has the `String` fields `path`, `expected`, `found` and `message`. See the [public JSON mapping](stdlib/json.md#public-json-mapping).

Call `check` on a field named through its record or table, such as `Person.name.check(text)`, to ask the field's `where` rule before storing a value. It is `Ok(text)` when the rule takes the value and `Err(refused)` when it does not. A `Refused` has the `String` fields `field`, `rule`, `message` and `found`. An action that returns it answers `400`. It runs alike on the interpreter, `corvid serve`, a native build and a built server. See [ask a rule before storing](field-rules.md#ask-a-rule-before-storing).

## [std/crypto](../../std/crypto.cor)

- `type PasswordCost` with `memory_kib: Int`, `iterations: Int`, `lanes: Int`
- `tool random_token(bytes: Int) -> Secret uses crypto_random`

`random_token` draws 16 to 1024 random bytes from the operating system and returns their unpadded base64url text as a `Secret`; replay draws a fresh one and warns. `hash_password` returns the Argon2id hash as a PHC string and refuses a cost below the OWASP 2023 minimum. Check a password with `Secret.verify_password(hash)`. See [Cryptography: random tokens](cryptography.md#random-tokens) and [Passwords](cryptography.md#passwords).

## [std/http](../../std/http.cor)

- `effect http_egress_get`, `effect http_egress_post` — the built-in network effects; requests are made through a `connector` ([Making HTTP requests](stdlib/http.md))

## [std/uuid](../../std/uuid.cor)

`uuid_v4()` and `uuid_v7()` return the canonical lowercase hyphenated form. See [Generating UUIDs](text-and-encoding.md#generating-uuids).

## [std/ui](../../std/ui.cor)

The [trail guide example](../../examples/trail_guide/src/main.cor) combines the static view functions in a server-rendered document.

- `calc fragment(content: List<View>) -> View` groups siblings into one view for a component slot. It concatenates each child's existing markup in order. Nested fragments add no element or spacing. An empty fragment renders an empty string.
- `calc portal(target_id: String, content: List<View>) -> View` renders children together at the call site. On an interactive page, mounting the portal moves their container to the matching portal target in the same document or shadow root. Children stay inline if the target is absent or inside the portal. Unmounting returns the container to its owner. Reconnecting the owner looks up the target again.
- `calc portal_target(target_id: String) -> View` renders a block destination with the supplied HTML ID. Give it a unique, nonempty ID. Multiple portals can append their content here in mount order.
- `browser lifecycle name() -> Nothing:` declares a public lifecycle callback in `src/events.cor`. Import and call `name()` in a rendering module to get a `ui.ElementCallback`. In the browser, tool calls from its body invoke same-named synchronous methods on its owned element using the existing Wasm host ABI.
- `calc owned_element(element: View, mount: ElementCallback, release: ElementCallback) -> View` gives one root element a resource lifetime on an interactive page. After connection, module loading and custom-element registration the wrapper invokes `mount`. On disconnection it runs `release` with the same browser module instance and element. Reconnection acquires again. A failed acquisition also attempts release, so release must handle partial acquisition. Errors appear in the wrapper's alert.
- `calc recover_view(result: Result<View, String>, render_error: (String) -> View) -> View` returns the child view on success. On error it calls `render_error` with the message and returns that view in the child's place. Use `ui.text` inside the callback to escape error text.
- `calc inline_text(value: String) -> View` escapes text into a view without adding a surrounding element.
- `calc isolated_text(value: String) -> View` renders escaped text inside a `bdi` element. The browser determines its direction from its content and isolates it from surrounding text.
- `calc preformatted_text(value: String) -> View` renders escaped text in a `pre` element with `dir="auto"`. It preserves spaces and line breaks, including a leading newline. The browser infers the block's writing direction from its text.
- `calc abbreviation(label: String, expansion: String) -> View` renders an `abbr` element with the label as its text and the expansion in its `title` attribute. Both strings are escaped.
- `calc data_value(value: String, content: List<View>) -> View` renders an HTML `data` element. Its `value` attribute holds the escaped machine-readable string. Its children supply the visible inline content in the given order.
- `calc time_value(datetime: String, content: List<View>) -> View` renders a `time` element with an escaped `datetime` attribute and the supplied inline views in order. The caller supplies a valid HTML date, time or duration string.
- `calc trusted_markup(html: String) -> View` inserts application-authored HTML verbatim at the view's position among its siblings. It performs no escaping or sanitization. Use `text` or `inline_text` for user input.
- `calc no_script(message: String) -> View` renders escaped text in a paragraph inside a body-level `noscript` element. Browsers display the paragraph when scripting is disabled.
- `calc paragraph(content: List<View>) -> View` renders a `p` containing the supplied views in order, without adding spaces. Supply inline content such as `inline_text`, links or abbreviations. An empty list renders `<p></p>`.
- `calc strong(content: List<View>) -> View` marks inline content as important with a `strong` element. It keeps child views in order without inserting spaces. Use `inline_text` for plain text.
- `h1`, `h2`, `h3`, `h4`, `h5`, and `h6` each take `(label: String) -> View` and render the corresponding HTML heading element with the label as escaped text.
- `calc navigation(label: String, content: List<View>) -> View` renders a native `nav` with an escaped `aria-label` and its child views in list order.
- `calc aside(label: String, content: List<View>) -> View` renders a native `aside` for supplementary content. It escapes the label for `aria-label` and renders the children in list order.
- `calc activity_history(title: String) -> View` shows the signed-in person what was done in their name, by them or by an assistant, from the server's activity history (`GET /__activity`), newest first. Each entry shows who asked, what was asked, and keeps the person's confirmation, a reviewer's approval and the result apart. A request waiting for the person offers Confirm and Decline, and a reversible change offers Undo. Each decision goes through the server's own route, which checks the person's authority again. An undo that finds a newer edit keeps that edit and says so. The panel refreshes itself, reloads when the page dispatches `corvid:action-completed`, and dispatches `corvid:activity-changed` after a decision so the page can refresh. It needs `corvid serve`, which serves its script. See [visible agent activity](../proposals/agent-activity.md).
- `calc section(heading_id: String, title: String, content: List<View>) -> View` renders a `section` named by its opening `h2`. Supply a unique, nonempty ID without whitespace for the heading. The function escapes the ID in both `id` and `aria-labelledby`, escapes the heading text, and renders children in list order.
- `calc data_group(name: String, value: String, content: List<View>) -> Result<View, String>` returns a `div` with one `data-{name}` attribute, its escaped value and the children in list order. Pass the suffix only. Empty names and characters outside `a-z`, `0-9` and `-` return `Err`.
- `calc image(src: String, alt: String) -> View` renders an `img` with escaped `src` and `alt` attributes. Supply a trusted image URL and alternative text. An empty string emits `alt=""` for a decorative image.
- `calc image_with_dimensions(src: String, alt: String, width: Int, height: Int) -> View` renders the same image with integer width and height attributes in CSS pixels. Each dimension accepts zero. A negative value omits that attribute.
- `calc responsive_image(src: String, alt: String, srcset: String, sizes: String) -> View` renders an image with a fallback URL, alternative text and a native HTML candidate list. All attribute values are escaped. An empty `sizes` omits that attribute. An empty `srcset` produces the same markup as `image(src, alt)`. Supply trusted candidate URLs and valid HTML descriptors.
- `calc svg_graphic(label: String, view_box: String, content: List<View>) -> View` renders inline SVG with `role="img"`, an escaped `aria-label`, an escaped `viewBox` and `width="100%"`. Supply a meaningful label, a valid SVG view box and SVG children in paint order.
- `calc svg_path(path_data: String, transform: String) -> View` renders an SVG path with an escaped `d` attribute. Supply SVG path commands and an optional SVG transform list. An empty transform string omits the attribute.
- `calc figure(caption: String, content: List<View>) -> View` renders a native `figure` with the supplied children in order, followed by a `figcaption` containing the escaped caption text.
- `calc list_item(content: List<View>) -> View` wraps the children in an `li` in the supplied order.
- `calc numbered_list_item(value: Int, content: List<View>) -> View` renders an `li` with an integer `value` attribute and preserves child order. Use it inside an ordered list to set that item's number.
- `calc ordered_list(start: Int, items: List<View>) -> View` renders an `ol` with an integer `start` attribute. Pass list item views in display order.
- `calc unordered_list(items: List<View>) -> View` renders a `ul`. Pass list item views in display order.
- `calc table(caption: String, columns: List<String>, rows: List<List<View>>) -> View` renders a native table with an escaped caption and escaped column headers in a `thead`. Each inner list creates one body row, with one `td` per view in the supplied order. An empty row list produces an empty `tbody`.
- `calc table_with_row_headers(caption: String, columns: List<String>, rows: List<List<View>>) -> View` takes the same inputs as `table`. The first view in each nonempty body row becomes a `th` with `scope="row"`. Remaining views become `td` cells in order. An empty inner list produces an empty row.
- `calc required_combobox(label: String, name: String, list_id: String, suggestions: List<String>) -> View` renders a required native text field and an editable ARIA combobox. In an interactive page it filters by prefix after composition, supports pointer or keyboard selection, and associates validation feedback with the field. Selecting an option dispatches bubbling input and change events. The list ID and its derived option and error IDs must be unique within the document.
- `calc modal_dialog(id: String, opener: String, title: String, content: List<View>, close_label: String) -> View` renders a named native dialog with show-modal and close command buttons. Reserve the ID and its derived `-title` ID. Requires browser support for declarative dialog commands.
- `calc file_drop_field(label: String, name: String) -> View` renders a labeled multiple-file input. On interactive pages a file drop on its label populates the native file list and dispatches bubbling input and change events.
- `calc rich_text_editor(label: String, content: List<View>) -> View` renders a named multiline contenteditable textbox containing the supplied views. The browser manages selection and undo. Its contents are local to the DOM and are excluded from native form data.
- `calc text_area(label: String, name: String, initial: String) -> View` renders a labeled native multiline form field. It escapes the label, form name and initial text, and preserves an initial blank line when the browser parses the textarea.
- `calc text_area_with_requirement(label: String, name: String, initial: String, required: Bool) -> View` renders the same field with the HTML `required` attribute when `required` is true. Passing false omits the attribute.
- `calc text_area_with_rows(label: String, name: String, initial: String, rows: Int, required: Bool) -> View` renders the same multiline field with a `rows` attribute for positive counts. Zero and negative counts omit `rows`. The `required` flag controls native form validation independently.
- `calc checkbox_field(label: String, name: String, checked: Bool) -> View` renders a labeled native checkbox and escapes both strings. The Boolean sets the initial checked state. In a form, a checked box submits its name with the value `on`. An unchecked box contributes no entry.
- `calc checkbox_field_with_value(label: String, name: String, value: String, checked: Bool) -> View` renders a labeled checkbox with an explicit `value` attribute. It escapes all three strings. The Boolean sets the initial checked state. A checked box submits the supplied value, including an empty string. An unchecked box contributes no entry.
- `calc bind_field(field: View, component: View) -> View` synchronizes a native field with a custom element's string `value` on interactive pages. Removing the bound view releases its field, component and form reset listeners. Reattaching it copies the field's current value into the component and binds to the current form.
- `calc reset_button(label: String) -> View` renders a native `<button type="reset">` with an escaped text label. Activating it restores the controls in its form to their default values.
- `calc option_group(label: String, options: List<View>) -> View` renders a native `optgroup` with an escaped label and the supplied option views in order. Pass the group as a child of either select helper.
- `calc select_field(label: String, name: String, options: List<View>) -> View` renders a labeled native select. It escapes the label and field name and preserves the order of options and option groups. Submitting the enclosing form sends the selected option’s value under the field name.
- `calc disclosure_with_initial_state(label: String, initially_open: Bool, content: List<View>) -> View` renders a native `details` element. It emits the boolean `open` attribute only when `initially_open` is true. The escaped label appears in the first-child `summary`, followed by the content views in order.
- `calc fieldset(legend: String, controls: List<View>) -> View` renders a native `fieldset` with an escaped text `legend` as its first child, followed by the supplied views in order.
- `calc navigation_page(language: String, title: String, description: String, content: List<View>) -> String` escapes the document language, title and meta description and renders the views inside `main`. Links perform native document navigation. With scripting enabled, Back and Forward can restore focus by element ID or unique link destination while preserving browser scroll restoration.
- `calc redirect_page(language: String, title: String, destination: String) -> String` renders a document with an immediate HTML refresh and a visible link labeled with the title. Supply a trusted application URL including any required query string. The route serves HTML with the normal success status.
- `calc page_with_landmarks(language: String, title: String, header: List<View>, content: List<View>, footer: List<View>) -> String` renders `header`, `main` and `footer` as direct children of `body`. Each list renders in order, including an empty list which leaves its landmark empty. The language attribute and document title are HTML-escaped.
- `calc page_in_language(language: String, title: String, content: List<View>) -> String` renders a document with an escaped `lang` attribute on `html`. Supply a language tag such as `en` or `fr-CA`. The title is escaped and child views appear in order inside `main`.
- `calc localized_page(language: String, direction: String, title: String, trusted_css: String, content: List<View>) -> String` renders an interactive document with escaped root language and direction, application-authored CSS, a main landmark and the event module. Pass a BCP 47 language tag and HTML direction (`ltr`, `rtl` or `auto`).
- `calc localized_date(iso_date: String, fallback: String) -> View` renders a semantic time with escaped fallback text. At page startup the event module formats a valid YYYY-MM-DD calendar date using the nearest language and a long date format in UTC, preserving the day across time zones.
- `calc localized_quantity(amount: Int, unit: String, fallback: String) -> View` renders a data element with an integer value and escaped fallback text. At page startup the event module uses the nearest language and a browser Intl unit identifier such as `day` or `kilometer` to choose digits, grouping and plural unit names. Unsupported units and invalid language tags retain the fallback.
- `calc styled_page(language: String, title: String, trusted_css: String, content: List<View>) -> String` inserts application-authored CSS verbatim in a document-level style element. Place optional CSS `@import` rules before style rules. The browser resolves relative import URLs against the document's base URL. Keep user input out of the stylesheet.
- `calc class_group(classes: String, content: List<View>) -> View` renders a div with an escaped class attribute and its children in order. Supply space-separated CSS class names. Each wrapper participates in the normal CSS cascade and custom property inheritance.
- `browser callback name(current: Int) -> Int:` declares a public integer state update in `src/events.cor`. Its indented body uses ordinary Corvid function statements supported by the browser compiler. Import the name into the rendering module and call `name()` to obtain a `ui.IntCallback` binding. Pass that value as an input to a component or button. The web build packages the function under its declared name.
- `calc callback_button(label: String, update: IntCallback) -> View` creates a button inside an integer state control. A click supplies that control's current integer to the bound browser callback and displays its return value.
- `calc named_query_form(label: String, path: String, controls: List<View>) -> View` renders a native GET form with the escaped label in `aria-label` and the escaped application path in `action`. A nonempty descriptive label names the form landmark. Controls appear in list order.
- `calc link_with_content(path: String, content: List<View>) -> View` renders a native anchor with an escaped `href` and its children in list order. Supply a trusted destination and inline views such as text, an abbreviation or an image. Keep other links and interactive controls outside the anchor.
- `ui.stream("GET /path", renderer) -> View` checks a named local function of shape `(T) -> ui.View` against the declared JSON `Stream<T>` route. [Supported renderer expressions and lifecycle](../book/19-browser-views.md#displaying-typed-stream-rows)
- `calc stream_text(label: String, path: String) -> View` gives each mounted view its own stream connection. Removing the view closes its active connection and disables both controls. Mounting the same view again enables Start and preserves the last output until the next request.

## Drag components in std:ui

- `ui.assistant_drag(component: View, name: String, description: String) -> View` exposes one instance to a browser assistant under a unique name.
- `ui.drag_canvas(label: String, initial: Int, width: Int, height: Int, handler: String, draw: Bool) -> View` renders the canvas used by a component drag handler.
- `ui.drag_panel(label: String, initial: Int, minimum: Int, maximum: Int, handler: String, content: List<View>) -> View` renders the bounded panel used by a component drag handler.

For component syntax and coordinate semantics, see [Drawing and resizing with a Stroke](../book/19-browser-views.md#drawing-and-resizing-with-a-stroke).

## Record selections in std:ui

- `ui.slider(label: String, name: String, value: Int, minimum: Int, maximum: Int) -> View` creates a labelled native integer slider.
- `ui.selection(path: String, controls: View, preview: View) -> View` groups uniquely named sliders in a custom layout. A change posts their integer values to a same-origin Corvid form route. Its HTML fragment replaces the preview.
- `ui.assistant_selection(component: View, name: String, description: String) -> View` exposes one selection instance as a named browser tool. Its required integer fields and inclusive limits come from that instance's sliders. The server separately enforces the application's record type.
- `ui.color_sample(red: Int, green: Int, blue: Int) -> View` renders a decorative RGB swatch. Provide visible text in the surrounding view to identify the color.

See [Build a color picker from a record](../book/19-browser-views.md#build-a-color-picker-from-a-record).

## Browser-local record views in std:ui

- `ui.local_slider(label: String, name: String) -> View` binds a native slider to a record field. Supply one per field.
- `ui.list_editor(rows: View, new_row: View, add_label: String, remove_label: String) -> View` adds local insertion and removal to one keyed browser list. Render exactly one row with the same row function for the template. Its key is the prefix for newly generated string keys. The other fields supply the defaults. Edits and membership last until reload.
- `ui.assistant_reorder(component: View, name: String, description: String) -> View` exposes the move action for one enclosed browser list. Its inputs are a string row key and a direction of `up` or `down`. For a list editor, `{}` reads the current keys in display order. A move requires the row's enabled button for that direction. A cached call fails if the row was removed, the list left its wrapper, or the wrapper withdrew the tool name.
- The keyed child loop uses `ui.browser_row(key: String, key_field: String, fields: Map<String, List<String>>, content: List<View>) -> View` to mount a record editor and `ui.browser_rows(label: String, rows: List<View>) -> View` to group the rows.
- `ui.boolean_children(field: String, content: List<View>) -> View` shows its children while a browser boolean is true. Prefer `if settings.tools.web_search:` inside a child block for compile-time checking.
- `ui.choice_children(field: String, variant: String, content: List<View>) -> View` groups views whose visibility follows a browser choice. Prefer an indented `if settings.mode == Scheduled` child block so the compiler checks the field and variant.
- `ui.value(field: String) -> View` displays a browser field as live plain text inside its mounted record editor. Use `ui.value(bind settings.profile.name)` in a developer-written layout.
- `ui.record_text(pattern: String) -> View` renders text with named placeholders such as `{width}` or `{profile.name}`.
- `ui.record_swatch(red: String, green: String, blue: String) -> View` binds three named integer fields to an RGB sample.
- `ui.local_selection(state: RecordState, controls: View, preview: View) -> View` mounts one record editor in an interactive page. Field names in controls and preview bindings are resolved on mounting.
- `ui.derived_value(handler: String, fields: List<String>) -> View` displays the scalar return value of a compiled browser agent as plain text.
- `ui.conditional_view(predicate: String, fields: List<String>, content: List<View>) -> View` shows the children when the agent returns `true`. Hidden children retain their DOM state.
- `ui.projected_rows(label: String, count: String, key_at: String, fields: List<String>, row: List<View>) -> View` renders a labelled ordered list. The count agent returns a nonnegative `Int`. The key agent receives the same fields followed by a zero-based `Int` index. It returns a unique nonempty `String` or an `Int`. The renderer validates all keys before updating the list, reuses rows by key, and clones the row template for new keys.
- `ui.row_key() -> View` displays the enclosing projected row's key as plain text.

These projections read their nearest mounted record. Supply paths with `bind` and define the named agents in `src/events.cor`. On mount, the runtime checks each argument against its field type. Choices pass their variant name as a `String`. Synchronous record edits schedule one render per subscribed projection. Disconnecting a projection releases its subscription and cancels any pending render. Browser event agents can match a named integer or boolean local against literal and wildcard patterns with optional guards and an `Int`, `Bool` or `Float` result. [Reading plan walkthrough](../book/19-browser-views.md#derive-two-views-from-a-reading-plan)

- `browser state name = initial` obtains a `ui.RecordState` from a record whose editable leaves are text, booleans, named choices, or bounded integers, or an `Option` of one. An optional field's control is never required and may be left empty, which holds `None`; its rule holds the value when there is one, and a value it refuses is told the sentence a posted form says for that field ("Note: Write text of 1 to 80 characters."). An optional field cannot yet be bound to `ui.local_slider`, `ui.checkbox`, `ui.segmented_choice`, a swatch, a projection or an `if` condition; each is refused by name. Use `bind settings.tools.web_search` to bind a nested leaf. A list initializer retains its record element type for keyed rows.
- `ui.checkbox(label: String, field: String) -> View` creates a native checkbox. Use `bind state.enabled` for a checked boolean field.
- `ui.segmented_choice(label: String, field: String) -> View` displays a named choice as a labelled group of native radio buttons. Use the arrow keys to select adjacent options. Each mounted group uses its own radio name.
- `ui.field(label: String, name: String) -> View` places a labelled native control in your layout. At mount time the declared type selects a text area, checkbox, choice list, or slider. An optional field selects a text area, a number field, or a choice list whose first option is empty (`Option<Bool>` lists true and false).
- `ui.record_state(bounds: Map<String, List<Int>>) -> RecordState` builds an integer-only descriptor from initial value, minimum, and maximum triples. The mixed binding uses the lower-level `ui.browser_record(rows: Map<String, List<String>>) -> RecordState` adapter. Prefer the binding syntax for application code.
- The raw descriptor constructor takes `ui.RecordState(fields: List<IntegerField>, descriptors: List<String>)`. Code that directly constructed an integer-only descriptor can pass `[]` as the second argument.
- Existing `local type T` declarations retain their file-local `T_state(value: T) -> ui.RecordState` helper.

See [Keep a record in browser memory](../book/19-browser-views.md#keep-a-record-in-browser-memory).

The earlier names `ui.local_field` and `ui.local_checkbox` are supported aliases for `ui.field` and `ui.checkbox`.

### JavaScript module fields

`ui.module_field(control: View, module_path: String, reader: String, handler: TextCallback) -> View` constructs the root view for a custom element backed by a JavaScript module. Supply a labelled control that emits a bubbling `change` event. A `browser callback name(text: String) -> String` declaration provides the rendering function `name() -> ui.TextCallback`. Return the view's HTML from the component entry and export it with `scripts/export_browser_component.py`. The generated `componentElement(html)` recognizes this root and returns a custom element constructor. The host registers the tag name.

On change the browser imports `module_path` relative to the generated events module, or resolves a bare specifier through the host's import map. The named export implements the generated TypeScript type `CorvidFieldReader = (value: string | File | null, convert: (text: string) => string) => string | Promise<string>`. The changing control supplies its string value. A native file input supplies its first file or `null` when cleared. The `convert` callback invokes the named Corvid `(String) -> String` event handler. The example's `readNote(file, importedText)` decodes gzip bytes as UTF-8 and returns the callback result.

The element exposes a writable string `value`, a named `hint` slot and a bubbling, composed `change` event on successful import. Property writes update the displayed value silently. A newer selection, a property write or disconnect supersedes an outstanding read. Synchronous exceptions and rejected promises leave the value intact and appear in the element's alert with the reader name and the declared callback's Corvid file, line and column. [Learning guide and example](../book/19-browser-views.md#read-a-compressed-note-with-a-typed-javascript-package)

### Browser API extension bindings

Run `python scripts/derive_browser_bindings.py INPUT.webidl OUTPUT.d.ts` to derive TypeScript interfaces for a frontend extension. Each `partial interface Name` produces an exported `NameBinding`. The generator supports operations returning `Promise<T>` with zero or more required, named scalar or buffer arguments. Its type mappings are `ArrayBuffer` to `ArrayBuffer`, `DOMString` and `USVString` to `string`, `boolean` to `boolean` and an `undefined` result to `void`. Unsupported operations or types fail generation. For other Web IDL constructs, use the browser declarations in TypeScript's DOM or WebWorker library, or supply a local structural declaration for a newer API.

In the file preview, `BlobBinding.arrayBuffer() -> Promise<ArrayBuffer>` reads a selected file and `ClipboardBinding.writeText(data: string) -> Promise<void>` writes the preview on user activation. Check each operation before calling it and handle exceptions or rejected promises. The DOM library supplies the observer callback, nullable file selection and worker transfer-list signatures. The worker receives ownership of the buffer passed in the transfer list. [IDL and adapter](../../examples/file_preview/file_access.webidl) · [Worker](../../examples/file_preview/decode_file.ts)

The example's `open_preview() -> ui.ElementCallback` and `close_preview() -> ui.ElementCallback` bindings invoke the element's synchronous `start_preview() -> Nothing` and `stop_preview() -> Nothing` methods through `ui.owned_element`. Setup installs per-element subscriptions. Release cancels those subscriptions and any live worker. Use the same lifecycle interface to own another browser extension. [Learning guide](../book/19-browser-views.md#use-a-browser-api-newer-than-corvid)

### Landscape editor viewport

The scene editor builds three example agents for its browser worker. The generated JavaScript loader accepts Corvid `Int` arguments as `bigint`.

| Example agent | Result |
| --- | --- |
| `screen_position(world: Int, scale: Int, offset: Int) -> Int` | CSS pixel coordinate along one axis, equal to `world * scale + offset`. |
| `contains_pixel(pixel: Int, start: Int, size: Int) -> Bool` | True from `start` up to, and excluding, `start + size`. |
| `zoom_level(current: Int, change: Int) -> Int` | Sum of the current level and signed change, clamped to 1 through 4 inclusive. |

[Build and use the landscape editor](../book/19-browser-views.md#edit-landscape-tiles-with-a-webgl-canvas)

### TypeScript browser route client

- `CorvidClient.request<T>(method, path, body?, signal?, returnedErrorStatus?): Promise<T>` fetches a JSON route and accepts an optional abort signal.
- `CorvidClient.upload<T>(path, file, onProgress, signal?, returnedErrorStatus?): Promise<T>` posts one multipart field named `file` with session credentials. The callback receives bytes sent and an optional total for the encoded request body. Success resolves to the JSON receipt. HTTP errors carry the status and parsed error body in `CorvidError`. Aborting rejects with the signal's reason.
- `CorvidClient.routeStream<T>(path, signal?): AsyncGenerator<T>` reads JSON items from a Corvid GET route returning `Stream<T>`. Each `chunk` yields its JSON item and `completed` ends iteration. A `failed` event, malformed JSON or a truncated stream rejects the iteration. Cancellation rejects with the signal's reason. Breaking from the loop closes the reader.
- Generated `api.route(route, ...args)` calls the `routeStream<T>(route, shape, args)` overload. Its iterator exposes `chunk`, `completed`, `failed` and `interrupted` events. Calling `result()` consumes the remaining stream and resolves to `null` on completion or rejects on failure or interruption.
- `useCorvidPaginated(fetchPage)` supplies `(cursor?, signal?)` to the page loader. Reset aborts a pending request and starts the first page. Unmount aborts the active request. A failure retains earlier pages so `loadMore()` can retry the same cursor.

See [Read order activity and upload a CSV](../book/19-browser-views.md#read-order-activity-and-upload-a-csv).

## Windowed inventory example

These integer exports belong to the inventory example. Scroll offsets and viewport sizes are nonnegative CSS pixels and row height must be positive. The caller supplies a valid scroll offset for the current inventory size.

| Export | Result |
| --- | --- |
| `first_row(scroll: Int, height: Int) -> Int` | Zero-based index of the first mounted row, including up to two rows above the visible area. |
| `end_row(scroll: Int, viewport: Int, height: Int, count: Int) -> Int` | Exclusive end index, including any partially visible row and up to two extra rows below. Never exceeds the number of bins. |
| `stock(bin: Int) -> Int` | Fixture stock for a one-based bin number, computed as `bin * 17 % 101`. |

[Window a long inventory](../book/19-browser-views.md#window-a-long-inventory)

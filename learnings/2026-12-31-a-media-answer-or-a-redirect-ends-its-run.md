# A media answer or a redirect ends its run in a built server's trace

A built server's trace now ends the run of a route that answers with media (`-> image png`, `-> audio mp3`), including the `500 media_response_format` answer when the bytes are not the promised format. It does the same for a page that moves the browser on (`ui.redirect_page`, answered `303`). The trace records the handler's result, as `corvid serve` records it, so the run can be read and replayed. Before, the built server's trace for these runs had a start and no end.

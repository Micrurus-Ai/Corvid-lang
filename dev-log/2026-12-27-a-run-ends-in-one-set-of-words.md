# A streamed run ends in one set of words

## What changed

A streamed run's result says how its stream ended, `"ended": "completed"` or `"failed"`. `corvid serve` wrote those words from `corvid_runtime::streamed_result`, and the built server's template spelled them again for itself. They are now `streamed_result::ENDED_COMPLETED` and `ENDED_FAILED`, and the built server's template is filled from them when its source is written, as its other words already are (`run_receipts_render.rs`). Agreed with the backend and AI session when #1425 added the field.

Nothing a program or a client sees changes.

## Tested

- `a_streamed_run_ends_in_the_runtimes_words` (new): the filled template holds the runtime's two words, and the template itself spells neither.
- `run_receipts_render`'s other tests, `streamed_result`'s tests, `a_run_receipt_is_given_alike_on_both_servers`, and `a_built_server_compiles_without_warnings`.

## Not tested

- Windows and Linux; CI runs them.

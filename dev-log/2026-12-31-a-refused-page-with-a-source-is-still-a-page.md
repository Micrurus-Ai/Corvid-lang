# A refusal page with a source is still a page

## What it is

`return status 422 <page>` refuses a request with a page. When the page's text had a source, a `Grounded<String>` that a model wrote for example, `corvid serve` answered `200` with the text as JSON. The status was lost, so a program that reads it saw success, and a browser showed the markup as text.

An ordinary `return` of such a page records that the source ends there, and lowering then takes the text out. The `return` with a status did not record it. It does now, by the same function, which also covers a value with a confidence. Found by reading, in a review of #1103, and shown by a test.

## Tested

On Linux, on `corvid serve` and on a built server: `an_html_route_refuses_with_its_status_on_both_servers.rs`, two tests, one of them new. On the code before this change `corvid serve` answers the new one `200` and `application/json`. The test stops there, so the old code was not tried on a built server.

## Not tested

A page with a confidence below one. Windows and macOS.

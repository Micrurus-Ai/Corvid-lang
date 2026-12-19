# A built server shows the approval pages

A server built with `corvid build --target=server` now shows a person's browser the approval pages that `corvid serve` shows. These are the list of requests waiting for a decision, one request's page, and the page after Approve or Deny. The person deciding uses the buttons on the page, as they do under `corvid serve`. Before, a built server answered these pages with `501 page_answers_not_built`, and a reviewer had to decide through a program.

A request's cost limit is now shown as the source wrote it (`$0.0`), as `corvid serve` shows it. A built server used to show it shortened (`$0`).

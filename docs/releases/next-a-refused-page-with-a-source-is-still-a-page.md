# A refusal page with a source is still a page

## Fixed

**`return status 422 <page>` keeps its status when the page's text has a source.** Under `corvid serve`, a refusal page whose text was `Grounded` was answered `200` as JSON.

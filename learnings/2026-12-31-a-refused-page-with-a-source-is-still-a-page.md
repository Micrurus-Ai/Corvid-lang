# A refusal page with a source is still a page

`return status 422 <page>` sends the page with its status also when the page's text is `Grounded`, as text a model wrote can be. Under `corvid serve` it went out as `200` and JSON.

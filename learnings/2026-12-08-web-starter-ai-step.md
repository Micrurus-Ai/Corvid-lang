# 2026-12-08: the web starter shows an AI step

```sh
corvid new site --web
cd site
corvid serve src/main.cor --listen 127.0.0.1:8080
```

The page at `http://127.0.0.1:8080/` now shows the greeting and a summary a prompt wrote:

```corvid
server site:
    route GET "/" -> html:
        summary = summarize("Report due Friday. Call the bank. Buy milk.")
        return welcome_page(summary.text)
```

No model is called and no key is needed. The answer comes from `answers/summarize.jsonl`, and `corvid serve` says so when it starts: "model calls answered from recorded answers". Change the notes and the page stops with the command that records a new answer, as `corvid run` does.

To ask a real model from the served page, set a provider's key and `CORVID_MODEL`, and start the server with `CORVID_ANSWERS=live`.

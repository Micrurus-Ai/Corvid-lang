# A built server answers with media

A route declared `-> image png` or `-> audio mp3` now runs on a server made by `corvid build --target server`, as it does under `corvid serve`. The bytes the route returns are checked against the promised format and sent as they are, with the format's media type. Bytes of another format answer `500 media_response_format` with the same sentence on both servers, so a route never sends something other than it promises.

```corvid
server charts:
    route GET "/charts/{id}" -> image png:
        return render_chart(id)
```

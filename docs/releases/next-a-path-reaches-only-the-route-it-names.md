# A path reaches only the route it names, on both servers

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A built server (`corvid build --target=server`) now decides which route a request's path reaches by the rule `corvid serve` already kept, from the same code. A path matches exactly as the route declares it.

```corvid
server store:
    route POST "/order" form Order -> json Sale:
        return Sale.add(body.quantity)

    route GET "/sales/{id: Int}" -> json Int:
        return match Sale.get(path.id):
            Some(sale) -> sale.quantity
            None -> 0
```

On a built server in 0.2.7-beta.2 and before:

- `POST /order/`, `POST /order//` and `POST //order` ran the route and stored a row. They are answered `404` with `{"error":"not_found","detail":"no route answers this path"}`, as `corvid serve` answers them.
- `GET /sales/1/` and `GET /sales//1` ran the route. They are answered `404`.
- Where a written path and a path with a parameter both took a request (`GET "/sales/latest"` and `GET "/sales/{id}"`), the one declared first answered. Now the written one answers, as on `corvid serve`, whichever is declared first.
- A parameter holding a `%` not followed by two hexadecimal digits (`/echo/50%`) was answered `404`. The `%` is now kept in the value, as on `corvid serve`.

On `corvid serve`, two answers changed, each now `404` with the JSON body above, as a built server answers it:

- A parameter whose `%XX` escapes do not decode to text (`/echo/%FF`) was refused `400` with a plain-text message from the web framework.
- An empty segment where a route takes a parameter (`/sales/`, `/__approvals//approve`) reached that route with an empty value, so it was refused as not the parameter's type, or answered `405` when the route takes another method.

## Who is affected

A client of a built server that sends a trailing slash, a doubled slash, or a path that a route with a parameter took only because it was declared first. Such a client got the route's answer from the built server and `404` from `corvid serve`, so a program tested on `corvid serve` did not send those paths.

## What to do

Send the path as the route declares it: `/order`, not `/order/`. If a path with a trailing slash must be answered, declare it as its own route.

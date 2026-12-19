# A built server says which methods a path allows

A request whose method its path does not declare is answered `405` by a built server with an `allow` header, as `corvid serve` answers it. The header lists each method the path declares, in the order your program declares them; a `GET` route also answers `HEAD`:

```
allow: GET,HEAD,POST
```

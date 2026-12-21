# A built server logs the runtime's warnings for requests that succeed

A built server used to log what the runtime said while serving a request only when the request failed. A warning written during a request that succeeded was usually dropped, for example "could not export the run …" when a run could not reach its trace collector. It now reaches the server's log every time, as it does under `corvid serve`.

What a failed request writes is logged as before, once, with the request it belongs to.

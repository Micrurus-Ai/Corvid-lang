# A built server sends your project's own event scripts

A project with `src/events.cor`, compiled to `target/wasm/events.js` and `events.wasm`, now builds with `corvid build --target=server`. Before, the build refused it. The built server sends those scripts, and `events.quantity.js` when there is one, exactly as `corvid serve` does, and each page gets the script it needs. The scripts are built into the server, so after you rebuild `src/events.cor`, rebuild the server too.

# The TypeScript client for Corvid apps

[Corvid](https://github.com/Micrurus-Ai/Corvid-lang) is a language for building a whole application: its pages, its backend and its AI. This package lets a TypeScript program use a Corvid app. `corvid` writes the types and methods for your app, and this package sends the requests.

It has no dependencies, and runs in a browser or in Node 18 or newer.

## Quick start

1. In your Corvid project, write the client for your app:

   ```sh
   corvid contract ts-client --out client
   ```

2. Use it:

   ```ts
   import { CorvidClient, CorvidError } from "@corvid-lang/client";
   import { Api } from "./client/api";

   const api = new Api(new CorvidClient({ baseUrl: "http://127.0.0.1:8080" }));

   try {
     const review = await api.review_company("Acme");
     if ("ok" in review) console.log(review.ok.average);
   } catch (error) {
     if (error instanceof CorvidError) console.log(error.status, error.body);
   }
   ```

`review_company` is an action of the [market watchlist](https://github.com/Micrurus-Ai/Corvid-lang/tree/main/examples/market_watchlist) example. Yours has a method for each action you declare.

Write the client again whenever your app's types change. TypeScript then names each line that no longer fits.

## Good to know

- **Sign-in.** In a browser, the client sends the person's session cookie, and the CSRF token with each change.
- **A returned `Err` is an answer.** An action that returns `Err` gives you `{ err }`, as in the example.
- **Refusals are thrown.** When the app refuses a call, such as an input that breaks a rule, the client throws a `CorvidError`. Its `refused` lists each refused value, with a sentence to show beside its field. Its `code` is the app's own name for the refusal, such as `not_granted`.
- **Retries.** When your server says `retries answered for:`, an action that needs sign-in takes a key: `api.buy(ticket, { retryKey })`. Send the call again with the same key, and the action still runs only once.
- **Versions.** Use the version that matches your `corvid`.

[More about the client](https://github.com/Micrurus-Ai/Corvid-lang/tree/main/sdk/typescript#readme): routes, streams, approvals and pages of results.

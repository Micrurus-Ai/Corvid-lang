# React hooks and components for Corvid apps

[Corvid](https://github.com/Micrurus-Ai/Corvid-lang) is a language for building a whole application: its pages, its backend and its AI. This package lets a React page use a Corvid app: call an action, read a stream as it arrives, and page through results. It works over [`@corvid-lang/client`](https://github.com/Micrurus-Ai/Corvid-lang/tree/main/sdk/typescript/client#readme), and the types come from the client `corvid` writes for your app.

It works with React 18 and 19, and needs the same version of `@corvid-lang/client`.

## Quick start

1. In your Corvid project, write the client for your app:

   ```sh
   corvid contract ts-client --out client
   ```

2. Use it in a component:

   ```tsx
   import { CorvidClient } from "@corvid-lang/client";
   import { useCorvidAgent } from "@corvid-lang/react";
   import { Api } from "./client/api";

   const api = new Api(new CorvidClient({ baseUrl: "http://127.0.0.1:8080" }));
   const review = (company: string) => api.review_company(company);

   export function Review({ company }: { company: string }) {
     const { data, error, loading, run } = useCorvidAgent(review);
     return (
       <section>
         <button disabled={loading} onClick={() => void run(company).catch(() => {})}>Review {company}</button>
         {data && ("ok" in data ? <p>Average: {data.ok.average}</p> : <p role="alert">{data.err}</p>)}
         {error && <p role="alert">{error.message}</p>}
       </section>
     );
   }
   ```

`review_company` is an action of the [market watchlist](https://github.com/Micrurus-Ai/Corvid-lang/tree/main/examples/market_watchlist) example. Yours has a method for each action you declare.

To start from a whole page instead, `corvid generate frontend` writes a Vite project with a form for each action.

## What is in it

| Hook | What it does |
| --- | --- |
| `useCorvidAgent` | Calls an action, and keeps its answer, its error and whether it is running |
| `useCorvidRouteStream` | Reads a route or an action that streams, with stop and retry |
| `useCorvidPaginated` | Loads pages of results, one after another |

The components, such as `CorvidAgentForm` and `CorvidSignIn`, are for a quick start or an internal tool. They take a `className`. For a product's own pages, use the hooks.

[More about the hooks](https://github.com/Micrurus-Ai/Corvid-lang/tree/main/sdk/typescript#react-hooks-optional)

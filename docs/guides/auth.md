# Signing people in

This guide is for adding sign-in to your application: how people sign in, who may call each page and action, how your code knows who is calling, and how to try it all on your own computer before registering anything with a provider.

Everything is declared in your source. An `identity` block says how people sign in and which roles exist; `requires` on a route or an action says who may call it; `actor` and `Caller` tell your code who called. Approvals, where a person must say yes before something happens, have their own chapter in the book: [Approve](../book/08-approve.md).

## A whole example

```corvid
identity office:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("office")
        default_role: member
    roles:
        member: "notes.read"
        editor: "notes.read, notes.write"

action add_note(text: String, by: Caller) -> String requires permission("notes.write"):
    return by.id + " wrote: " + text

traces: none

server notes:
    timeout: 30s
    page language: "en"

    route GET "/" -> html requires anyone:
        return match actor:
            Some(person) -> "Signed in as " + person.id
            None -> "Welcome. Sign in to read the notes."

    route GET "/notes" -> json String requires permission("notes.read"):
        return "notes for " + actor.id
```

- Anyone may open `/`; it greets whoever is signed in.
- `/notes` needs the permission `notes.read`, which every `member` has.
- `add_note` is an action: a form, a program and an assistant you allow all call it at `/actions/add_note`, and it needs `notes.write`, which only an `editor` has.

The sections below take each part in turn.

## The `identity` block

One `identity` block says how people sign in to the application and what they may do. The smallest one that compiles:

```corvid
identity office:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("office")
    roles:
        member: "shelf.view"
```

The name after `identity` is yours. Each line under it:

| Line | What it decides | Allowed values |
| --- | --- | --- |
| `provider` | Who checks a person's password. Corvid never sees it. Write one line for each provider people may use. At least one is required. | `google`, `github`, `microsoft`, `apple`, `discord`, `slack`, or `oidc "<address>" as <name>` for any other provider that speaks OpenID Connect |
| `provisioning:` | What happens the first time a person signs in. Required, with no default, so an application is never open to everyone by accident. | the three lines below |
| `first_login:` | Who may sign in for the first time. | `open`: anyone with an account at the provider. `invited`: only people you invited with `corvid auth invite`. |
| `tenant:` | Which organisation's data a new person belongs to. | `fixed("name")`: everyone is in one organisation. `from_invitation`: the organisation the invitation names (needs `first_login: invited`). `from_claim("claim") allow "a, b"`: a value the provider sends, accepted only when it is on your list. |
| `default_role:` | The role a person gets on an `open` first sign-in. Optional; without it a new person has no role. An invited person gets the invitation's role. | a role declared under `roles:` |
| `roles:` | Each role and the permissions it grants. The permission names are your own; `requires permission("shelf.view")` on a route or action asks for one. One name is Corvid's: `approvals.decide` lets a role approve what others ask for. | `name: "permission, permission"`, one line a role |
| `session:` | How long a person stays signed in, and the cookie's settings. Optional: left out, the cookie is `secure`, `http_only` and `same_site: lax`. | `lifetime: 12h` (`s`, `m`, `h`, `d`); `same_site: strict`, `lax` or `none`; `secure`, `http_only` and `rotate_on_privilege_change`, each `true` or `false` |
| `linking:` | Whether a person who signs in with a second provider under the same email may be offered to join the two accounts. Optional; left out, never. Accounts are never joined without the person confirming. | `email_match: never`, or `email_match: verified_domain` with `verified_domains: "example.com"` |
| `delegation:` | How long a person may let an assistant act for them. Optional; left out, nobody can grant an assistant anything. | `up_to` and a time from `1 minute` to `720 hours`, as in `delegation: up_to 8 hours` |
| `encryption:` | The key that seals what the block stores. Needed only when a provider keeps a token. | `key(secret("NAME"))`, where `NAME` is an environment variable holding a key from `corvid keys new` |

A provider can keep the person's token, so the program can act for them at that provider. Write it as a block under the provider:

```corvid skip
    provider github:
        keep_token: scopes("repo")
```

Add `, refreshed` after the scopes to renew the token when it runs out. [The backend guide](backend.md) says how a program reads a kept token.

Three things the compiler refuses, each with a message that names the fix:

- **No `provisioning:`.** "First-login policy required": the block declares providers and does not say who may sign in the first time.
- **A weaker cookie written quietly.** `secure: false`, `http_only: false` or `same_site: none` is refused unless the same `session:` block also carries `insecure_opt_out: true`.
- **`first_login: approval_required`.** The word is read so the message can say it is not built yet; use `open` or `invited`.

## Who may call a route or an action

`requires` after a route's or an action's signature says who may call it:

| You write | Who gets in |
| --- | --- |
| `requires anyone` | everyone, signed in or not |
| `requires authenticated` | anyone who is signed in |
| `requires permission("notes.write")` | a signed-in person whose roles grant that permission |
| `requires role("editor")` | a signed-in person who holds that role |

Join requirements with `and`: `requires authenticated and permission("notes.read")`. `requires anyone` stands alone.

Every action must say who may call it. A route may leave `requires` out, and then anyone may open it, but it has no `actor`: write `requires anyone` when an open page wants to know who is there.

What a caller is answered:

- **Nobody signed in, where someone must be:** `401`. A person's browser is sent to sign in instead (see [A browser with nobody signed in](#a-browser-with-nobody-signed-in)).
- **Signed in without the permission or role:** `403`, "insufficient authority". A browser is shown a page that names the permission the action needs.
- **A request that changes something** (`POST`, `PUT`, `PATCH`, `DELETE`) from a signed-in person must carry the session's CSRF token, or it is `403`: the value of the `corvid_csrf` cookie, repeated in the `X-CSRF-Token` header or in a form's `corvid_csrf` field. A form made by `form_for` or `button_for` fills the field in by itself. This holds on a `requires anyone` route too, whenever the request carries a session.

From the command line, a signed-in call to an action looks like this:

```sh
curl http://127.0.0.1:8080/actions/add_note -X POST \
  -H 'content-type: application/json' \
  -b 'corvid_session=<session>; corvid_csrf=<token>' -H 'X-CSRF-Token: <token>' \
  -d '{"text": "hello"}'
```

## Knowing who called

- **In a route that requires a signed-in person**, `actor` is that person: `actor.id`, `actor.display_name`, `actor.permissions`.
- **In a route that says `requires anyone`**, `actor` is `Some(person)` when someone is signed in and `None` when nobody is, so one page can greet a person or offer a sign-in link. It runs the same under `corvid serve` and in a server built with `corvid build --target=server`.
- **In an action**, take a parameter of type `Caller`, as `add_note` does with `by: Caller`. Corvid fills it in with whoever called, whether a person in a browser or an assistant acting for them; callers never send it.
- **In a route with no `requires`**, there is no `actor`. Using it is error E0342, which says what to write.

## A browser with nobody signed in

A page that needs a signed-in person needs no sign-in link of its own. When a browser asks for one with nobody signed in:

- loading a page in an app with one provider goes straight to that provider's sign-in (`303` to `/auth/<provider>/login`);
- with several providers, or after a posted form, the browser is shown a page with a sign-in link for each provider, and the person chooses;
- a program calling the same route (no `text/html` in `Accept`) gets the `401` JSON.

After signing in, the person is back on the page they asked for, or on the page the form was posted from. The sign-in link carries it as `?next=/orders/7`, and only a page of this server is ever returned to; anything else, or no page at all, lands on `/` (or on `CORVID_POST_LOGIN_REDIRECT` when it is set). This works the same under `--dev-sign-in` and in a server built with `corvid build --target=server`.

## Trying it on your own computer: `--dev-sign-in`

A program with an `identity` block needs each provider's client id and secret to be served. To try it on your own computer without registering an application with a provider, start it with the flag:

```sh
corvid serve main.cor --dev-sign-in
```

A server built with `corvid build main.cor --target=server` takes the same flag, with the same rules below: `./target/server/main_server --dev-sign-in`. It listens where `CORVID_HOST` and `CORVID_PORT` say. A built server is told where to keep what it knows, so it also needs `CORVID_SERVE_DATA_DIR=<directory>`, where the people it signs in survive a restart, or `CORVID_SERVE_STATE=memory`, where they last while the server runs. [Building and starting a server](../book/16-building.md#building-and-starting-a-server) has the whole start.

Open `/auth/dev` (the app's own sign-in link leads there too), type a name, tick the roles you want from the ones the `identity` block declares, and you are signed in with an ordinary session. Sign in under a second name to be a second person, for example to review an approval the first one asked for.

The page signs anyone in as any role, so:

- only the flag turns it on; no environment variable or source setting does;
- the server refuses to start with it unless it listens on `127.0.0.1` or `[::1]`, and refuses when `CORVID_PUBLIC_URL` names another host;
- the page answers only requests addressed to this computer;
- the people it signs in are kept apart from real ones. With `CORVID_SERVE_DATA_DIR` set they are kept in a file of their own there, `dev-sign-in.sqlite`, so a request held for approval and the person who asked both survive a restart; that file is opened only when the flag is given again, and never by a run without it. Without a data directory they are kept in memory. Invitations and `corvid auth grant` are not seen while the flag is on.

A provider whose credentials are set keeps working beside the page. Signing in on this computer works in every browser, Safari included. Where the server is reached over plain HTTP on this computer only (it listens on `127.0.0.1`, `[::1]` or `localhost`, and `CORVID_PUBLIC_URL` is unset or is an `http` address of this computer), the session cookie is not marked `Secure`, because Safari returns a `Secure` cookie only over HTTPS. `corvid serve` says so when it starts. Anywhere else the cookie is marked as always.

## Giving people roles

A role is given when a person first signs in (`default_role:`, or the role their invitation names), and changed from the command line. Each command reads the program's roles from `src/main.cor` (or `--program <file>`) and the store from `CORVID_SERVE_DATA_DIR` (or `--data-dir <dir>`):

```sh
corvid auth actors                                   # who has signed in, with their roles
corvid auth grant editor --to <actor>                # give a role
corvid auth revoke editor --from <actor>             # take it away and end their sessions
corvid auth invite ada@example.com --role member --expires-in 7d   # for first_login: invited
```

A role taken away applies at once: the person's sessions end, and their next request is checked afresh.

## An assistant acting for a person

When the `identity` block says how long a grant may last (`delegation: up_to 8 hours`), a signed-in person can grant an assistant some of the actions offered to assistants, with `POST /__delegations`. The answer carries a token, shown once; the assistant sends it as `Authorization: Bearer <token>`. Each call is checked against what the grant names, what the source offers to assistants, and what the person may do at that moment. Revoking the grant (`DELETE /__delegations/<id>`) stops it at once. A script can use a grant too: [the generated Python client](other-languages.md#use-your-app-from-python) takes one as `grant=`.

## Approvals

`approve` before a dangerous tool asks a person to say yes before it runs; the book's [Approve](../book/08-approve.md) chapter covers it, and testing a refusal with `assert <call> stops at <Label>` is in [Testing](../book/15-testing.md#approvals). A person whose role grants `approvals.decide` reads and decides what waits at `/__approvals` in the browser. From the command line:

```sh
corvid approvals queue --tenant office --status pending
corvid approvals approve <id> --tenant office --actor <reviewer> --role <role>
corvid approvals deny <id> --tenant office --actor <reviewer> --role <role> --reason "not this month"
corvid approvals export --tenant office --since-ms 0 --out approvals.jsonl
```

Each reads the queue `corvid serve` keeps in `CORVID_SERVE_DATA_DIR`, or the file given with `--approvals-state`. Every decision is recorded with who made it and when; `corvid approvals inspect <id>` shows one approval with its history. A reviewer can only decide for their own organisation.

## Running it for real

- **Each provider's credentials**, from its own console: `CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`, with the provider's name in place of `GOOGLE` for another.
- **`CORVID_SERVE_DATA_DIR`**, where people, sessions and the approval queue are kept. Without it `corvid serve` keeps them in memory and they are gone when it stops.
- **`CORVID_CSRF_SECRET`**, the secret CSRF tokens are signed with. Without it, `corvid serve` makes one and keeps it in the data directory (`csrf-secret`), so a signed-in person can still write after a restart. Only the server's own user can read that file, on Unix and on Windows, and a server refuses to start on one other users can read: delete it, and the next start makes a new one. With no data directory it makes a new one each start, as its sessions are new too. Set it when several copies of the server must agree.
- **`CORVID_PUBLIC_URL`**, the address people reach the application at, which a provider sends a person back to once they sign in. A server whose provider's credentials are set does not start without it, since it never takes that address from a request: a request's `Host` is whatever the caller wrote. It must be an `https://` address, or an `http://` address of this computer (`127.0.0.1`, `[::1]` or `localhost`) to try a provider locally, such as `CORVID_PUBLIC_URL=http://127.0.0.1:8080`. A server that signs in only through `--dev-sign-in` needs none.

A server built with `corvid build --target=server` that has signed-in routes is what you deploy, so it does not choose where sign-ins, approvals and held requests are kept: you do. Set `CORVID_SERVE_DATA_DIR` to a directory to keep them across restarts, or `CORVID_SERVE_STATE=memory` to keep them only while the server runs, as `corvid serve` does with no directory. With neither, or both, it refuses to start and names both. Told to keep nothing, it makes a directory only its own user can read, for that run alone, and removes it when it stops on Ctrl-C or SIGTERM. Its CSRF secret follows `corvid serve`'s rule: `CORVID_CSRF_SECRET` when set, otherwise the one kept in its data directory. It names every setting that is missing, all at once.

`corvid auth migrate` creates the stores in the data directory ahead of time; it is safe to run on every deploy.

## Supply an API key privately

Keep the key in your secret manager before issuing it. Give the command
a file readable only by the service account, a pipe with `--key-file -`,
or the name of an environment variable that holds the key.

```sh
corvid auth keys issue --key-id worker --service-actor worker --tenant office --key-file /run/secrets/worker
corvid auth keys rotate --key-id worker --service-actor worker --tenant office --new-key-id worker-next --key-env NEXT_WORKER_KEY
```

The commands return metadata. The JSON field `raw_key` is now `null`.
The old `--raw-key` and `--new-raw-key` options still work with a warning
because the key can appear in shell history and the process list.

## Not built yet

- **Calling a route with an API key.** `corvid auth keys issue`, `rotate` and `revoke` keep keys in the store, hashed and scoped to an organisation, but no route reads a key from a request yet: whichever header you send it in, the answer is `401`. A route accepts a signed-in person's session or an assistant's grant, and nothing else.
- **`first_login: approval_required`**, where a person's first sign-in waits for someone to approve it.

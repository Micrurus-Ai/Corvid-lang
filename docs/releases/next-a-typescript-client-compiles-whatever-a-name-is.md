# A TypeScript client compiles whatever a name is

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A generated TypeScript client compiles when a name in your program is a word of TypeScript.** An action's parameter or a route's path segment named `new`, `class` or `default`, and an action named `client` or `constructor`, gave an `api.ts` with syntax errors. In an app that people sign in to, so did an action named `session` or `logout`. The name you write in TypeScript now has an underscore after it, `new_`, as in the Python client. The server is sent the name your program declares.

**The starter from `corvid generate frontend` compiles when a field has a JSON key that is not a plain name**, such as `@json(key: "cf-turnstile-response")`.

A client that compiled before is written as it was.

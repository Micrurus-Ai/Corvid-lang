# A TypeScript client compiles whatever a name is

You can name a parameter `new` or an action `client`. In the generated TypeScript client it is `new_` and `client_`; what is sent keeps your name. If another parameter or action already has that name, one more underscore is added. A record's fields keep their JSON keys, whatever they are. See [Use your app from TypeScript](../docs/guides/other-languages.md#use-your-app-from-typescript).

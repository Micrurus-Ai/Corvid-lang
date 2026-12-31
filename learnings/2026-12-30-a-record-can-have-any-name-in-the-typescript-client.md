# A record can have any name in the TypeScript client

Name a record `Page`, `Api` or `Promise`, and import it from the generated `types.ts` by that name. Beside TypeScript's own `Promise`, import it as another: `import type { Promise as Kept } from "./types"`. A record named `string`, `number` or `class` is `string_`, `number_` or `class_` there. See [Use your app from TypeScript](../docs/guides/other-languages.md#use-your-app-from-typescript).

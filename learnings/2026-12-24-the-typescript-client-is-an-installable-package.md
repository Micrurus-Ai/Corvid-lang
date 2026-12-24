# Install the TypeScript client from a folder

`@corvid-lang/client` is not on npm yet, and can now be installed like any package. In a copy of the Corvid repository, run `npm ci` and `npm run build` in `sdk/typescript/client`. Then run `npm install --install-links <that folder>` in your project.

It installs built JavaScript with its types. If you installed the folder without building it before, build it now: the package no longer holds its TypeScript source.

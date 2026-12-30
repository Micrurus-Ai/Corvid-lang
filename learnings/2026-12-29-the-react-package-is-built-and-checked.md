# Install the React package from a folder

`@corvid-lang/react` is not on npm yet, and can now be installed like any package. In a copy of the Corvid repository, run `npm ci` and `npm run build` in `sdk/typescript/client`, then in `sdk/typescript/react`. Then run `npm install --install-links` with both folders in your project.

It installs built JavaScript with its types. If you installed the folder without building it before, build it now: the package no longer holds its TypeScript source. It asks for the same version of `@corvid-lang/client`.

`corvid generate frontend` writes a starter that uses both, and its README has the steps.

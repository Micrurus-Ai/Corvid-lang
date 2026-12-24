# The TypeScript client is published with each release

Each stable or beta release of Corvid publishes its TypeScript client to npm at the same version, with npm's provenance linking the package to the release run that built it. A beta is published under npm's `beta` tag, so a plain `npm install` of the client gets the newest stable release, and `@beta` gets the newest beta. The package's npm name is not settled yet.

This starts once the package's npm name, scope and token are in place. Until then, a release says on its run page that the client was not published.

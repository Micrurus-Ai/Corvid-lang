# A built server serves the Application Contract

The server `corvid build --target=server` makes now answers `GET /.well-known/corvid` with the Application Contract, as `corvid serve` does. An assistant or a generated client pointed at a deployed app reads its actions, who may call them, which an assistant may use, and what each can cost.

- **The costs are the deployment's.** The server prices the contract when it starts, with the prices in the `corvid.toml` beside it and the default model `CORVID_MODEL` names. A prompt that names no model is priced at that default. Both servers price through the same function, so the two contracts are the same.
- **A server that cannot price its contract does not start**, and says why. It never serves prices it would not charge.

# Receipts and signed builds

## What signing buys you

A signed Corvid build produces a **cdylib** with two embedded symbols:

1. `CORVID_ABI_DESCRIPTOR`, the library's typed interface.
2. `CORVID_ABI_ATTESTATION`, a DSSE envelope that signs that descriptor
   with your ed25519 key.

The separate-binary verifier `corvid-abi-verify` rebuilds the ABI
descriptor from source through a separate process and byte-compares
it with the cdylib's embedded descriptor. This catches post-link
tampering and build-cache drift. See
[`docs/security/model.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/security/model.md)
for the threat model and TCB.

Not built yet: a signed receipt of the build inputs (source hashes,
dependency tree, toolchain) and a signed list of the guarantees the
binary carries, written next to the library.

## Producing a signed build

```sh
corvid build src/lib.cor --target=cdylib --sign signing.key
```

`--sign` takes the path to your ed25519 seed (64 hex characters or 32
raw bytes). Without `--sign`, the build reads the seed from the
`CORVID_SIGNING_KEY` environment variable; with neither, the library is
built unsigned. `--key-id` names the key inside the envelope.

## Verifying a signed build

```sh
corvid receipt verify-abi target/cdylib/libmy_app.so --key signing.pub
```

It checks the envelope's signature against the public key, and that
the descriptor it signs is the one embedded in the library, so a change
to either side is caught. It exits 0 when verified, 2 when the library
carries no attestation (your host decides what that means), and 1 on
any other failure, with a message naming it.

## Signing keys

Corvid does not manage signing keys. Keep the seed out of the
repository: pass its path to `--sign`, or set `CORVID_SIGNING_KEY` in
the build's environment from your secret store.

## Rotating keys

Corvid has no key-rotation command for build signing. To rotate, build
with the new seed and publish the new public key. A library signed
with the old key still verifies against the old public key, so keep
the public keys you have published.

## Public verifiability

Publish your public key alongside the binary. Third parties verify with:

```sh
corvid receipt verify-abi <binary> --key <public-key-file>
```

The verifier uses only the public key and the library itself. No
host-secret access is required to verify.

## What signing does NOT defend

- A compromised signing key signs malicious binaries that pass
  verification. Host responsibility.
- A compromised compiler toolchain (rustc, the linker) can produce a
  binary that doesn't match its source. Out of scope for v1.0.

The
[security model](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/security/model.md)
enumerates the trusted computing base.

# A built server's readiness check under `--dev-sign-in` checks the development store

A built server started with `--dev-sign-in` answered `/readyz` by checking `auth.sqlite`, the store for real sign-ins, and created it empty if it was missing. It now checks `dev-sign-in.sqlite`, the store people sign in to under the flag, and leaves `auth.sqlite` alone, as `corvid serve` already did.

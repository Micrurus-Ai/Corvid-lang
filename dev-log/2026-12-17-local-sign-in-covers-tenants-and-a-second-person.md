# Local sign-in covers every organisation rule and a second person

2026-12-17. Market readiness item 5a, all but its browser check.

## What was done

Item 5a asked for four things. Where each stands:

- **The `corvid dev` console's sign-in buttons should open the development page under `--dev-sign-in`.** Already true. The buttons go to `/auth/<provider>/login`, which under `--dev-sign-in` redirects to `/auth/dev` for a provider with no credentials. That came with item 5, and `serve_dev_sign_in` holds it.
- **A server test for the `from_claim` and `from_invitation` organisation forms.** Added, in `dev_sign_in_tenants_and_a_second_person`:
  - `from_invitation`: the page asks which organisation, signs the person into the one typed, puts them in `dev` when none is typed, and refuses a name that is not plain.
  - `from_claim(...) allow "acme, globex"`: the page offers exactly the list, and refuses any other organisation and none at all.
- **An approval reviewed by a second development user.** Added: a local editor asks, and the request waits (202). The editor, who holds no `approvals.decide`, is refused (403) when deciding it. A second local person with the reviewer role sees it in `/__approvals` and approves it, and the action runs (`40`). Every person signs in through the page itself; nobody is planted in the store.
- **A browser check of the page.** Not done. It stays open on the list.

## Tested

- `cargo nextest run -p corvid-cli --test dev_sign_in_tenants_and_a_second_person`: 3 passed.
- These tests hold behaviour that already worked, so there is no failing run before them.

## Not tested

- The page in a browser: keyboard use, labels read by a screen reader, contrast.

### Declared screen state for a review desk

The project board reads whole cards. A screen with private fields needs a narrower action result. The review desk selects the caller's row once through a shared lookup and projects its document and review status into a record used by both the page and the delegated action. The note stays on the human page. The verification script reads the protected screen, calls the tool before and after the person's revision-checked change, then retries the same token after revocation. Per-tab selection remains on the frontend roadmap. [Design](docs/proposals/declared-screen-state.md)

The [hosted Edge check](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/46501218270) passed with `python -B scripts/verify_declared_screen_state.py --cli target/debug/corvid.exe --channel msedge`. After integrating main through `ecb5fa5b`, the same script with `--http-only` passed against a CLI built with `cargo +1.98.0 build --offline --locked -p corvid-cli --bin corvid`. The delegated response contained exactly the document and review status before and after the edit. Revocation returned HTTP 401 to the assistant while the reviewer could still load the desk.

The earlier workspace failure came from seven stack tests using the PR branch names inside a fixture repository. Main's `16a0e7bf` fix preserves the commit range given to the CLI. With the PR's GitHub base and head environment variables set, `cargo +1.98.0 test --offline --locked -p corvid-cli --test stacked_driver --test cli_reference_doc` passed all 13 tests.


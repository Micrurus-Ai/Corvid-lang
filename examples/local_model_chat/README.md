# Local model chat

Provider-neutral local LLM execution through Corvid's shared LLM adapter surface.

## Setup

From this directory:

```sh
set CORVID_TEST_MOCK_LLM=1
set CORVID_TEST_MOCK_LLM_RESPONSE=provider-neutral local inference with deterministic replay.
set CORVID_MODEL=ollama:llama3.2
cargo run -q -p corvid-cli -- build
cargo run -q -p corvid-cli -- run
```

`CORVID_TEST_MOCK_LLM` is a test switch. `corvid run` honours it and says so on standard error as it starts (`corvid: test switches are on: ...`). `corvid serve` refuses to start with one set unless it is given `--for-tests`. See [test switches](../../docs/book/15-testing.md#test-switches).

On macOS or Linux, use `export` instead of `set`.

Expected output:

```text
"provider-neutral local inference with deterministic replay."
```

## What It Shows

- The Corvid program calls a prompt through the shared LLM runtime surface.
- Tests use the env-backed mock adapter, so the demo runs offline and in CI.
- The project config makes plain `corvid run` use the interpreter tier, which
  is where prompt provider dispatch, tracing, and replay substitution live.
- The committed trace fixture replays the chat flow without a live Ollama
  process.

## Verify

From the repository root:

```sh
set CORVID_TEST_MOCK_LLM=1
set CORVID_TEST_MOCK_LLM_RESPONSE=provider-neutral local inference with deterministic replay.
set CORVID_MODEL=ollama:llama3.2
cargo run -q -p corvid-cli -- test examples/local_model_chat/tests/unit.cor
cargo run -q -p corvid-cli -- test examples/local_model_chat/tests/integration.cor
cargo run -q -p corvid-cli -- test examples/local_model_chat/tests/replay_invariant.cor
cargo run -q -p corvid-cli -- eval examples/local_model_chat/evals/local_model_chat.cor
cargo run -q -p corvid-cli -- replay examples/local_model_chat/traces/local_model_chat_mock_chat.jsonl
cargo run -q -p corvid-cli -- replay examples/local_model_chat/seed/traces/local_model_chat_mock_chat.jsonl
```

Hardening docs live under `docs/`:

- `real-providers.md` lists the opt-in Ollama environment variables.
- `security-model.md` names the app-specific trust boundary, threats,
  non-goals, and adversarial test coverage.
- `runbook.md` covers deploy, observe, rollback, and incident response.

## How To Modify

Change the prompt body or `chat` return shape in `src/main.cor`, then update
the tests, eval assertions, seed data, and replay trace together. If the demo
switches to a new local provider, keep mock, replay, and real mode on the same
typed `LocalChatTurn` surface.

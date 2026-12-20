# Sealed columns in native code

Status: proposed and built 2026-12-20 by the Mac session. The first of the three widenings in [tables in native code](tables-in-native-code.md), slice 8, and of the open item on [#735](https://github.com/Micrurus-Ai/Corvid-lang/issues/735).

## What is wrong today

A table whose record has a `Secret` field stores it sealed: encrypted with the database's data key, bound to its table, column and row, so the database and the trace hold only ciphertext.

```corvid
database vault:
    engine: sqlite
    location: "vault.sqlite"
    encryption: key(secret("VAULT_KEY"))

table Account:
    key name: String
    token: Secret

agent remember(name: String, token: Secret) -> Bool:
    Account.insert(Account(name, token))
    return match Account.get(name):
        Some(account) -> account.token == token
        None -> false
```

`corvid run` runs this. `corvid build` refuses it: "table `Account`'s column `token` holds a `Secret`, which native code does not seal and open yet" (`corvid_ir::table_not_native`). The runtime refuses it again at start (`table_exports::not_native`). So no program that keeps a credential, an API key a user gave it, or anything else a person would not want stored in the clear, can be built.

## The design

**The sealing moves into the runtime, and both engines call it.** The code that seals and opens a column was in the interpreter (`corvid-vm/src/interp/tables.rs`). A built program does not carry the interpreter, so it moves to `corvid-runtime/src/tables/sealed.rs`. It works on what both engines have: the `DataKey` or `Keyring`, a `Secret`, and the context built from the table's name, the column and the row's key text. The interpreter calls it with the same results. This first step is a pure move, and no answer changes.

**A native write.** A native table write passes each value as public-JSON text (`corvid_table_insert` and the others). A `Secret` has no public JSON, so the code generator encodes a value that holds one with a form of its own, `SecretForm::Stored`, behind a new encoder export for stored rows (`corvid_json_encode_stored`): each secret is its text, and a key made by `decode_base64_after`, which has no text, is written as a marker object that no secret's text can be, which sealing refuses with the interpreter's sentence. The runtime's `table_write` then turns the row into columns. For each `ColumnKind::Sealed` column it seals the text with the keyring named by the `DeclaredTable`'s `encryption_key_secret` (`Runtime::data_keyring`, the call the interpreter makes), bound to `DeclaredTable::live_key` of the row. The plain text exists only in the argument string, inside the process, until the call returns and the string is released. It is never logged, and a table with a sealed column is never recorded (`DeclaredTable`'s rule, already shared).

**A native read.** `json_from_row` refuses a sealed column today. A native read opens it first, with the same runtime function and the row's key read from its plain columns, as the interpreter does. The decoder then builds a `Secret` object from the text (`NativeValues::accepts_secrets`, which a tool's secret answer already uses). The opened text goes from the opening straight into the `Secret` object, and nothing writes it out.

**A query.** Comparing or ordering by a sealed column is refused by the checker for both engines (`a_secret_column_needs_a_key_and_is_never_compared_ordered_or_sent_live`), since the database holds only ciphertext. A query's rows are opened as a read's are.

**What a user sees.** The same rows and the same refusals on both engines. A missing key ("table `Account` has `Secret` columns, but its database declares no data key", or the secret store's own words for a key that is not set), a value sealed for another row, and a key made by `decode_base64_after`, which has no text to store, are each refused with the interpreter's sentence, because the sentence comes from the one function.

## Three tiers

- **Backend:** credentials a program keeps are sealed at rest on both engines, from one implementation.
- **Interface:** nothing new. A `Secret` never reaches a page, and that stays the rule.
- **AI:** an assistant's action that stores a token a person gave it now runs in a built server. The trace shows the call and never the token, as under `corvid serve`.

## Alternatives

- **Native code seals the value itself**, by calling a seal export per field before the write. That needs the row's key before the row is written, which the runtime already computes from the same JSON, so the context would be built twice. Refused: two places would build the bound context.
- **Pass the `Secret` object's pointer in the row's text.** That would add a form of public JSON that is not JSON a reader could check. Refused.
- **Keep the sealing in `corvid-vm` and link it in.** A built program does not carry the interpreter. Refused.

## Slices

1. [x] **The move** (done 2026-12-20, #1064; pure refactor, agreed with the interpreter's session 2026-12-20): `tables/sealed.rs` in the runtime holds `sealed_context`, `seal_secret` and `open_sealed`, with the same bound context, key types and error words. `seal_column` and `open_column` read the interpreter's own `Value` and `Type`, which the runtime cannot name, so they stay in `corvid-vm` as the parts that unwrap and wrap an `Option`, calling the moved functions. `open_sealed` answers a `Secret`, never its text, so no opened text becomes reachable from a crate that could not reach it before. `rekey.rs` reseals through `value_row` and needs no change. The pull request runs the whole suite (`full-ci`).
2. [x] **Write and read natively** (done 2026-12-20, `crates/corvid-driver/tests/native_sealed_columns.rs`): the encoder export, sealing in `table_write`, opening in `get` and a query. The refusals in `table_not_native` and `table_exports::not_native` are lifted only once this test passes, run on the interpreter and as a built binary:
   - the cases of `crates/corvid-driver/tests/tables_sealed_columns.rs`: stored sealed and read back with the database holding `corvid:v1:` ciphertext and not the token; a key not set, or not 32 bytes, refused by name without quoting it; a previous key reading old rows while writes use the current one;
   - a row sealed by `corvid run` is opened by a built program, and a row sealed by a built program is opened by `corvid run`;
   - a sealed value moved to another row key, or to another column, refuses to open on both engines, with the same words;
   - `corvid migrate rekey` moves rows a built program sealed under a previous key, and a built program then reads them under the current key.

## Out of scope

`corvid rekey` on a built program (it is a command, not a program feature), `Embedding` columns and a `grounded` table, which are the other two widenings.

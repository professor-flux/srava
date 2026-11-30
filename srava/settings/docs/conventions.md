# Settings — Conventions

How Settings' code is written and reviewed. The contract it serves is
[`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Writing

- **A setting is a `Settings` field, a `Field` and a `Value` variant, and a
  row of the file table (`design.md` §2).** The exhaustive matches in
  `file.rs` (`key`, `Value::field`, `with`, `toml_value`) then fail to compile
  until it has a key, so one left out cannot make a setting the page shows
  but cannot save.
- **A check lives in the type's sole constructor**: a value is refused where it
  is built, so a value that exists is one that passed. Nothing re-checks it
  later.

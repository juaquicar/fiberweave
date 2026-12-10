# Contributing to fiberweave

Bug reports, fixes, better design rules, new export formats, tests and
documentation are all welcome. Contributions are accepted under the terms in
[Licensing of contributions](#licensing-of-contributions), so please read that
section before you send one.

## Development setup

```bash
git clone https://github.com/juaquicar/fiberweave.git
cd fiberweave
cargo build
cargo test --workspace
```

To build the browser version you also need the `wasm32-unknown-unknown` target:

```bash
rustup target add wasm32-unknown-unknown
cargo build --release -p fiberweave-wasm --target wasm32-unknown-unknown
```

## Pull requests

* one topic per pull request, branched from `main`
* `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` pass (CI runs the same checks)
* tests for new behaviour and for bugs you fix
* if you change a design rule or an optical budget, say where the value comes
  from (standard, datasheet or field practice)
* never commit credentials, tokens or real customer data, not even in examples
  or tests

## Why fiberweave is AGPL

fiberweave is licensed under the
[GNU Affero General Public License v3.0 or later](LICENSE) on purpose, and
that will not change for the open-source version.

The most natural way to use a tool like this is as a web service: a planning
portal, a SaaS for operators, a feature inside a GIS platform. Under a
permissive licence (MIT, Apache) or even the plain GPL, anyone could take the
engine, improve it and sell it as a closed online service without giving
anything back, because running software on a server is not "distributing" it.

The AGPL closes that gap. If you run a modified fiberweave for other people
over a network, you must offer those users the source code of your version
under the same licence. In practice this means:

* **you can** use fiberweave for free, for any purpose, including commercial
  network design work for your clients;
* **you can** study it, change it and run your changes internally;
* **you can** redistribute it or offer it as a service, **as long as** you
  publish the complete source of your version under AGPL-3.0-or-later;
* **you cannot** turn it, or a modified version, into a closed product or
  closed online service.

This keeps every improvement to fiberweave available to everyone who plans
fibre networks, which is the point of the project. If the AGPL does not fit
your use (for example, you want to embed fiberweave in a proprietary product or
a closed service), you can buy a **commercial licence** from the copyright
holder, Juan Manuel Quijada: contact him through
[GitHub](https://github.com/juaquicar).

## Licensing of contributions

Juan Manuel Quijada holds the copyright on fiberweave and publishes it under
the [GNU Affero General Public License v3.0 or later](LICENSE). So that he can
keep offering it under the AGPL and, when needed, under separate commercial
terms, contributions are accepted only on these terms. By sending a
contribution (a pull request, patch, code, tests, documentation or data) you
confirm that:

1. You wrote it yourself, or you otherwise have the right to submit it under
   these terms, and it does not include code you are not allowed to share.
2. You release it to everyone under AGPL-3.0-or-later, like the rest of
   fiberweave.
3. You also grant Juan Manuel Quijada a perpetual, worldwide, non-exclusive,
   royalty-free and irrevocable licence to use, copy, modify, sublicense and
   distribute your contribution under any other licence, open source or
   commercial. This lets him offer fiberweave under other terms without asking
   every contributor again; the public version stays AGPL.
4. You keep the copyright on your contribution and may use it in any way you
   like.

If you do not agree with these terms, please do not send the contribution.

## Reporting bugs

Open an issue with the town or area you designed, the parameters you used,
what you expected and what happened. Security problems should not go in public
issues: write to the maintainer instead.

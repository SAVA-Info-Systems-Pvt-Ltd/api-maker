# Contributing to API Maker

Thank you for helping to improve API Maker®. This page tells you how a change gets from your computer into a release.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md). A security problem is not reported here:
read [SECURITY.md](SECURITY.md).

## What we welcome

- A bug report with the steps to repeat it, or a fix for one.
- A test that shows a wrong answer of an API.
- A fix for a wrong, old or unclear sentence in a README, a message or the admin panel.
- A faster path, with the numbers from before and after.

For a new feature, a new setting, a new dependency or a change of how an API answers, **open an issue first** and wait
for an answer. It saves you the work of a pull request we can not take. Apps that already run on API Maker depend on
its APIs: an answer that changes shape breaks them.

## The repository

| Folder | What it is | Guide |
|---|---|---|
| `api_maker_be/` | The engine, in Rust: one Cargo workspace | [README](api_maker_be/README.md), [internal/README.md](api_maker_be/internal/README.md) |
| `api_maker_fe/` | The admin panel, in Angular | [README](api_maker_fe/README.md) |

## Set up

You need:

- Rust through rustup: the toolchain of `api_maker_be/rust-toolchain.toml` installs by itself.
- Node.js 22 and pnpm (the panel names its pnpm version in `packageManager` of `api_maker_fe/package.json`).
- Docker, for the sandboxes that run the code of the accounts, and a Redis.

```sh
# The engine, on port 48247
cd api_maker_be
cp .env.example .env          # fill in the three secrets
scripts/dev/rust.sh

# The admin panel, on http://localhost:5627
cd api_maker_fe
pnpm install
pnpm start
```

Default sign-in of a new installation: `admin@admin.com` / `Admin_123456789`.

## Before you open a pull request

**The engine** (`api_maker_be/`):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets      # no warning
CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm AM_TEST_WITHOUT_SUPABASE=1 cargo test --workspace
```

Tests that need a database, Redis or Docker are skipped unless a variable names it (`AM_TEST_REDIS`,
`AM_TEST_MYSQL`, …): [internal/README.md](api_maker_be/internal/README.md) lists them. Run the ones your change
touches.

A change of what Supabase apps ask (`/rest/v1`, `/auth/v1`, `/storage/v1`, `/realtime/v1`, `/functions/v1`,
`api_maker_be project supabase`) is held against what Supabase answered. With Docker running:

```sh
scripts/test-all/run.sh cargo supabase
```

`AM_TEST_WITHOUT_SUPABASE=1` above leaves these tests out. Without it, and without the services they ask, they fail.

**The admin panel** (`api_maker_fe/`):

```sh
node_modules/.bin/ngc -p tsconfig.app.json --noEmit    # TypeScript and templates
npm test
pnpm run build:prod-fe                                 # the production build
```

Look at the pages you changed in the light and the dark theme.

## Rules for the code

- Keep a change small and about one thing. Do not reformat or rename code that your change does not need.
- Add or change a test with every fix and every new behaviour.
- A word in the admin panel or in a message is short and plain: say what happened and what to do next.
- No secret in the code, the tests or the logs. A test uses made-up values.
- Do not edit generated files by hand (the assets that `api_maker_be/tools/` writes, the names that
  `api_maker_be/clients/names.py` writes): change their source and run the script again.
- A new dependency needs a reason that a few lines of code can not answer, and its lock file in the same pull request
  (`Cargo.lock`, `pnpm-lock.yaml`, `package-lock.json`).

## Pull requests

- Write the title in the imperative mood and in under 70 characters: `Fix the count of a filtered MongoDB table`.
- Say what you changed and why, link the issue (`Fixes #123`), and add a screenshot for a change of the admin panel.
- A maintainer reviews every pull request. You may be asked to change it. We may also close one that does not fit API
  Maker, and we will say why.

## License of your contribution

API Maker is under the [Apache License 2.0](LICENSE). As section 5 of that license says, a contribution that you send
on purpose is under the same license, unless you state otherwise in writing. Send only what you wrote yourself or have
the right to send.

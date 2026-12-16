## What this changes

<!-- What and why, in a few sentences. Link the issue: "Fixes #123". Add a screenshot for a change of the admin panel. -->

## Checklist

- [ ] A maintainer agreed to this change in an issue (not needed for a typo or a small fix).
- [ ] Engine (`api_maker_be/`): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets` with no warning,
      and the tests of what I changed pass (`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm cargo test …`).
- [ ] Admin panel (`api_maker_fe/`): `ngc -p tsconfig.app.json --noEmit`, `npm test` and `pnpm run build:prod-fe` pass,
      and I looked at the page in the light and the dark theme.
- [ ] I added or changed a test for the fix or the new behaviour.
- [ ] No secret, token or connection string of a real system is in the code, the tests or the screenshots.
- [ ] If I changed a dependency, its lock file has the change too.

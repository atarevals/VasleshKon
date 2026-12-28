## What changes and why

<!-- Link the issue: Fixes #123 -->

## How it was tested

<!-- Windows version, commands, screenshots for UI changes -->

## Checklist

- [ ] The title follows the [commit style](https://github.com/atarevals/VasleshKon/blob/main/AGENTS.md#commits), such as `fix(dns): ...`
- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] `flutter analyze` and `flutter test` pass in `app/` (if the app changed)
- [ ] Changes to the service, hosts file or DNS were tried in a VM, not on a daily PC
- [ ] New third-party code or assets are listed under Credits

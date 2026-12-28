# Rules for contributors and AI agents

VasleshKon opens Discord, Roblox and Wattpad on filtered networks. It is a Flutter window over a Rust engine, for Windows now and other systems later.

## Where things go

| Change | Place |
| --- | --- |
| A rule, a default, a connection method, a text of the engine | `crates/core`. No Windows calls here. |
| Service, proxy, DNS, hosts, setup, tray, console | `crates/windows` |
| A message between the window and the engine | `contract/v1.proto`, then `tools/generate.ps1` |
| A page or a widget | `app/lib/features/<feature>/` |
| Colours, fonts, shared widgets | `app/lib/ui/` |
| Packages and releases | `tools/`, `.github/workflows/` |

The window shows what the engine reports. It never decides a product rule itself.

## Rules

- Make the smallest change that solves the problem. No refactors on the side.
- Setup must be able to roll back, and uninstall must leave nothing behind.
- Touch only the hosts lines, DNS rule and Discord keys that VasleshKon owns.
- Never edit generated files: `app/lib/engine/generated/`, `crates/wire/src/generated/`.
- A bug fix comes with a test that fails without it.
- Try changes to the service, hosts file or DNS in a VM (`tests/vm/`), never on a daily PC.
- Never commit keys, tokens, logs or personal data.
- New third-party code or assets go under Credits in `README.md`.

## Check before you push

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app; flutter analyze; flutter test
```

Some tests read this PC. A few of them expect that VasleshKon is not installed.

## Commits

One change per commit, straight to `main` for maintainers, in the [Conventional Commits](https://www.conventionalcommits.org) style:

```
fix(dns): keep hand-set servers when the DNS is restored
```

- Types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`.
- Scopes: `app`, `core`, `proxy`, `dns`, `setup`, `tray`, `cli`, `release`.
- Say what the user gets, in lower case, without a full stop. `feat`, `fix` and `perf` go into the changelog as written.

## Releases

`tools/bump.ps1 3.0.0-beta.2` sets the version, updates `CHANGELOG.md`, commits `release: version 3.0.0-beta.2` and tags it. Pushing the tag publishes the release.

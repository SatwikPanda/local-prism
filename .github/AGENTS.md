# `.github/` — CI & Automated GitHub Releases

GitHub Actions workflows validating builds/tests and publishing Windows release artifacts.

## Files

- **`workflows/ci.yml`**: Runs on every push or pull request to `main` (`windows-latest`):
  1. `cargo test --locked`
  2. `cargo build --release --locked`
- **`workflows/release.yml`**: Runs on `v*` tag pushes, pushes to `main` (when `v<Cargo.toml version>` tag does not yet exist on `origin`), or manual `workflow_dispatch`:
  1. Determines `tag` (`refs/tags/*`, `inputs.tag`, or `v<Cargo.toml version>`).
  2. Runs `cargo test --locked` and `cargo build --release --locked`.
  3. Ensures Inno Setup 6 (`ISCC.exe`) is available (installs via Chocolatey `innosetup` if missing).
  4. Invokes `.\packaging\build-release.ps1 -Tag <tag> -SkipBuild -SkipTests`.
  5. Publishes a GitHub Release via `softprops/action-gh-release@v2` attaching:
     - `dist/prism-local-<tag>-windows-x86_64-setup.exe`
     - `dist/prism-local-<tag>-windows-x86_64.zip`
     - `dist/prism-local.exe`
     - `dist/SHA256SUMS.txt`

## Maintenance Rule

Update this `AGENTS.md` whenever workflow triggers, runner requirements, or published release asset paths change.

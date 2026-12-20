# Releasing Focal

macOS ARM64 releases are automated by [`.github/workflows/release.yml`](.github/workflows/release.yml): building `Focal.app`, publishing the GitHub Release, and updating `Casks/focal.rb` in [`chenzizhao/homebrew-tap`](https://github.com/chenzizhao/homebrew-tap).

## Prerequisites

- Repository secret `HOMEBREW_TAP_DEPLOY_KEY` (SSH deploy key with write access to `chenzizhao/homebrew-tap`).

## Steps

1. If bumping the version, update `version` in `crates/focal/Cargo.toml`, run `mise run check`, and merge to `main`.
2. Trigger a release by pushing a matching tag (`vX.Y.Z` or `vX.Y.Z-N`, where `X.Y.Z` matches `crates/focal/Cargo.toml`):

   ```sh
   git tag -a v0.7.0-2 -m "Focal 0.7.0-2"
   git push origin v0.7.0-2
   ```

   Or trigger manually from **Actions → Release → Run workflow** with the tag name.
3. The workflow builds an ad-hoc signed `Focal-<version>.zip` (+ `.sha256`) on `macos-15`, publishes/updates the GitHub Release, and commits the updated `Casks/focal.rb` (rendered from `packaging/focal.rb`) to `chenzizhao/homebrew-tap`.
4. Verify installation:

   ```sh
   brew upgrade --cask chenzizhao/tap/focal
   xattr -dr com.apple.quarantine /Applications/Focal.app
   ```

## Local builds

- `mise run bundle` builds `build/Focal.app`; `mise run install-app` installs it to `/Applications/Focal.app`.

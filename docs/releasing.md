# Initial public release

The project owner is `rafael12g`. The intended new repository is `rafael12g/SysTrace`. Existing repositories must never be repurposed. The initial local tag is `v0.1.0-alpha.1`. GitHub publication is a separate step, and no URLs in package metadata prove availability.

1. Inspect Git history, screenshots, GIF, notices, build provenance and the staged file list. Run `python3 scripts/privacy.py`. Re-run the tests in [CONTRIBUTING](../CONTRIBUTING.md) and check the locked dependencies against current RustSec advisories.
2. On a networked host use `gh auth status` and `gh api user --jq .login`. Confirm the exact owner and repository creation permission. Query `gh api repos/rafael12g/SysTrace`. Only a confirmed absence for the authenticated owner permits creation. Stop on connection or authorization errors.
3. From a clean checkout with no existing origin, create a fresh public repository and set its metadata. GitHub must accept the creation before any push.

```sh
gh repo create rafael12g/SysTrace --public --source=. --remote=origin \
  --description "Linux performance and energy monitor with a Rust TUI, PSS accounting and offline comparisons"
gh repo edit rafael12g/SysTrace --add-topic linux,rust,tui,energy-monitor,system-monitor,performance,benchmark
git push -u origin main
```

4. Check the CI result and ensure the origin belongs to the new repository. Push the exact reviewed tag with `git push origin refs/tags/v0.1.0-alpha.1`. The release workflow rebuilds, runs tests, scans history, checks the package payloads and creates a GitHub prerelease only after successful checks. Artifacts from another build can have different hashes.
5. Verify the published assets in a clean user account. Confirm that the release links, signatures when available and installer match the tag. Update the bilingual status lines only after verification.

The GitHub workflow files were parsed locally. Hosted runners, Rustfmt, Clippy, cargo-audit and remote uploads were not available during the local build. Formatting is advisory in this alpha. Resolve any workflow failures before promotion.

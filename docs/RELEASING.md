# Release checklist

## Source snapshot

- Check version in Cargo.toml, Cargo.lock and the bundle metadata in [bundle.py](../scripts/bundle.py). Update [CHANGELOG.md](../CHANGELOG.md).
- Rebuild from a clean tree using the pinned toolchain. Run [the checks](TESTING.md), including the relevant offscreen scenarios.
- Verify dependency versions, upstream hashes, [notices](../THIRD_PARTY_NOTICES.md) and the generated Rust inventory.
- Inspect tracked files, commit identities, Markdown links, issue forms and the archive contents. Exclude generated media, local test reports, build products, credentials and unrelated history.
- Check the intended owner and branch. After publishing, compare the remote commit and tree with the reviewed local snapshot.

## Binary distribution

Public binary distribution is pending license review. Before offering any app, ZIP or DMG, resolve the GPL and MITNA compatibility issue for the exact build. Audit both dynamically linked libraries and the standalone helper. Include required notices, source and build instructions. Verify the deployment target of every shipped dependency.

After that review, build from a clean checkout and audit the app copied from the mounted image. Compare against the previous version using `python3 scripts/audit.py dist/Xplayer.app /path/to/previous/Xplayer.app`. Check the Finder layout, fresh install, upgrade, launch, offline playback and exports. Verify the final signing identity, notarization, checksums and published download before announcing availability.

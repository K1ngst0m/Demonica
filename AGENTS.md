# Demonica

Read [Mido’s shared rules](engine/AGENTS.md) and check the pinned commit before editing. Keep Strange Journey rules, artwork selection, layouts and controls here. Share runtime fixes through Mido, verify affected games independently and pin a published engine commit.

Run `cargo fmt --check` and `cargo test --release --locked`. Use matching private inputs and profile copies for replay checks. Test live controls in SDL. Keep Redux and Classic saves separate.

Keep game data, personal paths, recordings, saves and build outputs out of Git. Use `Refs #123` in commits for reported issues, or a fully qualified reference for another repository.

For preview releases use `X.Y.Z-preview` in Cargo and `vX.Y.Z-preview` for the Git tag. Increment the patch number for the next preview. Mark it as a GitHub prerelease. Regenerate the packaged icons with `scripts/build-icons.sh` after changing `scripts/demonica.svg`.

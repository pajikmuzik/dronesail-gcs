# ADR 0036 — Releases: built by GitHub, signed apart, published by hand

- **Status:** Accepted (2026-12-26, for M9).

## Context
Installed apps trust one key ([ADR 0035](0035-updates-in-the-app.md)). Whoever can use it and publish a release can put a program on every pilot's computer. A build runs the code of hundreds of packages, and any of them could read what the build can read.

## Decision
A tag such as `v0.1.0-alpha` starts `.github/workflows/release.yml`:

1. **Check.** The tag, the three version numbers, the release notes and the public key must fit together, and the tagged commit must be on `main`.
2. **Build and try.** The same `installers.yml` as for every branch: built from nothing but the source (no cache), installed on clean machines and started.
3. **Sign.** A job of its own, with the key from the environment `release`. The maintainer has to allow it each time. It runs none of the build; from npm it uses only Tauri's signing tool, without install scripts.
4. **Draft.** The signatures are checked again with the public key that is in the app, by other code than the one that signed. Then `latest.json`, `SHA256SUMS.txt`, GitHub's proof of origin (an attestation) and a **draft** release are made.
5. **Publish.** Only the maintainer does that, by hand, after trying the files.

- **We don't use Tauri's `createUpdaterArtifacts`,** because it signs during the build. The update files are the same: the setup, the AppImage, and on macOS the app packed as `.app.tar.gz`.
- **Every build of a branch rehearses this** with a key made for that run, so the script is tried long before a release.
- **An alpha is a normal release,** not a "pre-release", which the app and the `latest` address would not find. The version itself (`0.1.0-alpha`), and so the file names, the title and the app, say alpha.
- **Every release gets a new number:** after `0.1.0-alpha` comes `0.1.1-alpha`, never `0.1.0`. The app would take plain `0.1.0` for newer, but Debian and Ubuntu take it for older.
- **A published version is never replaced.** The workflow refuses to touch it. A fault gets a new, higher version.

**Libraries in the AppImage.** It carries files of more than 100 Ubuntu packages, many under the LGPL. They are used unchanged and can be exchanged by unpacking the file. `tools/installers/appimage_notices.py` finds the package of every file inside, fails if there is none, and puts the notices and licence texts into the AppImage. A list of the packages, with the address of the source of exactly that version at Launchpad, is inside too and beside the AppImage in the release. We link to the source instead of copying it (several hundred MB for each release), as GPLv3 section 6d allows. LGPL 2.1 speaks of a copy "from the same place"; if anyone asks for one, we provide it.

## Consequences
- Losing the key or its password ends updates for every installed app; see ADR 0035.
- The attestation is entered in a public register as soon as the draft is made. It names the repository, the tag and the files' checksums.
- `SHA256SUMS.txt` finds a damaged download. Against somebody who can change the release only the signature and the attestation help.
- If Ubuntu's build machine takes a library from another source than Ubuntu, its address at Launchpad doesn't exist. Look at the list when the machine changes.

## References
- https://v2.tauri.app/plugin/updater/
- https://docs.github.com/en/actions/concepts/workflows-and-actions/deployment-environments
- https://docs.github.com/en/actions/concepts/security/artifact-attestations
- https://www.gnu.org/licenses/gpl-3.0.html#section6
- https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html

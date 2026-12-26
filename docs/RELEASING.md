# Making a release

For the maintainer. Why it works like this: [ADR 0036](adr/0036-releases.md). Nothing here publishes by itself; the last step is always yours.

## Once: the update key

You need the private update key and its password. Its public half is in `src-tauri/tauri.conf.json`. **Never send the key or the password to anybody, and never put them into the project.** Keep a copy of both in a second place.

On GitHub, in the project's **Settings → Environments**:

1. **New environment**, with the name `release`.
2. Tick **Required reviewers**, add yourself and save. Leave "Prevent self-review" off, or you can't allow your own release.
3. Under **Deployment branches and tags** choose **Selected branches and tags**, and add the **tag** rule `v*`.
4. Under **Environment secrets** add these two. Don't use "Repository secrets", which every workflow could read.

| Name | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | the whole text of the key file (the one **without** `.pub`) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | its password |

## Every time

1. **Prepare.** On a branch, set the version in `Cargo.toml`, `package.json` and `src-tauri/tauri.conf.json`, and run `npm install` and `cargo check` so that the lock files follow. As long as the app is an alpha, the version ends in `-alpha`, and the number goes up every time: `0.1.0-alpha`, `0.1.1-alpha`. Write `docs/releases/<version>.md`. Its text stands on the release page, so its links name the tag.
2. **Merge** into `main` and wait until **CI** is green.
3. **Tag** that commit, for example:

   ```bash
   git fetch origin && git tag v0.1.0-alpha origin/main && git push origin v0.1.0-alpha
   ```

4. **Allow the signing.** Under **Actions → Release** the run stops at **Sign the updates** after about 20 minutes. Look that the builds are green, then **Review deployments → release → Approve and deploy**.
5. **Try the draft.** It is under **Releases**, and only you see it. Download the files as a user would, install them and follow at least part A of [the list](COMPUTER_TESTING.md).
6. **Publish.** Open the draft with the pencil. "Set as a pre-release" must be **off** and "Set as the latest release" **on**, or the app won't find it. Then **Publish release**.
7. **Look once more.** In an older version of the app, **Settings → Preferences → About → Check for updates** offers the new one.

## When something is wrong

- **The workflow failed:** correct the cause. If it was only the secrets, **Re-run failed jobs** is enough. For a change in the code, delete the tag, merge the correction and tag again. A draft with the same version is replaced.
- **A published version has a fault:** don't change its files. Release a higher version. If the fault is dangerous, delete the bad release first, so that nobody gets it any more; computers that have it need the new one.
- **The key may be known to others:** delete the secrets, and say so on the release page. Installed apps can't learn a new key by themselves from a lost one, so pilots have to install the next version by hand.

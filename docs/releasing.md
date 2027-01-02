# Making a release

CI builds, tests and signs a release. The keys belong to the project owner, who decides when there is one, approves its signatures and publishes it. [ADR 0060](adr/0060-releases-signed-outside-ci.md) says how it is built, [ADR 0107](adr/0107-releases-signed-in-protected-jobs.md) how the keys are protected and what risk is left.

## Once: make the keys

Do this on a computer you trust, in your home directory and never in the repository. Keep a copy of the folder offline: a console accepts nothing signed with another key, so a lost key means installing every console again.

```sh
mkdir -m 0700 ~/bathynomos-keys ~/bathynomos-keys/update
gpg --homedir ~/bathynomos-keys/update --quick-generate-key "BathynomOS releases" ed25519 sign never
openssl req -x509 -newkey rsa:2048 -days 3650 -subj "/CN=BathynomOS releases" \
    -keyout ~/bathynomos-keys/boot-key.pem -out ~/bathynomos-keys/boot-certificate.pem
```

Both ask for a passphrase: give them the same one. Then propose the public half of the first key, and nothing else, in a pull request. In the repository:

```sh
mkdir -p image/release-key
gpg --homedir ~/bathynomos-keys/update --export --output image/release-key/update.pgp
```

## Once: give the keys to the jobs that sign

In the [settings of the repository](https://github.com/bathynomos/bathynomos/settings/environments), under "Environments", create the environment `release`. Set its rules before its secrets:

1. Tick "Required reviewers", and add the project owner alone. Leave "Prevent self-review" unticked: they start the release too.
2. Untick "Allow administrators to bypass configured protection rules", then save the rules.
3. Under "Deployment branches and tags", choose "Selected branches and tags", and add one rule: the branch `main`.

Then, on the computer that has the keys, with [GitHub CLI](https://cli.github.com/) signed in as the project owner (`gh auth login`):

```sh
cd ~/bathynomos-keys
gh secret set BOOT_KEY --env release --repo bathynomos/bathynomos < boot-key.pem
gh secret set BOOT_CERTIFICATE --env release --repo bathynomos/bathynomos < boot-certificate.pem
gpg --homedir update --armor --export-secret-keys | gh secret set UPDATE_KEY --env release --repo bathynomos/bathynomos
gh secret set PASSPHRASE --env release --repo bathynomos/bathynomos
```

The last one asks for the passphrase of the keys. The page of the environment then lists four secrets. They go nowhere else: not in the secrets of the repository or the organization, which every workflow can read, nor in a message or an issue.

Then take the keys and the access to GitHub off that computer. First open the offline copy on another one, and check that it holds everything: GitHub never shows a secret again.

```sh
gpgconf --homedir ~/bathynomos-keys/update --kill all
rm -r ~/bathynomos-keys
gh auth logout
```

## Once: let everyone read the sources

The licences of what BathynomOS contains ask for its sources to be public ([sources.md](sources.md)). GitHub creates their package as private. On the [page of its settings](https://github.com/orgs/bathynomos/packages/container/bathynomos%2Fsources/settings), under "Danger Zone", change the visibility to public. A release stops until it is.

## Once: freeze the saves

Before the beta, once no change to an engine or a core is left to merge, write the [kept saves](../tests/bathynomos-test-save/saves/README.md) again, merge them, and release from there. No later version writes them again.

## Once: register the address of catalogues

A catalogue without a path in its address is at `/.well-known/bathynomos-recipes/` ([ADR 0053](adr/0053-catalogues-for-every-player.md#easy-to-add)). Before the first release that is not an alpha, ask for that name as the [registry](https://www.iana.org/assignments/well-known-uris/) says:

- URI suffix: `bathynomos-recipes`
- Change controller: the BathynomOS project, https://github.com/bathynomos
- Specification document: https://github.com/bathynomos/bathynomos/blob/main/protocols/recipe-index.md
- Status: provisional
- Related information: a directory, which holds `index.toml` and the files that it names; `https` only

If another name is asked for, change it before the release.

## Each time

1. **Rehearse.** Start the workflow `release` on `main` with the version, as `1.2.0`, and leave "rehearsal" ticked. It publishes nothing.
2. **Build.** Start it again without "rehearsal". It builds the version for both processors, plays the scenarios and publishes the sources. Unless it is an alpha, the power is cut 100 times during updates to it, instead of 10.
3. **Approve, twice.** The job "Sign the boot files" then waits, and GitHub notifies the project owner: "Review deployments", tick `release`, "Approve and deploy". A few minutes later, "Sign the list" waits in the same way: from this approval on, every console accepts the files. Approve only a run that you started yourself, and reject any other: it gets the keys. Before the first approval, have somebody read what changed in these jobs since the last release:

   ```sh
   git log --patch v1.1.0..main -- .github/workflows/release.yml .github/actions system/bathynomos-release Cargo.lock
   ```

   The signed files are then in a draft release. A run left waiting holds back the next ones, and fails after 30 days.
4. **Publish.** Write the notes of the draft on GitHub, keep its link to the sources, then publish it as the latest release. Consoles find it within a day.

If a signature fails because of a secret, set it again, then choose "Re-run failed jobs": nothing is built again.

## An alpha

A version to try on a few machines before the first release, numbered below it, as `0.2.0`. It is made in the same way, with "alpha" ticked, and its draft is then a pre-release: leave it so when you publish it.

Consoles look for updates in the latest release, which a pre-release never is ([ADR 0049](adr/0049-updates-over-the-network.md)). So no console is told of an alpha, and one that has it finds the first release as an ordinary update. The files of an alpha are on its own page among the [releases](https://github.com/bathynomos/bathynomos/releases), not on that of the latest version, where the [player's guide](guide.md) leads. The next alpha, if there is one, comes by USB drive.

An alpha settles no format: a later version may not read its saves nor its library, and is then installed anew. The notes of that version say so.

## Repairing a mistake

A published version is never changed: a mistake is repaired by the next one.

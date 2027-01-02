# AGENTS.md

Working rules for agents and humans.

## Principles

1. **Console, not desktop.** The system is never visible: no cursor, no window appearing, no black frame; the one exception is in [experience.md](docs/design/experience.md#principles), principle 5. HOME always answers. BathynomOS decides what is on screen, who receives input and when a game runs.
2. **The assembled product, in the cloud, is the judge.** A milestone is done when the real image, booted in a VM by CI, passes a scenario and leaves evidence (screenshots, audio, log). Real hardware is the exception.
3. **Isolation.** Compositor, shell and game run in separate units; any one can crash without taking down the others.
4. **No in-house root code.** Privileged work goes through udisks2, logind, systemd-sysupdate, template units and polkit, over D-Bus.
5. **Hardware knowledge lives in standard places**: kernel, udev hwdb, InputPlumber profiles, `modprobe.d`. No code names a machine.
6. **Vertical slice before breadth.** A feature is finished only when it passes its scenario; independent ones advance side by side. No code unconnected to the product.
7. **One owner per piece of state**: one current-screen type, one settings struct, one database, one description of paths. Any duplicate is a defect.
8. **GPU end to end.** No CPU image copy between core or UI and screen.
9. **Justified boundaries.** Add a process for crash isolation, a crate for a dependency boundary. Never to divide work.

## Conventions

- Everything in the repository is in English: code, identifiers, documentation, comments, commit messages.
- Documentation is concise and factual: no filler, no marketing tone, no emojis.
- Before drawing a screen, in a mockup or in code, read [the charter](docs/design/charter.md): start from one of its templates, name it, and draw with the real components. A new template or shared element is agreed on before the screen that needs it.
- A change to a screen follows [the design system](docs/design/design-system.md) and is reviewed against [the review checklist](docs/design/review-checklist.md). In particular, show the art, avatar or icon that helps the player find something, and no other ([rule](docs/design/design-system.md#art-and-icons-or-text-alone)).
- Short-lived branches, one PR per change, green CI required before merge.
- Commit messages and PR texts carry no link to an agent's session. CI refuses them.
- No `unwrap`/`expect` on external input (files, devices, packages, sockets, D-Bus, Wayland clients).
- An action from another repository is named by the full commit of a release, with its version in a comment (`uses: actions/checkout@<commit> # v4.4.0`): a tag can be moved.
- `unsafe` is confined to named modules; every block carries a `// SAFETY:` comment.
- No test hooks in product binaries. The harness acts from outside: signals, systemd, virtual devices.
- A PR that adds something to the system says what it costs on the smallest machine, with 1 GB of memory: memory, wake-ups during a game, size in the image. Its reviewer checks the figures against the [targets](docs/adr/0098-memory-for-the-game-first.md#targets), and a PR that saves some lowers the limit in the same change.
- No line-count budgets. Structure prevents giant files, not a cap.
- No copied status files: progress lives in the forge's issues and milestones.
- A string of the interface is a whole sentence or label, never assembled from pieces, with a `//:` comment for translators when it has values or its English is ambiguous ([ADR 0030](docs/adr/0030-interface-translations.md)). A new or changed one comes with its translations: `cargo xtask translations update`, then fill in the `translations/` of its crate.
- A structural decision gets a short ADR in `docs/adr/`. A record that another replaces is deleted in the same PR, and its number is not used again.
- Work follows the [roadmap](https://github.com/bathynomos/bathynomos/issues/540), one list after the other and each from the top, and never comes down to a single part under way. As soon as the first open issue has no other independent part to start, those of the next ones start, several at a time, in that order, except where a decision record sets a later start. "ARM" is worked on beside the others, as the project owner wants. A part is independent when it needs nothing unmerged and does not rewrite what an open pull request changes. [Milestones](ARCHITECTURE.md#milestones) have names and no numbers. An idea is an issue labelled `idea`, without a place in that order; one that is refused is closed with the reason. A new idea is studied, with a throwaway prototype if it needs one, and given a place in the roadmap; its code starts in its turn, by the same rule. Repairs, of `main`, of CI or of what is delivered, do not wait their turn, except those of the milestone "Real machines", which have one in the roadmap.
- A PR names the issue that it moves forward, on a line of its own in its text: `Closes #N` when nothing is left of it, `Part of #N` otherwise, and for an issue that a failed run opened, which the next good run closes. One without an issue says `No issue`. CI refuses a PR without this line, except those of bots. Once it is merged, whoever merged it ticks what it did in the list "Progress" of the issue, with the number of the PR, and adds what is left; the first PR of an issue starts that list. Only what is on `main` is ticked, and a trial that the issue asks for only once it was made.
- Whoever starts an issue puts it "In progress", and back to "Todo" when they stop before its end and leave no PR open: `gh api -X PATCH repos/bathynomos/bathynomos/issues/N -f status="In progress"`. A PR from a branch of this repository does the first by itself with its line `Part of #N`; one from a fork or from another repository does not, so it is done by hand. GitHub moves by itself the issues that a PR closes, up to "Done".
- Several agents in parallel, never two on the same component.
- Anything unverified is marked "unverified".

## Verification

```sh
reuse lint
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked   # levels 1 and 2
cargo test -p bathynomos-shell --test text_fits --locked   # after a change of a screen or of a text, 20 minutes; `-- 1/3` for the first third
cargo test -p bathynomos-shell --test text_fits --locked -- translations 1/8   # the languages besides English and French, which the workflow Translations measures at night
cargo clippy -p bathynomos-emu --test cores --test cores-ps1 --locked -- -D warnings   # `--all-targets` skips it
cargo clippy -p bathynomos-shell --test text_fits --locked -- -D warnings   # skipped too
cargo clippy -p bathynomos-games -p bathynomos-sync --test systemd --locked -- -D warnings   # skipped too; the checks themselves run in CI
cargo clippy -p bathynomos-design -p bathynomos-controller --no-default-features --all-targets --locked -- -D warnings   # as an application without Qt or controllers uses them
BATHYNOMOS_CORES_DIR=<built cores> cargo test -p bathynomos-emu --test cores --test cores-ps1 --locked   # CI only
cargo clippy -p bathynomos-decoder -p bathynomos-gamestream -p bathynomos-remote --test sound --test sunshine --locked -- -D warnings   # skipped too
BATHYNOMOS_LIBRARIES_DIR=<built libraries> cargo test -p bathynomos-decoder --test sound --locked
BATHYNOMOS_LIBRARIES_DIR=<built libraries> xvfb-run -s "-screen 0 1280x720x24 -noreset" cargo test -p bathynomos-gamestream -p bathynomos-remote --test sunshine --locked   # needs Sunshine, Avahi and PulseAudio, as `tests.yml` installs them, and `bathynomos-compositor` built
cargo deny check
cargo xtask cores check   # recipes and engine manifests of `cores/`
cargo xtask parts check   # every part fetched from elsewhere is in parts.toml, and its version where it says; `watch` compares them with their sources
cargo xtask licenses bathynomos   # every crate of BathynomOS's programs has an allowed licence and its text
cargo xtask cores build --toolchain <system> --destdir <dir>   # CI only: installs the cores, building those that changed
cargo xtask libraries check   # recipes of `libraries/`; `build` installs them, with the options of `cores build`
cargo xtask machines --packages <dir> --u-boot <dir>   # at a new date of the ARM packages, or a new U-Boot: the machines they start and their sound, from the packages of the kernel, of its firmware, of alsa-ucm-conf and of systemd unpacked in the first, after `depmod`, and the boards of U-Boot's source
cargo xtask translations check   # every string of the interface in every language; `update` extracts new ones
cargo xtask shell-screens --games-dir <dir>   # captures of the shell under the headless compositor, a game played included; needs systemd 257 or later and PipeWire with a sink in the user session
cargo xtask text-entry   # the on-screen keyboard under the headless compositor, typed on and timed
python3 -B tools/design/check.py */bathynomos-*/qml system/bathynomos-shell/examples   # no literal colour, size or duration
python3 -B tools/navigation/check.py docs/design/navigation.toml
python3 -B tools/navigation/gen.py <file> && diff -u docs/design/navigation.toml <file>   # the graph is up to date
```

Image and VM:

```sh
cargo xtask image                 # CI only
cargo xtask vm                    # level 3; CI only (no KVM in agent containers)
cargo xtask update <version>      # an update for a USB drive, for the update scenarios; CI only
cargo xtask installer             # the installation medium, from the built image
cargo xtask release pack          # the files of a release for this processor; the workflow `release` signs them (docs/releasing.md)
cargo xtask sources list|publish  # the sources of what the images hold (docs/sources.md); CI only
cargo xtask self-test             # the drive that tests a machine, from the built image
cargo xtask image --family <name>            # the image of machines with a kernel of their own (ADR 0069); CI only
cargo xtask card <family> <machine>          # the card of one of them, from that image; --self-test for the one that tests it
```

`main` is the unstable line, and only snapshots of it that pass every scenario are published (ADR 0033). CI has four stages:

1. **Every push:** `CI`, the fast checks; for documentation, only those that read it. A PR stays a draft while it is written and reviewed.
2. **Ready for review:** the shell captures of `image` at the smallest, the narrowest and the widest size, unless only documentation or tools change, once the review is done, `CI` is green and the PR is marked ready, and again on each push from then on: put fixes together in one push.
3. **In the merge queue:** the same checks again and the shell captures at every size, on `main` with the PRs ahead and this one. What `CI` has already checked on the same files, to the byte, it does not check again. If the PR changes how the image is built, started, installed, updated or tested, or how the compositor drives real displays (the paths are in `image.yml`), also the image and every scenario.
4. **On main, twice a day:** every scenario, on everything merged since the last run. A failure opens an issue and stops the image from being published. Nothing else joins the queue until the change that caused it is fixed or reverted.

`main` only moves through the queue. Once `Checks` and `Ready to merge` are green on the last commit of a PR, add it:

```sh
gh api -X PUT repos/{owner}/{repo}/pulls/<number>/merge-async -f merge_action=merge_queue -f sha=<last commit>
```

The answer only says that the request was received: `GET` the same address with `/<uuid>` added tells whether the PR is `enqueued`.

The queue tests several PRs at once and merges them in order. One that fails leaves the queue, and those behind it are tested again without it: read the failed run, fix the branch, and add the PR again. Never cancel a run of the queue: its check would stay missing, and the queue would wait for it until its time limit. `Queue` stops those of an entry that leaves the queue or is tested again on another branch.

The queue runs every scenario of a PR that changes the image, so a branch does not run them before it, with two exceptions: a PR that adds or rewrites a scenario, and one that repairs a failed run of `main` outside the paths of `image.yml`. These run `image` by hand on their branch, once, when it has stopped moving. Any other run by hand on a branch takes runners from the queue: the organization has 60 for all its repositories, and GitHub gives them to whoever asked first (ADR 0033). A push that makes a run by hand useless does not stop it: cancel it.

`ARM` runs the tests of `CI` on a 64-bit ARM machine every night on `main`. No merge waits for it: a failed night opens an issue, which a PR of its own repairs. A PR that touches what depends on the processor runs it by hand on its branch, once, when it has stopped moving.

`image-arm64` builds the ARM image and starts it every night, and for each ready PR that changes what is specific to ARM. No merge waits for it: a failed night opens an issue, which a PR of its own repairs. A package added to `image/mkosi.conf` needs a new container of packages, which `arm64-packages` publishes by hand ([0050](docs/adr/0050-an-image-for-64-bit-arm.md#consequences)).

`endurance` plays the last image of `main` for five hours, or 15 times five for the beta, and fails on what grows ([0005](docs/adr/0005-four-level-cloud-validation.md)). It runs by hand only, at most once a week, never for a PR: it holds a runner all along.

`release` prepares a release, or rehearses one with keys thrown away afterwards, which a PR that changes how a release is made does once, when it is ready. After a change to what `image` or `image-arm64` does for a release, start a rehearsal by hand. Only the project owner decides on a release ([docs/releasing.md](docs/releasing.md)) and approves the jobs that sign it: no agent ever approves them, changes the environment `release`, or adds a step, an action or a dependency to these jobs without an ADR ([0107](docs/adr/0107-releases-signed-in-protected-jobs.md)).

The runs of `image` on `main`, and that of `CI` every night, save the compiled dependencies that all the other runs start from, except those of `ARM`. A merge that changes the Rust toolchain, Qt or the packages of the image starts the run that saves the result, which plays no scenario. The cores, the libraries and InputPlumber are saved within minutes of any merge that changes them, by the workflow `Keep`, from what the queue built. The kernel for PCs, two hours of work, is built by the first run that needs it, on the ready PR that changes `image/linux` or the snapshot, and all the others take it from there; two PRs that change these never wait in the queue together ([0045](docs/adr/0045-one-kernel-with-a-tracked-series.md)). Nobody starts a run by hand for that. GitHub can start a scheduled run hours late, or not at all: if `main` has had no run of `image` for a day, start one by hand.

While `main` fails, one PR repairs or reverts, with the label `urgent`, and nobody else pushes or adds a PR to the queue until it is in. Those already there are tested on the broken `main`, so they leave the queue if they need what it broke.

- It passes the same checks as any PR. The project owner can move it to the front of the queue on GitHub's website.
- If one of its jobs waits for a runner, its author cancels the runs of other PRs, and notes which. Never those of the queue, nor those of `main` unless they cannot pass.
- Once it is merged, its author starts `image` by hand on `main`, which closes the issue if it passes. The cancelled runs are run again, and the PRs that left the queue are added again.

## Post-mortem rules

1. An effect test observes the real action (the machine powers off, the game starts), not a request posted to a fake.
2. Test data sets are large enough to make lists scroll.
3. A check blocked by another is recorded as "blocked", never "passed".

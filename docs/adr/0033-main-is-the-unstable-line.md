# 0033: Main is the unstable line, and only tested snapshots of it are published

Status: accepted (2026-12-22), amended (2026-12-24 to 2027-01-02), also by [0060](0060-releases-signed-outside-ci.md) (a release is built under its number)

## Context
Every PR waited for its own image and VM scenarios ([0005](0005-four-level-cloud-validation.md)), on a free plan of 20 concurrent jobs. With 24 PRs open, jobs often waited longer for a runner than they ran.

Of the 28 image runs that failed on 2026-12-21 and 2026-12-22, 7 were of the PR that built the image, 8 of the package archive stalling and 11 of two defects that `main` had too. One was a compilation error that the fast checks of the same commit also found, and one came from a PR that changes the image. None was the first sign of a defect in a PR that leaves the image alone. The shell captures, which need no image, found a broken layout and a sandbox that kept games from starting.

Projects of this kind share one answer. [openSUSE Tumbleweed](https://news.opensuse.org/2016/02/17/tumbleweed-waits-for-workers/) tests a snapshot of its development line with openQA, before it is released. [Google](https://research.google/pubs/what-breaks-google/) runs a selection of tests before a change is submitted and everything it affects on batches of submitted changes. [Rust](https://forge.rust-lang.org/release/rollups.html) tests small PRs together.

## Decision
- **`main` is the unstable line.** A PR merges on its review, its fast checks and, unless it only changes documentation or tools, the shell captures.
- **A PR waits for the image and its first eight scenarios only if it changes how the image is built, started, installed, updated or tested,** or how the compositor drives real displays. `image.yml` lists the paths. A PR based on another one always waits, because its files leave out those of its base.
- **A snapshot of `main` gets every scenario,** one run at a time, over everything merged since the last one. A PR that repairs a failed snapshot first runs every scenario by hand on its branch.
- **Only a snapshot that passes is published,** as a test build. A stable release is one of those builds, promoted under a version number and not built again. There is no long-lived stable branch.
- **While a snapshot fails, only its fix or a revert is merged.** An issue opened by the run says so. The fix goes first, by a rule of [AGENTS.md](../../AGENTS.md) and not by a lighter set of checks.
- **Each time `main` moves, one job compiles every ready PR with it** and reports on the PR. Two PRs that pass alone may not compile together, as on 2026-12-22.

## Consequences
- A defect that only the assembled image shows can be on `main` for one or two runs. It cannot reach a published build.
- A failed snapshot covers several PRs, and the cause has to be found among them.
- Publishing test builds and the console's update channels are still to be built. Until then the tested image is an artifact of its run, kept for seven days.
- Every image is version 0.1.0 today. To be promoted, and to update one another, test builds need a version of their own that increases with each snapshot.

## Alternatives
- **The image for every PR,** as before: the surest, and the queue sets the pace of the work.
- **A long-lived stable branch,** with fixes carried over to it: worth its cost once a published release has to be repaired without taking the rest of `main`.
- **New binaries put into an image already built:** saves about ten minutes, but tests an image that nobody installs, with other verity hashes and other packages.
- **The merge queue of GitHub,** which tests each PR with those merged before it: offered only to the repositories of an organization.
- **Branches up to date before a merge,** as a rule of the repository: every merge would run every check of every other PR again.
- **A separate, faster set of checks for an urgent fix:** a fix that breaks something else costs more than the minutes saved.

## What would change it
Snapshots that fail often because of PRs that did not wait for the image: the paths that make a PR wait are then widened.

## Amended (2026-12-24): the merge queue
On 2026-12-24 one PR gave a Windows game to a scenario that only `main` ran, and another gave every scenario a memory limit. Each passed alone, and together they broke `main`. Compiling each PR with `main` could not see it. On the day before, 63 PRs were merged, 26 of which changed the image: too many for each to wait its turn and then for an hour of scenarios.

The repository now belongs to an organization, so it has [GitHub's merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue):

- **A PR is tested on `main` with those ahead of it,** and that commit is the one `main` moves to. Several are tested at the same time.
- **A PR that changes the image waits for every scenario,** not only the first eight, and only in the queue. Before it, a ready PR gets the fast checks and the shell captures. The paths that decide are the same.
- **The job that compiled every ready PR with `main` is gone,** and so are the fast checks after a merge, which would test the same commit again.
- **Snapshots of `main` stay as they are:** they cover what the other PRs change in the assembled image.

The rule of `main` on GitHub sets the queue, and two of its settings are part of this decision:

- **Every entry must pass, not only the last of a group** (`ALLGREEN`). Each is compared with the one ahead to decide whether it needs the image, so a documentation PR behind a failed image PR would otherwise carry it into `main`.
- **A check has 240 minutes to answer.** The time limits of the jobs in a row add up to 190, and they may wait for a runner. An entry that runs out of time leaves the queue.

Four entries are tested at the same time, for the 20 jobs of the free plan (60 since [2026-12-27](#amended-2026-12-27-sixty-runners)).

A scenario that a PR breaks now shows after it joined the queue, where it delays those behind it, and GitHub does not stop the runs that this makes useless. A PR that is likely to break one therefore runs them by hand first.

## Amended (2026-12-24): the runners go to the queue first
On its first day the queue waited. From 08:51 to 10:46 UTC, 20 jobs ran at a time and up to 45 waited. Of 2,170 minutes of runners, 46 % went to `image` runs by hand, which the queue then repeated, 14 % to `main` after merges, three of them of documentation alone, and 5 % to the queue. GitHub starts jobs in the order they come and has no priority between runs, so the queue comes first only if the others ask for less:

- **A branch does not run the scenarios before the queue,** unless its PR adds or rewrites one, whose first run is the likeliest to fail, or repairs a failed snapshot without changing the image, which the queue would not test. This replaces the last sentence above. A PR that breaks a scenario costs those behind it another run; each PR ran everything twice to avoid it.
- **A run by hand makes ten power cuts,** like the others, and a hundred only when asked: they hold a runner for more than an hour.
- **Snapshots of `main` are taken twice a day** and by hand, no longer at each merge. A defect that only a snapshot shows is found up to half a day later, among more PRs, or later still: GitHub started the first scheduled run seven hours late.
- **`ARM` runs on `main` once a night:** each PR has run it already.
- **What is short shares a job:** the game host is tested in the job of the cores, before them, and one job copies the public repositories to GitLab.

From 07:05 UTC that day, right after the repositories moved to the organization, only five jobs ran at a time, and 20 again from 09:47. GitHub reported no incident. [Another organization](https://github.com/devantler-tech/monorepo/issues/5520) saw the same on 2026-12-20, without finding why.

The same afternoon, PR 318 added packages to build with. Only runs of `main` save the caches, so it and each PR behind it in the queue compiled all the cores and InputPlumber again: 38 minutes to build the image instead of 12. `image` therefore also runs on `main` after a merge that changes what the keys of its caches are made from, about ten a day at the pace of that week, once the run of `main` under way has ended.

From 13:40 to 16:20 that day, all 20 runners were busy, and `ARM` on ready PRs took 12 % of them, once for each push. From then on it ran once for each PR, when it was marked ready.

Before it tests an entry again, the queue deletes the branch of its last test, but GitHub lets the runs of that branch go on. From 22:00 to 10:00 UTC on the night of 24 December, with all 20 runners busy, 14 % of the minutes of the queue went to such runs. The workflow `Queue` now stops them when their branch is deleted, which also cuts short the other tests of an entry that failed. It needs a runner itself, so it waits its turn when all are busy.

From 10:00 to 22:45 UTC on 25 December, `ARM` on ready PRs still took 6 % of the minutes of runners. Of the 56 that ended on their own since 10:00 the day before, one failed, for a defect that the same PR's `CI` found too. `ARM` therefore runs only once a night on `main`, and by hand for a PR that touches what depends on the processor. A defect that only ARM shows is found up to a day later, and a failed night opens an issue.

## Amended (2026-12-27): sixty runners
In the 24 hours before 16:15 UTC on 27 December, the runners of the organization worked 465 of the 480 hours they had. The project then took a plan with 60 jobs at a time. More runners shorten a wait, not a job, and the longest of the queue built the image and then played 15 scenarios for 25 minutes, one after the other. So the work is shared out again:

- **The scenarios of what a player does have a job of their own,** beside the others, once the image is built. The next day they had grown to 39 minutes, on which every merge waited, so those that install and update the console, with the self-test drive, have theirs too: about 26 minutes and 15.
- **A ready PR gets the shell captures at two sizes,** the narrowest and the widest, and the queue takes all four. They took 80 of the 465 hours. Of their 44 runs on PRs, one failed at the widest size alone and one at all four. A layout that breaks only on a handheld or on a television now shows in the queue.
- **After a merge that changes the keys of its caches, `main` builds the image and plays nothing:** the queue has just tested the same commit. These runs took 28 hours. `CI` runs then too, to save the cores, which someone had to start by hand. The packages that the VM jobs install change with the snapshot of Arch alone, and wait for the next run that plays.

Tests of the shell that start only when what they read changes were left out: of the last 95 merged PRs, they would have spared 9, and a list of what they read can miss something.

## Amended (2026-12-28): the queue hands over what it compiled
From 18:00 UTC on 26 December to 08:15 on the 28th, the queue built the image 42 times. When `main` had the compiled cores and InputPlumber, this took 10 to 17 minutes. 29 times every core was compiled again, which took 34 to 79. In 19 of these, the change that asked for it was already on `main`: it saved the result of its own build one to four hours after that merge, once a runner and the run before it let it.

The queue has already compiled the same files on the same commit. A cache that it saves is only found on the branch of its run, so it now leaves them as an artifact, 41 MB for the image, and the workflow `Keep` saves them on `main` within minutes of the merge. `CI` no longer runs on `main` after a change of a core or a library, nor `image` after a change of a core.

Entries that the queue tests while such a change is still ahead of them compile the cores as before.

## Amended (2026-12-29): room for the caches
At 04:42 UTC on 29 December every job found its packages in the caches of `main`, and at 05:41 none did. In between, a merge that changed the packages of the image had `main` save 3.9 GB of new caches beside those they replaced. The repository has 10 GB for all of them, and GitHub dropped what had been used longest ago, by a few seconds: the packages of the other jobs. The mirror of the runners was slow that morning, so that one job took 20 minutes to download them, and its limit stopped it.

The workflow `Caches` now deletes, after each run of `CI`, `image` or `Keep` on `main`, those that a newer one replaces. A branch that still asks for one of those takes the newest where it can. One on an older snapshot of Arch or another toolchain starts without, as it does once GitHub has dropped its own.

That was not enough. The caches in use take about 10.4 GB by themselves, and the newer ones are saved before the older are deleted: at 12:53 UTC the same day, a run of `CI` on `main` had added 2.7 GB of compiled dependencies, and four minutes later the packages and the built cores were gone again. Meanwhile the usual mirror served some jobs their 117 MB in five seconds and others, at the same minute, in fifteen minutes, so that captures of the shell met their limit. Therefore:

- **A slow mirror costs a job a minute or two:** a download that lasts 90 seconds is stopped, and resumed from the next mirror of the runner.
- **The nightly run on ARM saves neither its packages nor Qt,** 0.7 GB that no merge uses, and that were gone before the next night.

The others still pass 10 GB for some minutes when all the compiled dependencies change on one day, and GitHub then drops some of them. A job that misses the built cores compiles them, as before.

## Amended (2027-01-02): a check that passed is not run again on the same files
From 31 December to the morning of 2 January, `CI` took 191 hours of runners on pull requests and 81 in the queue. The navigation and the texts of the shell took 61 % of this, and set its length: 24 to 31 minutes. 13 of the 30 entries of the queue that had their code checked held, to the byte, the files that the pull request had just been checked with, and in 19 nothing that these tests of the shell read had changed since they last passed.

A check that passes now leaves a record, an artifact named after the digest of all that it reads, and a pull request or an entry of the queue that finds this record does not run it again. What reaches `main` has still passed every check as it is. There are two records:

- **All of `CI`,** for the whole repository but its documentation.
- **The long tests of the shell,** for the crates that the shell is built from, read from the manifests, and a list of other files in `tests.yml`. On 27 December such tests were left out because a list can miss something. So they now run without the files that the record leaves out: one that is missing from the list fails them.

A record is kept for seven days, for the runners change too. The runs of `main`, every night, and those by hand check everything again. A record left by a fork counts for nothing.

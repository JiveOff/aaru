# Contributing to Aaru

For anything larger than a fix, open an issue first, so that we agree before you write it. What
Aaru refuses to do, such as touching the game or sending data away, is in
[CLAUDE.md](CLAUDE.md): it binds people as much as agents. Everything in the repository is in
English, except the French texts of the game and the application.

[docs/build.md](docs/build.md) explains how to build, and [docs/HANDOFF.md](docs/HANDOFF.md)
where things are. Never commit a recording from `captures/`: it holds account data.

## Git

`main` only changes through pull requests, and its history is never rewritten.

**Branch.** Start from an up-to-date `main`, with a short name that says what changes:
`fix/cooldown-order`, `feat/burst-cooldown`, `docs/git-rules`. One subject for each pull request.

**Commits.** The subject is a short English sentence in the imperative, without a prefix or a
final period: `Keep the order of a skill's reset and next use`. The body says why, when it is
not obvious. Signed commits are welcome, not required.

**Staying up to date.** Rebase, never merge `main` into a branch:

```
git fetch origin
git rebase origin/main
git push --force-with-lease
```

From a fork, `origin` is your copy: fetch and rebase on the remote that points to this
repository. Only rebase for a conflict, or for something in `main` that you need, not each time
`main` moves. During a review, add commits rather than rewriting those already read, and
rebase at the end if needed.

**Rewriting.** Only your own branch, and only with `--force-with-lease`. Maintainers and agents
do not rewrite or push to the branch of a fork: they ask its author to rebase.

**Checks.** The CI must pass. The fastest to run before pushing:

```
cargo fmt --all --check
cargo test -p aaru-core --locked
```

## How a pull request is merged

- **Squash**, most of the time: it becomes one commit in `main`, named after its title. The
  commits of the branch need no cleaning.
- **Merge commit**, when each commit stands on its own and is worth keeping. They stay as they
  are, with their signatures. Say so in the pull request if that is what you want. The branch
  must not hold merges of `main`.
- Never GitHub's "Rebase and merge": it
  [drops the signatures](https://docs.github.com/en/authentication/managing-commit-signature-verification/about-commit-signature-verification).

`git log --first-parent main` then shows one line for each pull request.

## Version numbers

They say what an update changes for the people who use Aaru, not for its code:

- **Patch** (0.2.0 to 0.2.1): fixes and small additions.
- **Minor** (0.1.7 to 0.2.0): a big feature, or a change that matters for their data or their
  tools, such as moving the data folders, or breaking the format of fight files or the local API.
- **1.0**: once the fight format and the local API are stable enough to promise not to break them.

The maintainer chooses the number when releasing: leave it alone in a pull request, and say
there if your change breaks one of these.

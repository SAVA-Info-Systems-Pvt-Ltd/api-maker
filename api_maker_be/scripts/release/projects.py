#!/usr/bin/env python3
"""Keeps the repository of this engine at one release number : scripts/release/release.sh asks for the number, then

    python3 scripts/release/projects.py check  <version>   the repository can take the release (nothing changes yet)
    python3 scripts/release/projects.py bump   <version>   the files which name the version of the release say <version>
    python3 scripts/release/projects.py commit <version>   every change committed on master, and master pushed to origin
    python3 scripts/release/projects.py branch <version>   the branch <version> at the commit of the release, pushed to
                                                           origin with master
    python3 scripts/release/projects.py bump-copy <version> <folder>
                                                           the crates of <folder>, a copy of this engine, say
                                                           <version> (its Cargo.toml and Cargo.lock), nothing else

The repository is the git repository which holds this engine : the engine alone, or a folder above it which holds the
engine and its admin panel (api_maker_be/ and api_maker_fe/ of one repository). The release commits every change of the
whole repository, and its branch <version> holds both.

The main line is master (main where there is no master) : the release is committed there and pushed to origin at once,
and it stays the branch checked out. `commit` keeps the commit of the release (COMMITS) : the branch <version> is made
there, even when master moved on while the release built. A repository without origin gets its branch, and nothing is
pushed. `commit` may run again after a push failed : nothing is left to commit, master is pushed again. `branch` may run
again after a push failed : a branch already at the commit of the release is pushed again.

A number built before but never published to npm (no package of v4 on npm has it : NPM_PACKAGES) is built again :
`check` takes its old branch <version> (here or on origin), and `branch` removes it from origin (with
--force-with-lease : the old commit alone) and from here, then makes the branch again at the commit of the new release
and pushes it. Once npm has the number, its branch stays and the release is refused.
"""

import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# The engine : the folder of Cargo.toml (the repository itself, or a folder of it).
ROOT = os.path.dirname(os.path.dirname(HERE))
COMMITS = os.path.join(ROOT, "target", "am-release", "release-commits.json")
VERSION = re.compile(r"^(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z]+(\.[0-9A-Za-z]+)*)?$")
# Every npm package a release publishes (release.sh, publish-to-npm.sh) : the main one, the platforms, the sandboxes.
NPM_PACKAGES = ["@sava-info-systems/api-maker"] + [
    f"@sava-info-systems/api-maker-{platform}"
    for platform in ("linux-x64", "linux-arm64", "darwin-arm64", "darwin-x64", "win32-x64", "sandbox-linux-x64",
                     "sandbox-linux-arm64")
]
_PUBLISHED = {}


class Refused(Exception):
    pass


def git(repository, *arguments, check=True):
    done = subprocess.run(["git", "-C", repository, *arguments], capture_output=True, text=True)
    if check and done.returncode != 0:
        raise Refused(f"{os.path.basename(repository)} : git {' '.join(arguments)} : {done.stderr.strip() or done.stdout.strip()}")
    return done


def repository_of(folder):
    """The root of the git repository which holds `folder` and tracks it (its Cargo.toml) : the folder itself, or a
    folder above it. None when there is none : no repository, or one which does not track the engine (a repository of
    a folder far above it, which the release must never commit)."""
    top = git(folder, "rev-parse", "--show-toplevel", check=False)
    if top.returncode != 0 or not top.stdout.strip():
        return None
    if git(folder, "ls-files", "--error-unmatch", "--", "Cargo.toml", check=False).returncode != 0:
        return None
    return os.path.realpath(top.stdout.strip())


def engine_repository():
    """(name, root) of the repository of this engine ; refused when there is none."""
    found = repository_of(ROOT)
    if found is None:
        raise Refused(f"{os.path.basename(ROOT)} : {ROOT} is in no git repository which tracks it")
    return os.path.basename(found), found


def main_branch(repository):
    for branch in ("master", "main"):
        if git(repository, "show-ref", "--verify", "--quiet", f"refs/heads/{branch}", check=False).returncode == 0:
            return branch
    return None


def has_origin(repository):
    return "origin" in git(repository, "remote").stdout.split()


def current_branch(repository):
    return git(repository, "rev-parse", "--abbrev-ref", "HEAD").stdout.strip()


def uncommitted(repository):
    return [line for line in git(repository, "status", "--porcelain").stdout.splitlines() if line]


def version_now():
    with open(os.path.join(ROOT, "Cargo.toml")) as file:
        section = workspace_package(file.read())
    found = re.search(r'^version\s*=\s*"([^"]*)"', section[1], re.M)
    if not found:
        raise Refused("Cargo.toml : no version in [workspace.package]")
    return found.group(1)


def workspace_package(text):
    """Cargo.toml as (before, [workspace.package] up to the next section, after)."""
    start = text.find("\n[workspace.package]\n")
    if start < 0:
        raise Refused("Cargo.toml : no [workspace.package]")
    start += 1
    end = text.find("\n[", start + 1)
    end = len(text) if end < 0 else end + 1
    return text[:start], text[start:end], text[end:]


def check_version(version):
    found = VERSION.match(version)
    if not found:
        raise Refused(f"'{version}' is no release number : 4.0.1, or a prerelease like 4.1.0-beta.1")
    now = version_now()
    before = VERSION.match(now)
    if before and tuple(map(int, found.groups()[:3])) < tuple(map(int, before.groups()[:3])):
        raise Refused(f"{version} is older than the version now, {now}")


# ---- check
def check(version):
    check_version(version)
    try:
        problems = check_project(ROOT, version)
    except Refused as refused:
        problems = [str(refused)]
    problems += check_clients(ROOT)
    if problems:
        raise Refused("the repository can not take the release :\n" + "\n".join(f"    {problem}" for problem in problems))


# ---- the clients (clients/ : scripts/release/clients.sh packs them with the release)
def names_of(root):
    """clients/names.py of `root` : the names of the clients, and their version."""
    return os.path.join(root, "clients", "names.py")


def check_clients(root):
    """The clients say the names of clients/names.json, all at one version : the release packs them as they are."""
    names = names_of(root)
    if not os.path.isfile(names):
        return []
    done = subprocess.run([sys.executable, names, "check"], capture_output=True, text=True)
    if done.returncode != 0:
        said = " ; ".join(line.strip() for line in (done.stderr or done.stdout).splitlines() if line.strip())
        return [f"clients : {said}"]
    print(f"  {'clients':<30} the names of clients/names.json, at one version")
    return []


def clients_at(root, version):
    """Every client of `root` at the release (clients/names.py version) : the files it wrote, relative to `root`."""
    names = names_of(root)
    if not os.path.isfile(names):
        return []
    done = subprocess.run([sys.executable, names, "version", version], capture_output=True, text=True)
    if done.returncode != 0:
        raise Refused(f"clients : {(done.stderr or done.stdout).strip()}")
    return [line.split()[1] for line in done.stdout.splitlines() if line.strip().startswith("wrote ")]


def check_project(engine, version):
    """What keeps the repository of `engine` (the folder of its Cargo.toml) from taking the release."""
    if not os.path.isdir(engine):
        return [f"{os.path.basename(engine)} : no folder {engine}"]
    repository = repository_of(engine)
    if repository is None:
        return [f"{os.path.basename(engine)} : {engine} is in no git repository which tracks it"]
    name = os.path.basename(repository)
    problems = []
    main = main_branch(repository)
    if not main:
        return [f"{name} : no branch master (nor main)"]
    branch = current_branch(repository)
    changes = uncommitted(repository)
    if branch != main and changes:
        problems.append(f"{name} : on {branch}, with uncommitted changes : commit them there or check out {main} first")
    for state in ("MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply"):
        if os.path.exists(git(repository, "rev-parse", "--git-path", state).stdout.strip()):
            problems.append(f"{name} : a merge, rebase or cherry-pick is in progress ({state})")
    for key in ("user.name", "user.email"):
        if not git(repository, "config", key, check=False).stdout.strip():
            problems.append(f"{name} : git config {key} is not set : the commit needs it")
    # Where the branch of the number is already (a release of it built before) : made again at the end of this release
    # when npm has no package of that number, refused when it has one.
    exists = []
    if git(repository, "show-ref", "--verify", "--quiet", f"refs/heads/{version}", check=False).returncode == 0:
        exists.append("here")
    remote = "no origin : its branch stays here"
    if has_origin(repository):
        listed = git(repository, "ls-remote", "--heads", "origin", main, version, check=False)
        if listed.returncode != 0:
            problems.append(f"{name} : origin does not answer : {listed.stderr.strip()}")
        else:
            heads = dict(reversed(line.split("\t", 1)) for line in listed.stdout.splitlines() if "\t" in line)
            if f"refs/heads/{version}" in heads:
                exists.append("on origin")
            there = heads.get(f"refs/heads/{main}")
            # The master of origin must be in the local one, else its push is refused at the end of the release.
            if there and (
                git(repository, "cat-file", "-e", f"{there}^{{commit}}", check=False).returncode != 0
                or git(repository, "merge-base", "--is-ancestor", there, main, check=False).returncode != 0
            ):
                problems.append(f"{name} : origin/{main} has commits the local {main} has not : pull first")
            remote = "origin answers"
    if exists:
        try:
            on_npm = published(version)
        except Refused as refused:
            problems.append(f"{name} : the branch {version} exists already ({', '.join(exists)}), and {refused}")
        else:
            if on_npm:
                problems.append(f"{name} : the branch {version} exists already ({', '.join(exists)}), and npm has "
                                f"{version} ({', '.join(on_npm)}) : a published release is never built again")
            else:
                remote += f", the old branch {version} ({', '.join(exists)}) is made again at the end (npm has no {version})"
    where = main if branch == main else f"{branch} ({main} is checked out for the commit)"
    print(f"  {name:<30} {where}, {len(changes)} uncommitted change(s), {remote}")
    return problems


# ---- npm : whether a release number is published already
def published(version):
    """The npm packages which have `version` (published, or published then removed : npm never takes that
    number again). Refused when npm does not answer : whether it is published is then not known. Asked once."""
    if version not in _PUBLISHED:
        found = []
        for package in NPM_PACKAGES:
            done = subprocess.run(["npm", "view", package, "time", "--json"], capture_output=True, text=True)
            if done.returncode != 0:
                # A package npm never had (darwin-x64, …) has no version at all.
                if "E404" in done.stdout or "E404" in done.stderr:
                    continue
                said = (done.stderr.strip() or done.stdout.strip()).splitlines()
                raise Refused(f"npm view {package} failed ({said[-1] if said else done.returncode}) : whether {version} "
                              f"is published is not known")
            try:
                times = json.loads(done.stdout or "{}")
            except ValueError:
                raise Refused(f"npm view {package} : no JSON : whether {version} is published is not known")
            if isinstance(times, dict) and version in times:
                found.append(package)
        _PUBLISHED[version] = found
    return _PUBLISHED[version]


# ---- bump
def bump(version):
    check_version(version)
    old = version_now()
    changed = []

    def write(relative, text, before):
        path = os.path.join(ROOT, relative)
        if text != before:
            with open(path, "w") as file:
                file.write(text)
            changed.append(relative)

    for relative, (text, before) in crates_at(ROOT, version).items():
        write(relative, text, before)

    # The npm packages of the repository : their own version, and the two of it in their package-lock.json.
    for folder in ("local-client", "tools"):
        for file, places in (("package.json", 1), ("package-lock.json", 2)):
            relative = f"{folder}/{file}"
            before = read(relative)
            text = re.sub(r'("version"\s*:\s*)"[^"]*"', rf'\g<1>"{version}"', before, count=places)
            data = json.loads(text)
            ok = data.get("version") == version
            if places == 2:
                ok = ok and data.get("packages", {}).get("", {}).get("version") == version
            if not ok:
                raise Refused(f"{relative} : its version is not where it was (the first \"version\" of the file)")
            write(relative, text, before)

    # The clients : every one at the release, and the engine the JavaScript client asks for (^<version>).
    changed += clients_at(ROOT, version)

    # The version the pages of Docker take as an example (a release, not a prerelease).
    for relative, (text, before) in examples(version).items():
        write(relative, text, before)

    if changed:
        print(f"  {old} to {version} : " + ", ".join(changed))
    else:
        print(f"  every file says {version} already")


def examples(version):
    """Where the Docker files of this repository name a release as an example : the tag to stay on one version, and
    the tags of the Docker image (the newest fix of a minor version, a prerelease). They name the newest release :
    {relative path : (the text with `version`, the text now)}. A prerelease changes none of them. An example no longer
    found (the text was reworded) is said, and left : the release goes on."""
    found = VERSION.match(version)
    if not found or found.group(4):
        return {}
    major, minor = int(found.group(1)), int(found.group(2))
    line, beta, release = f"{major}.{minor}", f"{major}.{minor + 1}.0-beta.1", version
    three = r"\d+\.\d+\.\d+"
    image = (rf"(savainfosystems/api-maker:){three}(?![-.\w])", rf"\g<1>{release}")
    compose = (rf"name one, {three}, to", f"name one, {release}, to")
    rules = {
        "scripts/release/docker/README.md": [
            image,
            (rf"^\| `{three}` \| one release, never moved \|", f"| `{release}` | one release, never moved |"),
            (r"^\| `\d+\.\d+` \| the newest fix of \d+\.\d+ \|", f"| `{line}` | the newest fix of {line} |"),
            (rf"^\| `{three}-beta\.1`, `beta` \|", f"| `{beta}`, `beta` |"),
        ],
        "scripts/release/docker/docker-compose.yml": [compose],
    }
    texts = {}
    for relative, replacements in rules.items():
        try:
            before = read(relative)
        except Refused as refused:
            print(f"  ⚠️  {refused} : its example of a version stays", file=sys.stderr)
            continue
        text = before
        for pattern, replacement in replacements:
            text, count = re.subn(pattern, replacement, text, flags=re.M)
            if count == 0:
                print(f"  ⚠️  {relative} : no example of a version like /{pattern}/ any more : left as it is",
                      file=sys.stderr)
        texts[relative] = (text, before)
    return texts


def crates_at(be, version):
    """The version of every crate of the workspace in `be` (version.workspace = true), and of their entries in its
    Cargo.lock : {"Cargo.toml" and "Cargo.lock" : (the text with the version, the text now)}."""
    texts = {}
    relative = "Cargo.toml"
    before = read(relative, be)
    head, section, tail = workspace_package(before)
    section, count = re.subn(r'^(version\s*=\s*)"[^"]*"', rf'\g<1>"{version}"', section, count=1, flags=re.M)
    if count != 1:
        raise Refused(f"{relative} : no version in [workspace.package]")
    texts["Cargo.toml"] = (head + section + tail, before)

    members = set()
    crates = os.path.join(be, "crates")
    for crate in sorted(os.listdir(crates)):
        manifest = os.path.join(crates, crate, "Cargo.toml")
        if os.path.isfile(manifest):
            with open(manifest) as file:
                text = file.read()
            name = re.search(r'^name\s*=\s*"([^"]+)"', text, re.M)
            if name and re.search(r"^version\.workspace\s*=\s*true", text, re.M):
                members.add(name.group(1))
    relative = "Cargo.lock"
    before = read(relative, be)
    blocks = before.split("\n[[package]]\n")
    seen = set()
    for at, block in enumerate(blocks[1:], 1):
        name = re.search(r'^name = "([^"]+)"', block, re.M)
        # A crate of the workspace has no source : the ones of crates.io and git have one.
        if name and name.group(1) in members and not re.search(r"^source = ", block, re.M):
            blocks[at] = re.sub(r'^version = "[^"]*"', f'version = "{version}"', block, count=1, flags=re.M)
            seen.add(name.group(1))
    if seen != members:
        raise Refused(f"{relative} : no entry for {', '.join(sorted(members - seen))} (cargo generate-lockfile first)")
    texts["Cargo.lock"] = ("\n[[package]]\n".join(blocks), before)
    return texts


def read(relative, be=None):
    """A file of this repository (of `be`, a copy of it, when given)."""
    path = os.path.join(ROOT if be is None else be, relative)
    if not os.path.isfile(path):
        raise Refused(f"no {relative} : the release number is written there")
    with open(path) as file:
        return file.read()


# ---- bump-copy
def bump_copy(version, folder):
    check_version(version)
    folder = os.path.abspath(folder)
    if folder == os.path.abspath(ROOT):
        raise Refused(f"{folder} is the working tree, not a copy of it : the release number is written there by bump")
    changed = []
    for relative, (text, before) in crates_at(folder, version).items():
        if text != before:
            with open(os.path.join(folder, relative), "w") as file:
                file.write(text)
            changed.append(relative)
    print(f"the copy of the sources builds {version} : " + (", ".join(changed) if changed else "it said so already"))


# ---- commit
def commit(version):
    check_version(version)
    commits = {}
    failed = []
    for name, repository in [engine_repository()]:
        main = main_branch(repository)
        if current_branch(repository) != main:
            if uncommitted(repository):
                raise Refused(f"{name} : not on {main}, with uncommitted changes")
            git(repository, "switch", main)
        git(repository, "add", "-A")
        if git(repository, "diff", "--cached", "--quiet", check=False).returncode == 1:
            git(repository, "commit", "-q", "-m", f"Release {version}",
                "-m", f"Every change of the working tree when scripts/release/release.sh built {version}.")
            said = "committed"
        else:
            said = "nothing to commit"
        commits[name] = git(repository, "rev-parse", "HEAD").stdout.strip()
        # The release is run again to push it when the push fails.
        if has_origin(repository):
            pushed = git(repository, "push", "-q", "origin", f"refs/heads/{main}:refs/heads/{main}", check=False)
            if pushed.returncode == 0:
                said += f", pushed to origin/{main}"
            else:
                said += ", NOT pushed"
                failed.append(f"{name} : git push origin {main} : {pushed.stderr.strip() or pushed.stdout.strip()}")
        else:
            said += ", no origin : not pushed"
        print(f"  {name:<30} {main} {commits[name][:9]} : {said}")
    os.makedirs(os.path.dirname(COMMITS), exist_ok=True)
    with open(COMMITS, "w") as file:
        json.dump({"version": version, "commits": commits}, file, indent=4)
        file.write("\n")
    if failed:
        raise Refused("the repository is not pushed to origin :\n" + "\n".join(f"    {line}" for line in failed))


# ---- branch
def branch(version):
    check_version(version)
    try:
        with open(COMMITS) as file:
            kept = json.load(file)
    except (OSError, ValueError):
        kept = {}
    if kept.get("version") != version:
        raise Refused(f"{COMMITS} keeps no commits of {version} : `commit {version}` first")
    failed = []
    for name, repository in [engine_repository()]:
        try:
            main = main_branch(repository)
            # A commit kept before the repository held the admin panel too : under the name of the engine.
            at = kept["commits"].get(name) or kept["commits"][os.path.basename(ROOT)]
            there = git(repository, "rev-parse", "--verify", "--quiet", f"refs/heads/{version}", check=False).stdout.strip()
            origin = has_origin(repository)
            on_origin = ""
            if origin:
                on_origin = git(repository, "ls-remote", "--heads", "origin", f"refs/heads/{version}").stdout.split("\t", 1)[0].strip()
            # The branch of a release of this number built before, at another commit : removed (on origin, then here)
            # and made again at this one, only when npm has no package of the number.
            removed = []
            if (there and there != at) or (on_origin and on_origin != at):
                on_npm = published(version)
                if on_npm:
                    raise Refused(f"{name} : the branch {version} is at {(there or on_origin)[:9]}, not at the commit of the "
                                  f"release {at[:9]}, and npm has {version} ({', '.join(on_npm)}) : it stays")
            if current_branch(repository) != main and not uncommitted(repository):
                git(repository, "switch", main)
            if on_origin and on_origin != at:
                # Only the old branch seen just now : one pushed to since is not removed.
                git(repository, "push", "-q", f"--force-with-lease=refs/heads/{version}:{on_origin}", "origin",
                    f":refs/heads/{version}")
                removed.append(f"{on_origin[:9]} on origin")
            if there and there != at:
                git(repository, "branch", "-D", version)
                removed.append(f"{there[:9]} here")
                there = ""
            if not there:
                git(repository, "branch", version, at)
            if origin:
                git(repository, "push", "-q", "origin", f"refs/heads/{main}:refs/heads/{main}",
                    f"refs/heads/{version}:refs/heads/{version}")
                said = f"pushed with {main}"
                if removed:
                    said += f" (the old branch removed : {', '.join(removed)})"
            else:
                said = "no origin : not pushed"
            print(f"  {name:<30} {version} at {at[:9]}, {said}, {current_branch(repository)} checked out")
        except (Refused, KeyError) as problem:
            failed.append(str(problem) if isinstance(problem, Refused) else f"{name} : no commit kept for it")
    if failed:
        raise Refused("the repository has not its branch on origin :\n" + "\n".join(f"    {line}" for line in failed))


def main():
    # A line of each project as soon as it is known, before the problems (stderr) : release.sh pipes nothing.
    sys.stdout.reconfigure(line_buffering=True)
    actions = {"check": check, "bump": bump, "commit": commit, "branch": branch, "bump-copy": bump_copy}
    if len(sys.argv) < 3 or sys.argv[1] not in actions or len(sys.argv) != (4 if sys.argv[1] == "bump-copy" else 3):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    try:
        actions[sys.argv[1]](*sys.argv[2:])
    except Refused as refused:
        print(f"✖  {refused}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

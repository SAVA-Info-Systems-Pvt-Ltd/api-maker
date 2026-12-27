#!/usr/bin/env python3
"""The names of the clients, kept in one file : clients/names.json.

Each client is published under one name, in the registry of its language : the npm registry, PyPI, Go modules,
crates.io, NuGet, Maven Central and Packagist. names.json holds that name once ; this script writes it into every file
of every client which says it :

    python3 clients/names.py                    writes the names : the manifests, the names in the code (src/names.js,
                                                _names.py, names.go, names.rs, Names.cs, Names.kt, Names.php) and the
                                                first lines of each README
    python3 clients/names.py check              writes nothing : says each file which is not in step, and clients which
                                                are not at one version (exit 1 then)
    python3 clients/names.py version <n>        every client at the release <n> : its manifests, and the engine the
                                                JavaScript client asks for (^<n>) ; scripts/release/projects.py bump
    python3 clients/names.py show               the package of each language, and the command which installs it
    python3 clients/names.py get <what>         one name, for scripts : name, engine, version, phpRepository, goRepository,
                                                or a language (javascript, python, go, rust, csharp, kotlin, php)

What an app writes does not follow the name of the package : the module of Python and the crate of Rust
(api_maker_client), the namespace of C# and PHP (ApiMaker), the package of Kotlin and Java (dev.apimaker) and of Go
(apimaker). In JavaScript the import is the name of the package.

The names are free to change until the clients are published. A name changed here is also said elsewhere in the
repository (the docs of a skill, a sample, notes) : once written, the script lists the files which still say the old one.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Callable, Optional

HERE = Path(__file__).resolve().parent
LANGUAGES = ("javascript", "python", "go", "rust", "csharp", "kotlin", "php")
TITLES = {
    "javascript": "JavaScript and TypeScript",
    "python": "Python",
    "go": "Go",
    "rust": "Rust",
    "csharp": "C# and .NET",
    "kotlin": "Kotlin and Java",
    "php": "PHP",
}
REGISTRIES = {
    "javascript": "npm",
    "python": "PyPI",
    "go": "Go modules",
    "rust": "crates.io",
    "csharp": "NuGet",
    "kotlin": "Maven Central",
    "php": "Packagist",
}
# What the registries take as a name (their own rules, a little stricter where they differ).
RULES = {
    "javascript": r"@[a-z0-9][a-z0-9._~-]*/[a-z0-9][a-z0-9._~-]*",
    "python": r"[A-Za-z0-9]([A-Za-z0-9._-]*[A-Za-z0-9])?",
    "go": r"[a-z0-9.-]+\.[a-z]+(/[A-Za-z0-9._~-]+)+",
    "rust": r"[A-Za-z][A-Za-z0-9_-]{0,63}",
    "csharp": r"[A-Za-z0-9_]+([.-][A-Za-z0-9_]+)*",
    "kotlin": r"[A-Za-z0-9_.-]+:[A-Za-z0-9_.-]+",
    "php": r"[a-z0-9]([_.-]?[a-z0-9]+)*/[a-z0-9](([_.]|-{1,2})?[a-z0-9]+)*",
    "engine": r"(@[a-z0-9][a-z0-9._~-]*/)?[a-z0-9][a-z0-9._~-]*",
}
WRITTEN_BY = "Written by clients/names.py from clients/names.json : change the names there, then run `python3 clients/names.py`."


class NamesError(Exception):
    pass


class Names:
    """The names of names.json, one per language. `version` is the version of the clients : a Go module of a major
    version from 2 on ends with it (`…/v4`), as Go modules want it."""

    def __init__(self, config: dict, version: Optional[str] = None):
        try:
            self.name: str = config["name"]
            self.engine: str = config["engine"]
            scope, module, group, vendor = config["npmScope"], config["goModule"], config["mavenGroup"], config["composerVendor"]
            php_repository: str = config["phpRepository"]
        except KeyError as missing:
            raise NamesError(f"clients/names.json has no {missing}") from None
        packages = {
            "javascript": f"{scope}/{self.name}",
            "python": self.name,
            "go": f"{module}/{self.name}",
            "rust": self.name,
            "csharp": self.name,
            "kotlin": f"{group}:{self.name}",
            "php": f"{vendor}/{self.name}",
        }
        for language, package in (config.get("packages") or {}).items():
            if language not in packages:
                raise NamesError(f"clients/names.json : `packages` names {language}, which is no language of the clients ({', '.join(LANGUAGES)})")
            packages[language] = package
        major = int(version.split(".", 1)[0]) if version and version.split(".", 1)[0].isdigit() else 0
        if major >= 2 and not re.search(r"/v\d+$", packages["go"]):
            packages["go"] = f"{packages['go']}/v{major}"
        self.packages = packages
        self.php_repository = php_repository.replace("{name}", self.name)
        for what, value in [*packages.items(), ("engine", self.engine)]:
            if not re.fullmatch(RULES[what], value):
                raise NamesError(f"clients/names.json : `{value}` is no name {REGISTRIES.get(what, 'npm')} takes ({what})")

    @classmethod
    def read(cls, path: Path = HERE / "names.json", version: Optional[str] = None) -> "Names":
        """The names of a names.json, at the version of the clients next to it (or the one given)."""
        if version is None:
            version = client_version(path.parent)
        return cls(json.loads(path.read_text(encoding="utf-8")), version)

    def __getitem__(self, language: str) -> str:
        return self.packages[language]

    @property
    def go_repository(self) -> str:
        """The repository of the Go module : its path, without the major version Go modules add (`/v4`)."""
        return "https://" + re.sub(r"/v\d+$", "", self.packages["go"]) + ".git"

    @property
    def maven_group(self) -> str:
        return self.packages["kotlin"].split(":", 1)[0]

    @property
    def maven_artifact(self) -> str:
        return self.packages["kotlin"].split(":", 1)[1]

    def install(self, language: str, version: str) -> str:
        """The command which installs the client of a language."""
        package = self.packages[language]
        return {
            "javascript": f"npm install {package}",
            "python": f"pip install {package}",
            "go": f"go get {package}",
            "rust": f"cargo add {package}",
            "csharp": f"dotnet add package {package}",
            "kotlin": f'implementation("{package}:{version}")',
            "php": f"composer require {package}",
        }[language]


# --------------------------------------------------------------------------------------------------------- the edits


def one(pattern: str, text: str, value: str, where: str, flags: int = re.M) -> str:
    """The text with the first group of the one match of `pattern` set to `value`."""
    found = list(re.finditer(pattern, text, flags))
    if len(found) != 1:
        raise NamesError(f"{where} : the line of the name is not as names.py knows it ({len(found)} matches of {pattern!r})")
    match = found[0]
    return text[: match.start(1)] + value + text[match.end(1) :]


def current(pattern: str, text: str, flags: int = re.M) -> Optional[str]:
    match = re.search(pattern, text, flags)
    return match.group(1) if match else None


def block(text: str, part: str, body: str, where: str) -> str:
    """The text with what is between `<!-- names:<part> -->` and `<!-- /names:<part> -->` set to `body`."""
    start, end = f"<!-- names:{part} -->", f"<!-- /names:{part} -->"
    if text.count(start) != 1 or text.count(end) != 1 or text.index(start) > text.index(end):
        raise NamesError(f"{where} : one `{start}` … `{end}` is needed")
    before, rest = text.split(start, 1)
    _, after = rest.split(end, 1)
    return f"{before}{start}\n{body.strip()}\n{end}{after}"


# The section of a TOML file a line belongs to : `name = …` of [package] or [project], not of another table.
def toml_table(table: str) -> str:
    return rf"^\[{re.escape(table)}\][^\[]*?^name\s*=\s*\"([^\"]*)\""


class Target:
    """A file of a client which says a name : how it reads with the names of names.json."""

    def __init__(self, path: str, render: Callable[[str, Names], str], generated: bool = False):
        self.path = path
        self.render = render
        self.generated = generated

    def file(self) -> Path:
        return HERE / self.path


def client_version(folder: Path = HERE) -> str:
    """The version of the clients of `folder` (every manifest says the same one : `check`) : the one of the Kotlin
    library."""
    file = folder / "kotlin/build.gradle.kts"
    text = file.read_text(encoding="utf-8") if file.exists() else ""
    return current(r'^version\s*=\s*"([^"]+)"', text) or "<version>"


def js_package(text: str, names: Names) -> str:
    text = one(r'^    "name":\s*"([^"]*)"', text, names["javascript"], "js/package.json")
    return one(r'"optionalDependencies":\s*\{\s*"([^"]*)"', text, names.engine, "js/package.json", re.S)


def js_lock(text: str, names: Names) -> str:
    """package-lock.json : its own names and the engine it depends on. When the engine is another package, the entries of
    the old one go : `npm install` locks the new one."""
    lock = json.loads(text)
    lock["name"] = names["javascript"]
    root = lock.get("packages", {}).get("", {})
    root["name"] = names["javascript"]
    optional = root.get("optionalDependencies") or {}
    old = [key for key in optional if key != names.engine]
    if old:
        root["optionalDependencies"] = {names.engine if key in old else key: spec for key, spec in optional.items()}
        packages = lock.get("packages", {})
        for engine in old:
            entry = packages.pop(f"node_modules/{engine}", None) or {}
            for platform in entry.get("optionalDependencies") or {}:
                packages.pop(f"node_modules/{platform}", None)
    indent = len(re.match(r"\{\s*\n( *)", text).group(1)) if re.match(r"\{\s*\n( *)", text) else 2
    return json.dumps(lock, indent=indent, ensure_ascii=False) + "\n"


def js_names(_: str, names: Names) -> str:
    return (
        f"// {WRITTEN_BY}\n"
        "\n"
        "/** The npm package of this client. */\n"
        f"export const CLIENT_PACKAGE = '{names['javascript']}'\n"
        "\n"
        "/** The npm package of the engine of the machine : its launcher finds the program of this machine. */\n"
        f"export const ENGINE_PACKAGE = '{names.engine}'\n"
    )


def py_names(_: str, names: Names) -> str:
    return (
        f'"""{WRITTEN_BY}"""\n'
        "\n"
        "# The package of this client on PyPI.\n"
        f'PACKAGE = "{names["python"]}"\n'
        "\n"
        "# The npm package of the engine of the machine : `npx api-maker` runs its launcher.\n"
        f'ENGINE_PACKAGE = "{names.engine}"\n'
    )


def go_names(_: str, names: Names) -> str:
    return (
        "// Code generated by clients/names.py from clients/names.json. DO NOT EDIT.\n"
        "// Change the names there, then run `python3 clients/names.py`.\n"
        "\n"
        "package apimaker\n"
        "\n"
        "// ModulePath is the path of this module : `go get` it.\n"
        f'const ModulePath = "{names["go"]}"\n'
        "\n"
        "// enginePackage is the npm package of the engine of the machine : `npx api-maker` runs its launcher.\n"
        f'const enginePackage = "{names.engine}"\n'
    )


def rust_names(_: str, names: Names) -> str:
    return (
        f"//! {WRITTEN_BY}\n"
        "\n"
        "/// The package of this crate on crates.io.\n"
        f'pub const PACKAGE: &str = "{names["rust"]}";\n'
        "\n"
        "/// The npm package of the engine of the machine : `npx api-maker` runs its launcher.\n"
        f'pub const ENGINE_PACKAGE: &str = "{names.engine}";\n'
    )


def rust_lock(text: str, names: Names) -> str:
    """Cargo.lock : the package of the crate itself, the one package which comes from no registry (no `source`)."""
    entries = re.split(r"(?m)^(?=\[\[package\]\]\s*$)", text)
    own = [i for i, entry in enumerate(entries) if entry.startswith("[[package]]") and "\nsource = " not in entry]
    if len(own) != 1:
        raise NamesError(f"rust/Cargo.lock : one package of the crate itself is needed, {len(own)} found")
    entries[own[0]] = one(r'^name = "([^"]*)"', entries[own[0]], names["rust"], "rust/Cargo.lock")
    return "".join(entries)


def csharp_names(_: str, names: Names) -> str:
    return (
        f"// {WRITTEN_BY}\n"
        "namespace ApiMaker;\n"
        "\n"
        "/// <summary>The names of this client.</summary>\n"
        "public static class Names\n"
        "{\n"
        "    /// <summary>The package of this client on NuGet.</summary>\n"
        f'    public const string Package = "{names["csharp"]}";\n'
        "\n"
        "    /// <summary>The npm package of the engine of the machine : `npx api-maker` runs its launcher.</summary>\n"
        f'    public const string EnginePackage = "{names.engine}";\n'
        "}\n"
    )


def kotlin_names(_: str, names: Names) -> str:
    return (
        f"// {WRITTEN_BY}\n"
        "package dev.apimaker\n"
        "\n"
        "/** The names of this library. */\n"
        "object Names {\n"
        "    /** The coordinates of this library on Maven Central : group and artifact. */\n"
        f'    const val PACKAGE = "{names["kotlin"]}"\n'
        "\n"
        "    /** The npm package of the engine of the machine : `npx api-maker` runs its launcher. */\n"
        f'    const val ENGINE_PACKAGE = "{names.engine}"\n'
        "}\n"
    )


def php_names(_: str, names: Names) -> str:
    return (
        "<?php\n"
        "\n"
        f"// {WRITTEN_BY}\n"
        "\n"
        "declare(strict_types=1);\n"
        "\n"
        "namespace ApiMaker;\n"
        "\n"
        "/** The names of this client. */\n"
        "final class Names\n"
        "{\n"
        "    /** The package of this client on Packagist. */\n"
        f"    public const PACKAGE = '{names['php']}';\n"
        "\n"
        "    /** The npm package of the engine of the machine : `npx api-maker` runs its launcher. */\n"
        f"    public const ENGINE_PACKAGE = '{names.engine}';\n"
        "}\n"
    )


# The first lines of each README : its title, then how it is installed (and, where the package is what the code
# imports, the import).
def readme(language: str) -> Callable[[str, Names], str]:
    def render(text: str, names: Names) -> str:
        package = names[language]
        install = names.install(language, client_version())
        where = f"{language}/README.md"
        text = block(text, "title", f"# {package} : {TITLES[language]}", where)
        if language == "javascript":
            body = (
                "```sh\n"
                f"{install}\n"
                "```\n"
                "\n"
                "```ts\n"
                f"import {{ createClient }} from '{package}'\n"
                "\n"
                "const supabase = createClient(process.env.SUPABASE_URL!, process.env.SUPABASE_ANON_KEY!)\n"
                "```"
            )
        elif language == "go":
            body = (
                "```sh\n"
                f"{install}\n"
                "```\n"
                "\n"
                "```go\n"
                "import (\n"
                f'    apimaker "{package}"\n'
                '    "github.com/supabase-community/supabase-go"\n'
                ")\n"
                "```"
            )
        elif language == "kotlin":
            body = (
                f"From {REGISTRIES[language]}, in `build.gradle.kts` :\n"
                "\n"
                "```kotlin\n"
                f"{install}\n"
                "```"
            )
        else:
            body = f"From {REGISTRIES[language]} :\n\n```sh\n{install}\n```"
        text = block(text, "install", body, where)
        # The imports of `g` further down : the parts of the package (JavaScript) and of the module (Go).
        if language == "javascript":
            text = js_parts(text, names)
        elif language == "go":
            text = go_imports(text, names)
        return text

    return render


def js_parts(text: str, names: Names) -> str:
    """What names a part of the JavaScript client (`'<package>/g'`, `<package>/ssr`, `<package>/types` in back quotes) names the package of
    now."""
    return re.sub(r"(['`])@[^'`/\s]+/[^'`/\s]+/(g|ssr|types)\1", lambda found: f"{found.group(1)}{names['javascript']}/{found.group(2)}{found.group(1)}", text)


def go_imports(text: str, names: Names) -> str:
    """What imports the Go module, or its package `am`, imports the module of now (`<module>/v<major>`, `…/am`)."""
    return re.sub(r'"[A-Za-z0-9._~/-]+/v\d+(/am)?"', lambda found: f'"{names["go"]}{found.group(1) or ""}"', text)


def overview(text: str, names: Names) -> str:
    version = client_version()
    rows = ["| Language | Registry | Package | Install |", "|---|---|---|---|"]
    for language in LANGUAGES:
        rows.append(f"| [{TITLES[language]}]({folder_of(language)}) | {REGISTRIES[language]} | `{names[language]}` | `{names.install(language, version)}` |")
    rows.append("")
    rows.append(f"The engine of the machine : `{names.engine}` (npm).")
    rows.append(f"The Go module is published from `{names.go_repository}`, the PHP package from `{names.php_repository}`.")
    return block(text, "packages", "\n".join(rows), "README.md")


def folder_of(language: str) -> str:
    return {"javascript": "js", "csharp": "csharp", "kotlin": "kotlin"}.get(language, language)


TARGETS = [
    Target("README.md", overview),
    Target("js/package.json", js_package),
    Target("js/package-lock.json", js_lock),
    Target("js/src/names.js", js_names, generated=True),
    Target("js/README.md", readme("javascript")),
    Target("js/test/types/g.check.ts", js_parts),
    Target("js/test/types/ssr.check.ts", js_parts),
    Target("python/pyproject.toml", lambda text, names: one(toml_table("project"), text, names["python"], "python/pyproject.toml", re.M | re.S)),
    Target("python/src/api_maker_client/_names.py", py_names, generated=True),
    Target("python/README.md", readme("python")),
    Target("go/go.mod", lambda text, names: one(r"^module\s+(\S+)", text, names["go"], "go/go.mod")),
    Target("go/names.go", go_names, generated=True),
    Target("go/g.go", go_imports),
    Target("go/g_test.go", go_imports),
    Target("go/g_live_test.go", go_imports),
    Target("go/README.md", readme("go")),
    Target("rust/Cargo.toml", lambda text, names: one(toml_table("package"), text, names["rust"], "rust/Cargo.toml", re.M | re.S)),
    Target("rust/Cargo.lock", rust_lock),
    Target("rust/src/names.rs", rust_names, generated=True),
    Target("rust/README.md", readme("rust")),
    Target("csharp/ApiMaker/ApiMaker.csproj", lambda text, names: one(r"<PackageId>([^<]*)</PackageId>", text, names["csharp"], "csharp/ApiMaker/ApiMaker.csproj")),
    Target("csharp/ApiMaker/Names.cs", csharp_names, generated=True),
    Target("csharp/README.md", readme("csharp")),
    Target("kotlin/build.gradle.kts", lambda text, names: one(r'^group\s*=\s*"([^"]*)"', text, names.maven_group, "kotlin/build.gradle.kts")),
    Target("kotlin/settings.gradle.kts", lambda text, names: one(r'^rootProject\.name\s*=\s*"([^"]*)"', text, names.maven_artifact, "kotlin/settings.gradle.kts")),
    Target("kotlin/src/main/kotlin/dev/apimaker/Names.kt", kotlin_names, generated=True),
    Target("kotlin/README.md", readme("kotlin")),
    Target("php/composer.json", lambda text, names: one(r'^    "name":\s*"([^"]*)"', text, names["php"], "php/composer.json")),
    Target("php/src/Names.php", php_names, generated=True),
    Target("php/README.md", readme("php")),
]


# ------------------------------------------------------------------------------------------------------ the version
# Every client is released with the engine, at its number (scripts/release/projects.py bump, scripts/release/clients.sh).
# The JavaScript client asks for the engine of its own release or later (^<version>). Go takes its version from the tag
# of its repository : no file of it says one.
SEMVER = re.compile(r"\d+\.\d+\.\d+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?")
JSON_VERSION = r'^    "version":\s*"([^"]*)"'


def js_package_version(text: str, version: str) -> str:
    text = one(JSON_VERSION, text, version, "js/package.json")
    return one(r'"optionalDependencies":\s*\{\s*"[^"]*":\s*"([^"]*)"', text, f"^{version}", "js/package.json", re.S)


def js_lock_version(text: str, version: str) -> str:
    lock = json.loads(text)
    lock["version"] = version
    root = lock.get("packages", {}).get("", {})
    root["version"] = version
    for engine in root.get("optionalDependencies") or {}:
        root["optionalDependencies"][engine] = f"^{version}"
    indent = len(re.match(r"\{\s*\n( *)", text).group(1)) if re.match(r"\{\s*\n( *)", text) else 2
    return json.dumps(lock, indent=indent, ensure_ascii=False) + "\n"


def toml_version(table: str) -> str:
    return rf"^\[{re.escape(table)}\][^\[]*?^version\s*=\s*\"([^\"]*)\""


def rust_lock_version(text: str, version: str) -> str:
    entries = re.split(r"(?m)^(?=\[\[package\]\]\s*$)", text)
    own = [i for i, entry in enumerate(entries) if entry.startswith("[[package]]") and "\nsource = " not in entry]
    if len(own) != 1:
        raise NamesError(f"rust/Cargo.lock : one package of the crate itself is needed, {len(own)} found")
    entries[own[0]] = one(r'^version = "([^"]*)"', entries[own[0]], version, "rust/Cargo.lock")
    return "".join(entries)


VERSIONED: list[tuple[str, str, Callable[[str, str], str]]] = [
    # (file, the pattern of its version, how the file reads at another version)
    ("js/package.json", JSON_VERSION, js_package_version),
    ("js/package-lock.json", JSON_VERSION, js_lock_version),
    ("python/pyproject.toml", toml_version("project"),
     lambda text, v: one(toml_version("project"), text, v, "python/pyproject.toml", re.M | re.S)),
    ("rust/Cargo.toml", toml_version("package"),
     lambda text, v: one(toml_version("package"), text, v, "rust/Cargo.toml", re.M | re.S)),
    ("rust/Cargo.lock", None, rust_lock_version),
    ("csharp/ApiMaker/ApiMaker.csproj", r"<Version>([^<]*)</Version>",
     lambda text, v: one(r"<Version>([^<]*)</Version>", text, v, "csharp/ApiMaker/ApiMaker.csproj")),
    ("kotlin/build.gradle.kts", r'^version\s*=\s*"([^"]*)"',
     lambda text, v: one(r'^version\s*=\s*"([^"]*)"', text, v, "kotlin/build.gradle.kts")),
    ("php/composer.json", JSON_VERSION, lambda text, v: one(JSON_VERSION, text, v, "php/composer.json")),
]


def versions() -> dict[str, Optional[str]]:
    """The version each manifest says now."""
    found = {}
    for path, pattern, _ in VERSIONED:
        if pattern is None:
            continue
        file = HERE / path
        text = file.read_text(encoding="utf-8") if file.exists() else ""
        flags = re.M | re.S if path.endswith(".toml") else re.M
        found[path] = current(pattern, text, flags)
    return found


def set_version(names: Names, version: str) -> int:
    """Every client at `version`, then the names written again (the READMEs say the version of Maven Central)."""
    if not SEMVER.fullmatch(version):
        raise NamesError(f"{version} is no version (4.8.0, 4.8.0-beta.1)")
    for path, _, render in VERSIONED:
        file = HERE / path
        if not file.exists():
            raise NamesError(f"clients/{path} is missing")
        now = file.read_text(encoding="utf-8")
        wanted = render(now, version)
        if wanted != now:
            file.write_text(wanted, encoding="utf-8")
            print(f"  wrote clients/{path} ({version})")
    # The names again, at the new version : the major version of the Go module, the line of Maven Central.
    return write(Names.read())


# ----------------------------------------------------------------------------------------------- what is there now


def said_now() -> dict[str, str]:
    """The names the manifests say now : what a change of names.json renames."""
    def read(path: str) -> str:
        file = HERE / path
        return file.read_text(encoding="utf-8") if file.exists() else ""

    said = {
        "javascript": current(r'^    "name":\s*"([^"]*)"', read("js/package.json")),
        "engine": current(r'"optionalDependencies":\s*\{\s*"([^"]*)"', read("js/package.json"), re.S),
        "python": current(toml_table("project"), read("python/pyproject.toml"), re.M | re.S),
        "go": current(r"^module\s+(\S+)", read("go/go.mod")),
        "rust": current(toml_table("package"), read("rust/Cargo.toml"), re.M | re.S),
        "csharp": current(r"<PackageId>([^<]*)</PackageId>", read("csharp/ApiMaker/ApiMaker.csproj")),
        "php": current(r'^    "name":\s*"([^"]*)"', read("php/composer.json")),
    }
    group = current(r'^group\s*=\s*"([^"]*)"', read("kotlin/build.gradle.kts"))
    artifact = current(r'^rootProject\.name\s*=\s*"([^"]*)"', read("kotlin/settings.gradle.kts"))
    said["kotlin"] = f"{group}:{artifact}" if group and artifact else None
    return {key: value for key, value in said.items() if value}


def elsewhere(renamed: list[str]) -> list[str]:
    """The files of the repository, out of clients/, which still say an old name. A short name (`api-maker`) is said by
    too many other things to be told apart : only names of 12 characters or more are looked for."""
    renamed = [old for old in renamed if len(old) >= 12]
    if not renamed:
        return []
    root = HERE.parent
    try:
        listed = subprocess.run(["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
                                capture_output=True, check=True).stdout.decode().split("\0")
    except (OSError, subprocess.CalledProcessError):
        return []
    found = []
    for path in listed:
        if not path or path.startswith("clients/"):
            continue
        try:
            text = (root / path).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        if any(re.search(rf"(?<![\w./@-]){re.escape(old)}(?![\w-])", text) for old in renamed):
            found.append(path)
    return found


# ---------------------------------------------------------------------------------------------------------- commands


def plan(names: Names) -> list[tuple[Target, str, str]]:
    """Each target as it is, and as it reads with the names."""
    out = []
    for target in TARGETS:
        file = target.file()
        if not file.exists() and not target.generated:
            raise NamesError(f"clients/{target.path} is missing")
        now = file.read_text(encoding="utf-8") if file.exists() else ""
        out.append((target, now, target.render(now, names)))
    return out


def write(names: Names) -> int:
    before = said_now()
    changed = 0
    for target, now, wanted in plan(names):
        if now != wanted:
            target.file().parent.mkdir(parents=True, exist_ok=True)
            target.file().write_text(wanted, encoding="utf-8")
            print(f"  wrote clients/{target.path}")
            changed += 1
    wanted = {**names.packages, "engine": names.engine}
    renamed = [old for language, old in before.items() if old != wanted[language]]
    lock = json.loads((HERE / "js/package-lock.json").read_text(encoding="utf-8"))
    if f"node_modules/{names.engine}" not in lock.get("packages", {}):
        print(f"  clients/js/package-lock.json does not lock {names.engine} : run `npm install` in clients/js")
    if changed == 0:
        print("  every client already says the names of clients/names.json")
    files = elsewhere(renamed)
    if files:
        print(f"  out of clients/, these files still say an old name ({', '.join(old for old in renamed if len(old) >= 12)}) :")
        for path in files:
            print(f"    {path}")
    return 0


def check(names: Names) -> int:
    wrong = [target.path for target, now, wanted in plan(names) if now != wanted]
    for path in wrong:
        print(f"  clients/{path} : not in step with clients/names.json", file=sys.stderr)
    if wrong:
        print("  run `python3 clients/names.py` to write the names", file=sys.stderr)
    said = versions()
    if len(set(said.values())) != 1:
        print("  the clients are not at one version : " + ", ".join(f"clients/{path} {v}" for path, v in said.items()), file=sys.stderr)
        print("  run `python3 clients/names.py version <version>`", file=sys.stderr)
        return 1
    return 1 if wrong else 0


def show(names: Names) -> int:
    version = client_version()
    width = max(len(TITLES[language]) for language in LANGUAGES)
    for language in LANGUAGES:
        print(f"{TITLES[language]:<{width}}  {REGISTRIES[language]:<13}  {names.install(language, version)}")
    print(f"{'Engine':<{width}}  {'npm':<13}  {names.engine}")
    return 0


def get(names: Names, what: str) -> int:
    values = {
        "name": names.name,
        "engine": names.engine,
        "version": client_version(),
        "phpRepository": names.php_repository,
        "goRepository": names.go_repository,
        "mavenGroup": names.maven_group,
        "mavenArtifact": names.maven_artifact,
        **names.packages,
    }
    if what not in values:
        print(f"names.py get : one of {', '.join(values)}", file=sys.stderr)
        return 2
    print(values[what])
    return 0


def main(argv: list[str]) -> int:
    command = argv[0] if argv else "write"
    try:
        names = Names.read()
        if command in ("write", "apply"):
            return write(names)
        if command == "check":
            return check(names)
        if command == "show":
            return show(names)
        if command == "get" and len(argv) == 2:
            return get(names, argv[1])
        if command == "version" and len(argv) == 2:
            return set_version(names, argv[1])
    except NamesError as error:
        print(f"names.py : {error}", file=sys.stderr)
        return 2
    print(__doc__.strip(), file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

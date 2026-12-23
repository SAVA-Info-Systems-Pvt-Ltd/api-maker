#!/usr/bin/env bash
# ======================================================================================================================
#  Packs the clients of this repository (clients/) for the registry of each language, at the number of the release and
#  with the names of clients/names.json, beside the release (scripts/release/release.sh runs it) :
#
#      bash scripts/release/clients.sh --version=<number> --out=<publish folder> [--languages=javascript,python,…]
#
#  into <publish folder>/clients :
#
#      npm/<package>-<number>.tgz          JavaScript and TypeScript : npm publish
#      pypi/<name>-<number>.tar.gz, .whl   Python : twine upload
#      crates/<name>-<number>.crate        Rust : what cargo publishes, and crates/<name>/ the folder it publishes from
#      nuget/<name>.<number>.nupkg         C# and .NET : dotnet nuget push
#      maven/<artifact>-<number>-bundle.zip
#                                          Kotlin and Java, for the Central Portal of Maven Central : the jar, its sources,
#                                          its documentation, the POM, their checksums, and their signatures when
#                                          ORG_GRADLE_PROJECT_signingKey (an armored private key) and
#                                          ORG_GRADLE_PROJECT_signingPassword are set
#      go/                                 the Go module, as its repository holds it (Go modules read the tag v<number>)
#      php/                                the PHP package, as its repository holds it (Packagist reads the tag v<number>)
#      names.json, README.md               the names they were packed with, and how to publish them
#
#  and <publish folder>/publish-clients.sh, which publishes them (a version a registry has already is skipped).
#
#  The sources are never changed : a copy of clients/ is put at the number (clients/names.py version) and packed. The
#  license of the repository (LICENSE at its root) goes into each package ; without one, the packages carry none.
#  A language which can not be packed (a tool missing) is said, and the others are packed all the same : the exit is 1
#  then. Python, the .NET SDK, the JDK and Gradle are the ones of the build assets (scripts/release/build_assets.sh :
#  ../____build_assets, or AM_BUILD_ASSETS), downloaded there the first time at the versions that script names, whatever
#  this machine has installed. Needs Node.js and npm, and cargo, as the release does.
#
#  Environment (the tests give their own) : AM_CLIENTS_NPM, AM_CLIENTS_PYTHON, AM_CLIENTS_CARGO, AM_CLIENTS_DOTNET,
#  AM_CLIENTS_GRADLE (the command of each, run in the folder of its client, instead of the one of the build assets ;
#  Gradle runs on JAVA_HOME then, else on the JDK /usr/libexec/java_home finds on a Mac) ; AM_CLIENTS_RUST_TARGET (the
#  folder cargo compiles the client of Rust in, to check it, kept from one release to the next : release.sh gives one of
#  the release cache, and the crates it depends on are compiled once).
# ======================================================================================================================
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "${here}/../.." && pwd)"
version=""
out=""
languages="javascript,python,go,rust,csharp,kotlin,php"
for argument in "$@"; do
    case "$argument" in
        --version=*) version="${argument#*=}" ;;
        --out=*) out="${argument#*=}" ;;
        --languages=*) languages="${argument#*=}" ;;
        -h | --help) sed -n '2,/^# ====/p' "$0"; exit 0 ;;
        *) echo "unknown argument : ${argument} (see --help)" >&2; exit 2 ;;
    esac
done
version="${version#v}"
[ -n "${version}" ] || { echo "--version=<number> is needed" >&2; exit 2; }
[ -n "${out}" ] || { echo "--out=<publish folder> is needed" >&2; exit 2; }
[ -f "${root}/clients/names.json" ] || { echo "no clients/names.json in ${root}" >&2; exit 2; }
mkdir -p "${out}"
out="$(cd "${out}" && pwd)"

# The tools of the build assets (Python, the JDK, Gradle, the .NET SDK) : each is downloaded the first time a client
# needs it (pack_python, pack_kotlin, pack_csharp), into the folder release.sh names (AM_BUILD_ASSETS : this script runs
# from the copy of the sources then).
source "${here}/build_assets.sh"
npm_command="${AM_CLIENTS_NPM:-npm}"
cargo_command="${AM_CLIENTS_CARGO:-cargo}"
# Empty : the one of the build assets.
python_command="${AM_CLIENTS_PYTHON:-}"
dotnet_command="${AM_CLIENTS_DOTNET:-}"
gradle_command="${AM_CLIENTS_GRADLE:-}"
if [ -n "${gradle_command}" ] && [ -z "${JAVA_HOME:-}" ] && [ -x /usr/libexec/java_home ]; then
    JAVA_HOME="$(/usr/libexec/java_home -v 17+ 2>/dev/null || true)"
    [ -z "${JAVA_HOME}" ] || export JAVA_HOME
fi
# what_assets <tool> : why a tool of the build assets is not there (the log of its language says more).
what_assets() {
    echo "the build assets have no $1 (the log says why) : AM_BUILD_ASSETS=\"${build_assets}\" bash ${here}/build_assets.sh --tools=$1"
}

# The library of g in each client makes the calls of the runner of the engine (clients/g_library.py) : checked where the
# runner is, in the repository of the engine.
if [ -d "${root}/crates/am-sandbox/assets" ]; then
    python3 "${root}/clients/g_library.py" check >&2 || { echo "the library of g of a client does not make the calls of the runner : nothing is packed" >&2; exit 1; }
fi
# The copy which is packed : the clients at the number of the release. What builds and tests leave there stays out.
work="$(mktemp -d "${TMPDIR:-/tmp}/am-clients.XXXXXX")"
trap 'rm -rf "${work}"' EXIT
rsync -a --exclude node_modules --exclude vendor --exclude bin --exclude obj --exclude build --exclude .gradle \
    --exclude .kotlin --exclude target --exclude __pycache__ --exclude '*.egg-info' --exclude .venv --exclude TestResults \
    --exclude .phpunit.cache --exclude composer.lock "${root}/clients/" "${work}/clients/"
# bin/ of the JavaScript client is its `api-maker` command, not what a build left.
rsync -a "${root}/clients/js/bin/" "${work}/clients/js/bin/"
clients="${work}/clients"
python3 "${clients}/names.py" check >&2 || { echo "clients/ is not in step with clients/names.json : nothing is packed" >&2; exit 1; }
python3 "${clients}/names.py" version "${version}" >/dev/null || { echo "the clients could not be put at ${version}" >&2; exit 1; }
name_of() { python3 "${clients}/names.py" get "$1"; }

license=""
if [ -f "${root}/LICENSE" ]; then
    license="${root}/LICENSE"
    for folder in js python go rust csharp kotlin php; do cp "${license}" "${clients}/${folder}/LICENSE"; done
    # The crate names its license by its own folder : the copy holds it there.
    sed -i.bak 's#^license-file = "../../LICENSE"#license-file = "LICENSE"#' "${clients}/rust/Cargo.toml" && rm -f "${clients}/rust/Cargo.toml.bak"
else
    echo "⚠️  no LICENSE at the root of ${root} : the packages carry none (crates.io and NuGet want one)" >&2
fi

dest="${out}/clients"
rm -rf "${dest}"
mkdir -p "${dest}"
cp "${root}/clients/names.json" "${dest}/names.json"
packed=""
failed=""
said() { printf '%s\n' "$*"; }
done_with() { packed="${packed:+${packed},}$1"; said "✔ $1 : $2"; }
failed_with() { failed="${failed:+${failed},}$1"; said "✖ $1 : $2" >&2; }

pack_javascript() {
    mkdir -p "${dest}/npm"
    (cd "${clients}/js" && "${npm_command}" pack --pack-destination "${dest}/npm" >/dev/null) || return 1
    ls "${dest}"/npm/*.tgz >/dev/null 2>&1 || return 1
    echo "$(name_of javascript), $(basename "$(ls "${dest}"/npm/*.tgz | head -1)")"
}

pack_python() {
    local options=()
    if [ -z "${python_command}" ]; then
        assets_python || { what_assets python; return 1; }
        python_command="${assets_python_command}"
        # The backend (setuptools) is the one of the build assets : no environment downloaded at each pack.
        options=(--no-isolation)
    fi
    "${python_command}" -c 'import build' 2>/dev/null || { echo "Python's build is missing : python3 -m pip install build"; return 1; }
    mkdir -p "${dest}/pypi"
    (cd "${clients}/python" && "${python_command}" -m build --sdist --wheel --outdir "${dest}/pypi" ${options[@]+"${options[@]}"} >/dev/null) || return 1
    ls "${dest}"/pypi/* >/dev/null 2>&1 || return 1
    echo "$(name_of python), $(cd "${dest}/pypi" && ls | tr '\n' ' ')"
}

pack_rust() {
    local crate target="${AM_CLIENTS_RUST_TARGET:-${work}/target}"
    crate="$(name_of rust)"
    # What cargo packed for the releases before.
    rm -rf "${target}/package"
    (cd "${clients}/rust" && CARGO_TARGET_DIR="${target}" "${cargo_command}" package --allow-dirty >/dev/null) || return 1
    mkdir -p "${dest}/crates"
    cp "${target}/package/${crate}-${version}.crate" "${dest}/crates/" || return 1
    # cargo publishes from a folder : the crate as it was packed.
    rsync -a --exclude target "${clients}/rust/" "${dest}/crates/${crate}/"
    echo "${crate}, ${crate}-${version}.crate"
}

pack_csharp() {
    if [ -z "${dotnet_command}" ]; then
        assets_dotnet || { what_assets dotnet; return 1; }
        dotnet_command="${assets_dotnet_command}"
    fi
    command -v "${dotnet_command}" >/dev/null 2>&1 || [ -x "${dotnet_command}" ] || { echo "the .NET SDK is missing (dotnet)"; return 1; }
    "${dotnet_command}" pack "${clients}/csharp/ApiMaker/ApiMaker.csproj" -c Release -o "${dest}/nuget" --nologo >/dev/null || return 1
    ls "${dest}"/nuget/*.nupkg >/dev/null 2>&1 || return 1
    echo "$(name_of csharp), $(cd "${dest}/nuget" && ls *.nupkg | tr '\n' ' ')"
}

pack_kotlin() {
    local artifact zip
    artifact="$(name_of mavenArtifact)"
    if [ -z "${gradle_command}" ]; then
        # Gradle of the build assets (the version of the wrapper of the client), on the JDK of the build assets.
        assets_jdk || { what_assets jdk; return 1; }
        assets_gradle || { what_assets gradle; return 1; }
        gradle_command="${assets_gradle_command}"
        export JAVA_HOME="${assets_java_home}"
    fi
    (cd "${clients}/kotlin" && "${gradle_command}" publishAllPublicationsToBundleRepository --no-daemon -q >/dev/null) || return 1
    [ -d "${clients}/kotlin/build/bundle" ] || return 1
    mkdir -p "${dest}/maven"
    zip="${dest}/maven/${artifact}-${version}-bundle.zip"
    (cd "${clients}/kotlin/build/bundle" && zip -qr "${zip}" .) || return 1
    if ! (cd "${clients}/kotlin/build/bundle" && find . -name '*.asc' | grep . >/dev/null); then
        echo "$(name_of kotlin), unsigned : Maven Central refuses it (ORG_GRADLE_PROJECT_signingKey, then pack again)"
        return 0
    fi
    echo "$(name_of kotlin), signed"
}

# The Go module and the PHP package : their repositories hold the code of the client at their root. The tests of the
# sources (they read ../spec) stay out.
pack_go() {
    mkdir -p "${dest}/go"
    (cd "${clients}/go" && cp go.mod README.md "${dest}/go/" && for file in *.go; do case "${file}" in *_test.go) ;; *) cp "${file}" "${dest}/go/" ;; esac; done) || return 1
    [ -z "${license}" ] || cp "${license}" "${dest}/go/LICENSE"
    echo "$(name_of go), tag v${version} of $(name_of goRepository)"
}

pack_php() {
    mkdir -p "${dest}/php"
    (cd "${clients}/php" && cp -R composer.json README.md src "${dest}/php/") || return 1
    [ -z "${license}" ] || cp "${license}" "${dest}/php/LICENSE"
    echo "$(name_of php), tag v${version} of $(name_of phpRepository)"
}

for language in ${languages//,/ }; do
    case "${language}" in
        javascript | python | go | rust | csharp | kotlin | php) ;;
        *) failed_with "${language}" "no client of that language (javascript, python, go, rust, csharp, kotlin, php)"; continue ;;
    esac
    log="${work}/${language}.log"
    if result="$(pack_"${language}" 2>"${log}")"; then
        done_with "${language}" "${result}"
    else
        failed_with "${language}" "${result:-not packed} $(tail -5 "${log}" | tr '\n' ' ')"
    fi
done

# ---- How they are published
js="$(name_of javascript)"
py="$(name_of python)"
crate="$(name_of rust)"
nuget="$(name_of csharp)"
group="$(name_of mavenGroup)"
artifact="$(name_of mavenArtifact)"
go_module="$(name_of go)"
go_repository="$(name_of goRepository)"
php_package="$(name_of php)"
php_repository="$(name_of phpRepository)"
# What publish-clients.sh runs : twine of the Python of the build assets, the .NET SDK of the build assets, when they are
# there (else the ones of the machine).
publish_python=python3
[ ! -x "${assets_python_command}" ] || publish_python="${assets_python_command}"
publish_dotnet=""
[ ! -x "${assets_dotnet_command}" ] || publish_dotnet="${assets_dotnet_command}"
{
    echo '#!/usr/bin/env bash'
    echo "# Publishes the clients of API Maker ${version}, each to the registry of its language (clients/README.md says what"
    echo '# each needs first) :'
    echo '#'
    echo '#     ./publish-clients.sh                      every client packed'
    echo '#     ./publish-clients.sh --only=npm,pypi      some : npm, pypi, crates, nuget, maven, go, php'
    echo '#     ./publish-clients.sh --dry-run            what each would publish : nothing is sent'
    echo '#     ./publish-clients.sh --otp=123456         the one-time password of npm'
    echo '#'
    echo '# A version a registry has already is skipped, with a message : a publish which stopped half way is finished by running'
    echo '# this again. An unsigned Maven bundle is signed with gpg (ORG_GRADLE_PROJECT_signingKey, else the key of this machine).'
    echo 'set -uo pipefail'
    echo 'here="$(cd "$(dirname "$0")" && pwd)"'
    printf 'version=%q\njs=%q\npy=%q\ncrate=%q\nnuget=%q\ngroup=%q\nartifact=%q\ngo_module=%q\ngo_repository=%q\nphp_package=%q\nphp_repository=%q\npacked=%q\n' \
        "${version}" "${js}" "${py}" "${crate}" "${nuget}" "${group}" "${artifact}" "${go_module}" "${go_repository}" \
        "${php_package}" "${php_repository}" "${packed}"
    printf 'python_command=%q\ndotnet_command=%q\n' "${publish_python}" "${publish_dotnet}"
    cat <<'SCRIPT'
only=""
otp=""
dry=0
for argument in "$@"; do
    case "$argument" in
        --only=*) only="${argument#*=}" ;;
        --otp=*) otp="${argument#*=}" ;;
        --dry-run) dry=1 ;;
        -h | --help) sed -n '2,11p' "$0"; exit 0 ;;
        *) echo "unknown argument : ${argument} (see --help)" >&2; exit 2 ;;
    esac
done
clients="${here}/clients"
failed=""
# wanted <registry> <language> : packed by the release, and asked for (--only).
wanted() {
    case ",${packed}," in *",$2,"*) ;; *) return 1 ;; esac
    [ -z "${only}" ] && return 0
    case ",${only}," in *",$1,"*) return 0 ;; esac
    return 1
}
fail() { failed="${failed:+${failed}, }$1"; echo "✖ $1 : $2" >&2; }
# already <registry> <what> : the registry has this version ; nothing is sent, in a dry run too.
already() { echo "✔ $1 : $2 is published already : nothing to send"; }
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
# A prerelease goes on the tag of its word (4.8.0-beta.1 : beta), never on latest.
prerelease="${version#*-}"
if [ "${prerelease}" = "${version}" ]; then npm_tag=latest; else npm_tag="${prerelease%%.*}"; case "${npm_tag}" in *[!0-9]*) ;; *) npm_tag=next ;; esac; fi
# git_publish <what> <repository> <folder> : the folder is the root of the repository at the tag v<version>.
git_publish() {
    local what=$1 repository=$2 folder=$3 checkout
    if git ls-remote --exit-code --tags "${repository}" "refs/tags/v${version}" >/dev/null 2>&1; then
        already "${what}" "v${version} (tag in ${repository})"
        return 0
    fi
    if [ "${dry}" = 1 ]; then
        echo "── ${what} : would push $(cd "${folder}" && find . -type f | wc -l | tr -d ' ') files to ${repository} and tag v${version}"
        return 0
    fi
    checkout="$(mktemp -d "${TMPDIR:-/tmp}/am-client-git.XXXXXX")"
    git clone -q --depth 1 "${repository}" "${checkout}/repository" || { fail "${what}" "${repository} can not be cloned (it must exist, and you may push to it)"; rm -rf "${checkout}"; return 1; }
    rsync -a --delete --exclude .git "${folder}/" "${checkout}/repository/"
    (
        cd "${checkout}/repository" &&
            git add -A &&
            { git diff --cached --quiet || git commit -q -m "API Maker client ${version}"; } &&
            git tag "v${version}" &&
            git push -q origin HEAD "refs/tags/v${version}"
    ) || { fail "${what}" "the push to ${repository} failed"; rm -rf "${checkout}"; return 1; }
    rm -rf "${checkout}"
    echo "✔ ${what} : v${version} pushed to ${repository}"
}
# Maven Central : the token of the Central Portal, and what it says of this version.
maven_token() { printf '%s:%s' "${MAVEN_CENTRAL_USERNAME}" "${MAVEN_CENTRAL_PASSWORD}" | base64 | tr -d '\n'; }
maven_has_token() { [ -n "${MAVEN_CENTRAL_USERNAME:-}" ] && [ -n "${MAVEN_CENTRAL_PASSWORD:-}" ]; }
# maven_published : 0 when Maven Central has the version (repo1 is some minutes behind the Central Portal).
maven_published() {
    curl -fsS -o /dev/null "https://repo1.maven.org/maven2/${group//.//}/${artifact}/${version}/${artifact}-${version}.pom" 2>/dev/null && return 0
    maven_has_token || return 1
    curl -fsS -H "Authorization: Bearer $(maven_token)" \
        "https://central.sonatype.com/api/v1/publisher/published?namespace=${group}&name=${artifact}&version=${version}" 2>/dev/null |
        grep '"published"[[:space:]]*:[[:space:]]*true' >/dev/null
}
# maven_state <deployment> : the state of an upload (PENDING, VALIDATING, VALIDATED, PUBLISHING, PUBLISHED, FAILED).
maven_state() {
    curl -fsS -X POST -H "Authorization: Bearer $(maven_token)" "https://central.sonatype.com/api/v1/publisher/status?id=$1" 2>/dev/null |
        sed -n 's/.*"deploymentState"[[:space:]]*:[[:space:]]*"\([A-Z_]*\)".*/\1/p'
}
# maven_signed <bundle> : 0 when the bundle has the signatures (.asc) Maven Central wants.
maven_signed() { unzip -l "$1" 2>/dev/null | grep '\.asc$' >/dev/null; }
# signer <gpg arguments> : gpg, in the gpg home of the key of ORG_GRADLE_PROJECT_signingKey when there is one.
signer() { if [ -n "${home}" ]; then GNUPGHOME="${home}" gpg "$@"; else gpg "$@"; fi; }
# tidy : the gpg agent of that gpg home stops, the work folder goes.
tidy() { [ -z "${home}" ] || GNUPGHOME="${home}" gpgconf --kill gpg-agent >/dev/null 2>&1; rm -rf "${work}"; }
# maven_sign <bundle> : signs every file of the version in the bundle with gpg, as Gradle does with
# ORG_GRADLE_PROJECT_signingKey : that key (in a gpg home of its own), else the key of this machine.
maven_sign() {
    local bundle=$1 work unpacked file signed=0 home="" password="${ORG_GRADLE_PROJECT_signingPassword:-}"
    command -v gpg >/dev/null 2>&1 || { echo "gpg is missing (brew install gnupg, or apt install gnupg)"; return 1; }
    work="$(mktemp -d "${TMPDIR:-/tmp}/am-maven-sign.XXXXXX")"
    unpacked="${work}/bundle"
    mkdir -p "${unpacked}"
    unzip -q "${bundle}" -d "${unpacked}" || { echo "${bundle} can not be read"; tidy; return 1; }
    if [ -n "${ORG_GRADLE_PROJECT_signingKey:-}" ]; then
        home="${work}/gnupg"
        mkdir -m 700 "${home}"
        printf '%s\n' "${ORG_GRADLE_PROJECT_signingKey}" |
            GNUPGHOME="${home}" gpg --batch --quiet --pinentry-mode loopback --passphrase-fd 3 --import 3< <(printf '%s' "${password}") 2>/dev/null ||
            { echo "ORG_GRADLE_PROJECT_signingKey is not a private key gpg can import"; tidy; return 1; }
    elif [ -z "$(gpg --list-secret-keys --with-colons 2>/dev/null | grep '^sec')" ]; then
        echo "no key to sign with : ORG_GRADLE_PROJECT_signingKey and ORG_GRADLE_PROJECT_signingPassword (source ~/.am_publish.env), or a private key in gpg"
        tidy
        return 1
    fi
    while IFS= read -r file <&4; do
        case "${file}" in *.asc | *.md5 | *.sha1 | *.sha256 | *.sha512) continue ;; esac
        if [ -n "${password}" ]; then
            signer --batch --yes --quiet --pinentry-mode loopback --passphrase-fd 3 \
                --armor --detach-sign -o "${file}.asc" "${file}" 3< <(printf '%s' "${password}")
        else
            signer --yes --quiet --armor --detach-sign -o "${file}.asc" "${file}"
        fi || { echo "gpg could not sign ${file#"${unpacked}/"} (ORG_GRADLE_PROJECT_signingPassword : the passphrase of the key)"; tidy; return 1; }
        signed=$((signed + 1))
    done 4< <(find "${unpacked}" -type f -path "*/${version}/*")
    [ "${signed}" -gt 0 ] || { echo "no file of ${version} in ${bundle}"; tidy; return 1; }
    (cd "${unpacked}" && zip -qr "${work}/signed.zip" .) && mv "${work}/signed.zip" "${bundle}" ||
        { echo "the signed bundle can not be written to ${bundle}"; tidy; return 1; }
    tidy
    echo "✔ Maven Central : ${signed} files signed with gpg in $(basename "${bundle}")"
}

echo "The clients of API Maker ${version}$([ "${dry}" = 0 ] || printf ' (dry run : nothing is sent)')"

if wanted npm javascript; then
    echo "──── npm : ${js}@${version}"
    if [ "$(npm view "${js}@${version}" version 2>/dev/null)" = "${version}" ]; then
        already npm "${js}@${version}"
    else
        arguments=(publish "${clients}"/npm/*.tgz --access public --tag "${npm_tag}")
        [ -z "${otp}" ] || arguments+=(--otp "${otp}")
        [ "${dry}" = 0 ] || arguments+=(--dry-run)
        npm "${arguments[@]}" || fail npm "npm publish failed (npm login, as a user who may publish ${js})"
    fi
fi

if wanted pypi python; then
    echo "──── PyPI : ${py} ${version}"
    # The Python of the build assets has twine ; gone since, the one of this machine.
    [ -x "${python_command}" ] || python_command=python3
    if curl -fsS -o /dev/null "https://pypi.org/pypi/${py}/${version}/json" 2>/dev/null; then
        already PyPI "${py} ${version}"
    elif ! "${python_command}" -m twine --version >/dev/null 2>&1; then
        fail pypi "twine is missing : python3 -m pip install twine"
    elif [ "${dry}" = 1 ]; then
        "${python_command}" -m twine check "${clients}"/pypi/* || fail pypi "twine check failed"
    else
        # TWINE_USERNAME=__token__ and TWINE_PASSWORD=<an API token of PyPI>, or ~/.pypirc.
        "${python_command}" -m twine upload --skip-existing "${clients}"/pypi/* || fail pypi "twine upload failed"
    fi
fi

if wanted crates rust; then
    echo "──── crates.io : ${crate} ${version}"
    if curl -fsS -o /dev/null -A "api-maker-release" "https://crates.io/api/v1/crates/${crate}/${version}" 2>/dev/null; then
        already crates.io "${crate} ${version}"
    else
        # cargo login <a token of crates.io>, once.
        (cd "${clients}/crates/${crate}" && cargo publish --allow-dirty $([ "${dry}" = 0 ] || echo --dry-run)) || fail crates "cargo publish failed"
    fi
fi

if wanted nuget csharp; then
    echo "──── NuGet : ${nuget} ${version}"
    if curl -fsS "https://api.nuget.org/v3-flatcontainer/$(lower "${nuget}")/index.json" 2>/dev/null | grep "\"$(lower "${version}")\"" >/dev/null; then
        already NuGet "${nuget} ${version}"
    elif [ "${dry}" = 1 ]; then
        ls "${clients}"/nuget/*.nupkg
    elif [ -z "${NUGET_API_KEY:-}" ]; then
        fail nuget "NUGET_API_KEY : an API key of nuget.org which may push ${nuget}"
    else
        # The .NET SDK of the build assets ; gone since, the one of this machine.
        if [ -z "${dotnet_command}" ] || [ ! -x "${dotnet_command}" ]; then
            dotnet_command=dotnet
            command -v dotnet >/dev/null 2>&1 || dotnet_command="${HOME}/.dotnet/dotnet"
        fi
        "${dotnet_command}" nuget push "${clients}"/nuget/*.nupkg --api-key "${NUGET_API_KEY}" \
            --source https://api.nuget.org/v3/index.json --skip-duplicate || fail nuget "dotnet nuget push failed"
    fi
fi

if wanted maven kotlin; then
    echo "──── Maven Central : ${group}:${artifact}:${version}"
    bundle="$(ls "${clients}"/maven/*-bundle.zip 2>/dev/null | head -1)"
    # The deployment of the last upload : a run again while the Central Portal still validates it does not upload twice.
    deployment_file="${clients}/maven/deployment-id"
    deployment="$(cat "${deployment_file}" 2>/dev/null)"
    state=""
    signing=""
    [ -z "${deployment}" ] || ! maven_has_token || state="$(maven_state "${deployment}")"
    if maven_published || [ "${state}" = PUBLISHED ]; then
        already "Maven Central" "${group}:${artifact}:${version}"
    elif [ -n "${state}" ] && [ "${state}" != FAILED ]; then
        echo "✔ Maven Central : uploaded already, deployment ${deployment} is ${state} (central.sonatype.com, Deployments) : nothing to send"
    elif [ -z "${bundle}" ]; then
        fail maven "no bundle in ${clients}/maven"
    elif [ "${dry}" = 1 ]; then
        maven_signed "${bundle}" || echo "── Maven Central : the bundle is not signed : it would be signed with gpg before the upload"
        unzip -l "${bundle}" | tail -n +4 | sed '$d' | sed '$d'
    elif ! maven_has_token; then
        fail maven "MAVEN_CENTRAL_USERNAME and MAVEN_CENTRAL_PASSWORD : a user token of central.sonatype.com, for the namespace ${group} (source ~/.am_publish.env)"
    elif ! maven_signed "${bundle}" && ! signing="$(maven_sign "${bundle}")"; then
        fail maven "the bundle is not signed, and could not be signed : ${signing}"
    else
        [ -z "${signing}" ] || echo "${signing}"
        [ "${state}" != FAILED ] || echo "── Maven Central : deployment ${deployment} failed (central.sonatype.com, Deployments, says why) : uploading again"
        if deployment="$(curl -fsS -X POST -H "Authorization: Bearer $(maven_token)" -F "bundle=@${bundle}" \
            "https://central.sonatype.com/api/v1/publisher/upload?name=${artifact}-${version}&publishingType=AUTOMATIC")"; then
            printf '%s\n' "${deployment}" >"${deployment_file}"
            echo "✔ Maven Central : uploaded, deployment ${deployment} (central.sonatype.com, Deployments, says when it is published)"
        else
            fail maven "the upload to the Central Portal failed"
        fi
    fi
fi

if wanted go go; then
    echo "──── Go modules : ${go_module} v${version}"
    git_publish go "${go_repository}" "${clients}/go"
fi

if wanted php php; then
    echo "──── Packagist : ${php_package} v${version}"
    git_publish php "${php_repository}" "${clients}/php"
fi

if [ -n "${failed}" ]; then
    echo "✖ not published : ${failed}" >&2
    exit 1
fi
echo "✔ the clients of API Maker ${version}$([ "${dry}" = 0 ] && printf ' are published' || printf ' : dry run done')"
SCRIPT
} >"${out}/publish-clients.sh"
chmod 755 "${out}/publish-clients.sh"

cat >"${dest}/README.md" <<EOF
# The clients of API Maker ${version}

Packed by \`scripts/release/clients.sh\`, with the names of \`names.json\`. Publish them with \`../publish-clients.sh\`
(\`--dry-run\` first, \`--only=npm,pypi,…\` for some). What each registry needs, once :

| Registry | Package | What it needs |
|---|---|---|
| npm | \`${js}\` | \`npm login\`, as a user who may publish it |
| PyPI | \`${py}\` | twine (the Python of the build assets has it, else \`python3 -m pip install twine\`) ; \`TWINE_USERNAME=__token__\`, \`TWINE_PASSWORD=<an API token of PyPI>\` |
| crates.io | \`${crate}\` | \`cargo login <a token of crates.io>\` |
| NuGet | \`${nuget}\` | \`NUGET_API_KEY=<an API key of nuget.org>\` |
| Maven Central | \`${group}:${artifact}\` | the namespace \`${group}\` verified on central.sonatype.com ; \`MAVEN_CENTRAL_USERNAME\`, \`MAVEN_CENTRAL_PASSWORD\` (a user token) ; the bundle signed, by the release or else by \`publish-clients.sh\` with gpg (\`ORG_GRADLE_PROJECT_signingKey\`, \`ORG_GRADLE_PROJECT_signingPassword\`) |
| Go modules | \`${go_module}\` | push rights on ${go_repository} : the module is its root, the tag \`v${version}\` publishes it |
| Packagist | \`${php_package}\` | push rights on ${php_repository}, and the package added once on packagist.org from it : the tag \`v${version}\` publishes it |

Packed : ${packed:-none}.$([ -z "${failed}" ] || printf ' Not packed : %s (the log of the release says why).' "${failed}")
EOF

if [ -n "${failed}" ]; then
    echo "✖ the clients not packed : ${failed}" >&2
    exit 1
fi
echo "✔ the clients of ${version} : ${dest}"

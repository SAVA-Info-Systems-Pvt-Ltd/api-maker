#!/usr/bin/env bash
# ======================================================================================================================
#  The tools the clients are packed with (scripts/release/clients.sh), kept in one folder of this machine : the build
#  assets, ../____build_assets next to this repository (or AM_BUILD_ASSETS). Each is downloaded there once, at the
#  version written below, its checksum checked, then used from there, whatever this machine has installed :
#
#      <platform>/python-<version>/python   Python (python-build-standalone), with build, setuptools, wheel and twine :
#                                           the client of Python (python -m build --no-isolation), PyPI (twine)
#      <platform>/jdk-<version>             a JDK (Eclipse Temurin) : Gradle and the client of Kotlin and Java run on it
#      gradle-<version>                     Gradle, the version of clients/kotlin/gradle/wrapper, with its checksum there
#      <platform>/dotnet-<version>          the .NET SDK : the client of C# (dotnet pack), NuGet (dotnet nuget push)
#
#  <platform> is the machine which packs : darwin-arm64, darwin-x64, linux-x64 or linux-arm64. JavaScript (npm) and
#  Rust (cargo) are packed with the tools the release needs anyway ; Go and PHP need none (their repositories are
#  published as they are).
#
#  Sourced by clients.sh (`root` set first) ; run alone, it downloads what is missing and says what is there :
#
#      bash scripts/release/build_assets.sh [--tools=python,jdk,gradle,dotnet]
#
#  A tool is ready once its folder holds .ready : a download or an unpacking which stopped half way is done again. A
#  version changed below goes into a folder of its own ; the folder of the old one stays until removed by hand. The
#  archives are downloaded into downloads/ and removed once unpacked.
# ======================================================================================================================

# ---- The versions, and the checksums of their archives (the ones each project publishes beside them)
assets_python_version="3.14.11"
assets_python_release="20261215"
# What the Python of the assets holds besides itself : build and its backend (python -m build --no-isolation reads
# setuptools there, no download at each pack), twine (publish-clients.sh).
assets_python_packages="build==1.6.1 setuptools==84.2.1 wheel==0.48.0 twine==7.0.0"
assets_jdk_release="jdk-21.0.13.1+2"
assets_dotnet_version="10.0.405"

# assets_platform : the platform of this machine (darwin-arm64, darwin-x64, linux-x64, linux-arm64).
assets_platform() {
    local system machine
    case "$(uname -s)" in
        Darwin) system=darwin ;;
        Linux) system=linux ;;
        *) echo "the build assets are made for macOS and Linux, not $(uname -s)" >&2; return 1 ;;
    esac
    case "$(uname -m)" in
        arm64 | aarch64) machine=arm64 ;;
        x86_64 | amd64) machine=x64 ;;
        *) echo "the build assets are made for arm64 and x64, not $(uname -m)" >&2; return 1 ;;
    esac
    printf '%s-%s\n' "${system}" "${machine}"
}

# assets_python_archive <platform> : "<file> <sha256>" of the Python of that platform.
assets_python_archive() {
    local triple sum
    case "$1" in
        darwin-arm64) triple=aarch64-apple-darwin; sum=1484d8e95022ead98930a7adb668a33f318c23e99ac148b416d8b9c31f37fcd9 ;;
        darwin-x64) triple=x86_64-apple-darwin; sum=addf05290dabf0e21a07d7e623529e5beda6df65d1e7b8d3118a04e5862be4c4 ;;
        linux-x64) triple=x86_64-unknown-linux-gnu; sum=a4077fcbc4043af06bde0e6739bacc660dcbacb52d39d0f69287031f6113d018 ;;
        linux-arm64) triple=aarch64-unknown-linux-gnu; sum=5426f31ae33f3ace9fed4fea4a381ba8d2592792778933de9e44ca20e2a1805c ;;
        *) return 1 ;;
    esac
    printf 'cpython-%s+%s-%s-install_only.tar.gz %s\n' "${assets_python_version}" "${assets_python_release}" "${triple}" "${sum}"
}

# assets_jdk_archive <platform> : "<file> <sha256>" of the JDK of that platform.
assets_jdk_archive() {
    local name sum
    case "$1" in
        darwin-arm64) name=aarch64_mac; sum=48067f2b7c958ed104a9d8a5749be7d25220b0a356b4d2d1bcfaab3e16ad0b14 ;;
        darwin-x64) name=x64_mac; sum=1b5eff1741bb83d32e2e19aade71452bb42e40f047c01d3e178d438304c9a26d ;;
        linux-x64) name=x64_linux; sum=bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e ;;
        linux-arm64) name=aarch64_linux; sum=8c72816a6b308842d5ed1f13e5826b69c567da4784f7238d7e800efa71fe54b1 ;;
        *) return 1 ;;
    esac
    # jdk-21.0.13.1+2 : OpenJDK21U-jdk_aarch64_mac_hotspot_21.0.13.1_2.tar.gz
    local number="${assets_jdk_release#jdk-}"
    printf 'OpenJDK%sU-jdk_%s_hotspot_%s.tar.gz %s\n' "${number%%.*}" "${name}" "${number/+/_}" "${sum}"
}

# assets_dotnet_archive <platform> : "<file> <sha512>" of the .NET SDK of that platform.
assets_dotnet_archive() {
    local runtime sum
    case "$1" in
        darwin-arm64) runtime=osx-arm64; sum=4930fde3d05c805ea811953d18fdad639dc5b06d865a24a5cbfa19552ec136b5cd30795d73c9cac5df4ec7e3f8c9236df154d2edb3ee3adbee0156f674cf4543 ;;
        darwin-x64) runtime=osx-x64; sum=7bfabbb3225bf94932bbc22e2bd736b4198c4411845de25e0f20c890acc018d3748932e243110a378d328e4fef46869e484d74078b180fbf596f5ded22db77e5 ;;
        linux-x64) runtime=linux-x64; sum=04194d97c08e371b9a91fa0617ad23dc6b228d3f7c776201c01af1433d569f95f3f30c88c6617c3bbc70f54eb8b4c4333a8b02bdb3ec80fb684dce54e2a37da5 ;;
        linux-arm64) runtime=linux-arm64; sum=edd11c67120c01ca567547f5eaf018fbff6dad7f3bf09b2528b81f4e52c99aec931be3a486552578b988937ef3fabf7a097e9d9fdc91473c79503ae3cee8d7bb ;;
        *) return 1 ;;
    esac
    printf 'dotnet-sdk-%s-%s.tar.gz %s\n' "${assets_dotnet_version}" "${runtime}" "${sum}"
}

# ---- Where they are
# Run alone : this repository is two folders up (sourced, the script which sources it set `root`).
[ "${BASH_SOURCE[0]}" != "$0" ] || root="$(cd "$(dirname "$0")/../.." && pwd)"
build_assets="${AM_BUILD_ASSETS:-$(cd "${root}/.." && pwd)/____build_assets}"
assets_here="$(assets_platform 2>/dev/null || echo unknown)"
assets_python_folder="${build_assets}/${assets_here}/python-${assets_python_version}"
assets_python_command="${assets_python_folder}/python/bin/python3"
assets_jdk_folder="${build_assets}/${assets_here}/${assets_jdk_release/+/_}"
# A JDK of macOS keeps its home in Contents/Home.
if [ "${assets_here#darwin}" != "${assets_here}" ]; then
    assets_java_home="${assets_jdk_folder}/Contents/Home"
else
    assets_java_home="${assets_jdk_folder}"
fi
assets_dotnet_folder="${build_assets}/${assets_here}/dotnet-${assets_dotnet_version}"
assets_dotnet_command="${assets_dotnet_folder}/dotnet"
# Gradle is the one of the wrapper of the client of Kotlin : the version its sources are built with.
assets_gradle_properties="${root}/clients/kotlin/gradle/wrapper/gradle-wrapper.properties"
assets_gradle_url=""
assets_gradle_sum=""
if [ -f "${assets_gradle_properties}" ]; then
    assets_gradle_url="$(sed -n 's/^distributionUrl=//p' "${assets_gradle_properties}" | sed 's/\\:/:/g' | tr -d '\r')"
    assets_gradle_sum="$(sed -n 's/^distributionSha256Sum=//p' "${assets_gradle_properties}" | tr -d '\r')"
fi
# gradle-9.8.2-bin.zip : gradle-9.8.2
assets_gradle_name="$(basename "${assets_gradle_url:-gradle-unknown-bin.zip}" .zip)"
assets_gradle_name="${assets_gradle_name%-bin}"
assets_gradle_name="${assets_gradle_name%-all}"
assets_gradle_folder="${build_assets}/${assets_gradle_name}"
assets_gradle_command="${assets_gradle_folder}/bin/gradle"

# ---- Downloads
# assets_sum <256|512> <file> : the SHA checksum of the file.
assets_sum() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a "$1" "$2" | cut -d ' ' -f 1
    else
        "sha$1sum" "$2" | cut -d ' ' -f 1
    fi
}

# assets_download <url> <256|512> <checksum> : the archive in downloads/ (its path on stdout), its checksum checked. A
# download which fails or does not match is removed.
assets_download() {
    local url=$1 bits=$2 expected=$3 file part found
    file="${build_assets}/downloads/$(basename "${url}" | sed 's/%2B/+/g')"
    mkdir -p "${build_assets}/downloads" || return 1
    if [ -f "${file}" ] && [ "$(assets_sum "${bits}" "${file}")" = "${expected}" ]; then
        printf '%s\n' "${file}"
        return 0
    fi
    part="${file}.part.$$"
    echo "build assets : downloading ${url}" >&2
    if ! curl -fL --retry 3 --retry-delay 3 --connect-timeout 30 -sS -o "${part}" "${url}"; then
        rm -f "${part}"
        echo "build assets : ${url} could not be downloaded" >&2
        return 1
    fi
    found="$(assets_sum "${bits}" "${part}")"
    if [ "${found}" != "${expected}" ]; then
        rm -f "${part}"
        echo "build assets : ${url} is not the one expected (SHA-${bits} ${found}, not ${expected}) : removed" >&2
        return 1
    fi
    mv -f "${part}" "${file}" || return 1
    printf '%s\n' "${file}"
}

# assets_unpack <folder> <archive> <strip> : the archive (.tar.gz, or .zip with <strip> 1) unpacked into <folder>, the
# first <strip> levels of its paths left out. Unpacked beside it first, then moved there : a folder of the assets is
# never half unpacked. The archive goes once unpacked.
assets_unpack() {
    local folder=$1 archive=$2 strip=$3 work inner
    work="${folder}.unpacking.$$"
    rm -rf "${work}"
    mkdir -p "${work}" || return 1
    case "${archive}" in
        *.zip)
            if ! unzip -q "${archive}" -d "${work}"; then
                rm -rf "${work}"
                return 1
            fi
            # A zip has its top folder : what it holds becomes the folder.
            if [ "${strip}" = 1 ]; then
                inner="$(find "${work}" -mindepth 1 -maxdepth 1 -type d | head -1)"
                [ -n "${inner}" ] || { rm -rf "${work}"; return 1; }
                mv "${inner}" "${work}.inner" && rm -rf "${work}" && mv "${work}.inner" "${work}" || return 1
            fi
            ;;
        *)
            if ! tar -xzf "${archive}" -C "${work}" --strip-components="${strip}"; then
                rm -rf "${work}"
                return 1
            fi
            ;;
    esac
    # A folder left by an unpacking which stopped (no .ready) is replaced.
    rm -rf "${folder}"
    mv "${work}" "${folder}" || return 1
    rm -f "${archive}"
}

# ---- The tools : each returns 0 once its folder is ready, else says why (stderr) and returns 1
assets_python() {
    local line file sum
    if [ ! -x "${assets_python_command}" ] || [ ! -e "${assets_python_folder}/.ready" ]; then
        line="$(assets_python_archive "${assets_here}")" || { echo "build assets : no Python for ${assets_here}" >&2; return 1; }
        file="${line%% *}"
        sum="${line##* }"
        file="$(assets_download "https://github.com/astral-sh/python-build-standalone/releases/download/${assets_python_release}/${file/+/%2B}" 256 "${sum}")" \
            && assets_unpack "${assets_python_folder}" "${file}" 0 || return 1
    fi
    # The packages, installed again when their versions changed above.
    if [ "$(cat "${assets_python_folder}/.ready" 2>/dev/null)" != "${assets_python_packages}" ]; then
        rm -f "${assets_python_folder}/.ready"
        echo "build assets : ${assets_python_packages} into Python ${assets_python_version}" >&2
        # shellcheck disable=SC2086 # one package a word
        "${assets_python_command}" -m pip install --quiet --disable-pip-version-check --no-warn-script-location \
            --no-cache-dir ${assets_python_packages} >&2 || { echo "build assets : pip could not install ${assets_python_packages}" >&2; return 1; }
        "${assets_python_command}" -c 'import build, setuptools, wheel, twine' >&2 || return 1
        printf '%s' "${assets_python_packages}" >"${assets_python_folder}/.ready"
    fi
}

assets_jdk() {
    local line file sum
    if [ -x "${assets_java_home}/bin/java" ] && [ -e "${assets_jdk_folder}/.ready" ]; then
        return 0
    fi
    line="$(assets_jdk_archive "${assets_here}")" || { echo "build assets : no JDK for ${assets_here}" >&2; return 1; }
    file="${line%% *}"
    sum="${line##* }"
    file="$(assets_download "https://github.com/adoptium/temurin21-binaries/releases/download/${assets_jdk_release/+/%2B}/${file}" 256 "${sum}")" \
        && assets_unpack "${assets_jdk_folder}" "${file}" 1 || return 1
    "${assets_java_home}/bin/java" -version >/dev/null 2>&1 || { echo "build assets : the JDK of ${assets_jdk_folder} does not run" >&2; return 1; }
    touch "${assets_jdk_folder}/.ready"
}

assets_gradle() {
    local file
    if [ -x "${assets_gradle_command}" ] && [ -e "${assets_gradle_folder}/.ready" ]; then
        return 0
    fi
    [ -n "${assets_gradle_url}" ] && [ -n "${assets_gradle_sum}" ] \
        || { echo "build assets : ${assets_gradle_properties} names no Gradle (distributionUrl, distributionSha256Sum)" >&2; return 1; }
    file="$(assets_download "${assets_gradle_url}" 256 "${assets_gradle_sum}")" \
        && assets_unpack "${assets_gradle_folder}" "${file}" 1 || return 1
    chmod +x "${assets_gradle_command}" 2>/dev/null
    [ -x "${assets_gradle_command}" ] || { echo "build assets : no bin/gradle in ${assets_gradle_folder}" >&2; return 1; }
    touch "${assets_gradle_folder}/.ready"
}

assets_dotnet() {
    local line file sum
    assets_dotnet_environment
    if [ -x "${assets_dotnet_command}" ] && [ -e "${assets_dotnet_folder}/.ready" ]; then
        return 0
    fi
    line="$(assets_dotnet_archive "${assets_here}")" || { echo "build assets : no .NET SDK for ${assets_here}" >&2; return 1; }
    file="${line%% *}"
    sum="${line##* }"
    file="$(assets_download "https://builds.dotnet.microsoft.com/dotnet/Sdk/${assets_dotnet_version}/${file}" 512 "${sum}")" \
        && assets_unpack "${assets_dotnet_folder}" "${file}" 0 || return 1
    "${assets_dotnet_command}" --version >/dev/null 2>&1 || { echo "build assets : the .NET SDK of ${assets_dotnet_folder} does not run" >&2; return 1; }
    touch "${assets_dotnet_folder}/.ready"
}

# assets_dotnet_environment : the .NET SDK of the assets alone (no other SDK of this machine), quiet, without telemetry.
assets_dotnet_environment() {
    export DOTNET_ROOT="${assets_dotnet_folder}"
    export DOTNET_MULTILEVEL_LOOKUP=0
    export DOTNET_CLI_TELEMETRY_OPTOUT=1
    export DOTNET_NOLOGO=1
    export DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1
    export DOTNET_GENERATE_ASPNET_CERTIFICATE=false
}

# ---- Run alone : what is missing is downloaded, then what is there is said.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    set -uo pipefail
    tools="python,jdk,gradle,dotnet"
    for argument in "$@"; do
        case "${argument}" in
            --tools=*) tools="${argument#*=}" ;;
            -h | --help) sed -n '2,/^# ====/p' "$0"; exit 0 ;;
            *) echo "unknown argument : ${argument} (see --help)" >&2; exit 2 ;;
        esac
    done
    failed=""
    for tool in ${tools//,/ }; do
        case "${tool}" in
            python) assets_python && echo "✔ python : ${assets_python_command} ($("${assets_python_command}" --version 2>&1), ${assets_python_packages})" ;;
            jdk) assets_jdk && echo "✔ jdk : ${assets_java_home} ($("${assets_java_home}/bin/java" -version 2>&1 | head -1))" ;;
            gradle) assets_gradle && echo "✔ gradle : ${assets_gradle_command} (${assets_gradle_name})" ;;
            dotnet) assets_dotnet && echo "✔ dotnet : ${assets_dotnet_command} ($("${assets_dotnet_command}" --version 2>&1))" ;;
            *) echo "unknown tool : ${tool} (python, jdk, gradle, dotnet)" >&2; false ;;
        esac || failed="${failed:+${failed},}${tool}"
    done
    [ -z "${failed}" ] || { echo "✖ not ready : ${failed} (${build_assets})" >&2; exit 1; }
fi

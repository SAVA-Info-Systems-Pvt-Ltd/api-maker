# What the tests of scripts/test-all/run.sh are given : the folders of a run and the variables which turn each test on.
# Sourced. Everything a run builds or downloads stays in one folder, so a second run is quick (see README.md).

# Where this file is, whatever sources it : bash says it in BASH_SOURCE, zsh in %x. Without it the folders were taken
# from the folder the shell was in, and a build of zsh went to a target folder out of the repository.
AM_ALL_SOURCE="${BASH_SOURCE[0]:-${(%):-%x}}"
AM_ALL_HERE="$(cd "$(dirname "$AM_ALL_SOURCE")" && pwd)"
export BE="$(cd "$AM_ALL_HERE/../.." && pwd)"
if [ ! -f "$BE/scripts/test-all/env.sh" ]; then
    echo "env.sh : the repository is not found from $AM_ALL_SOURCE ; source it with its path" >&2
    return 1 2>/dev/null || exit 1
fi
# AM_TEST_ALL_FOLDER : another folder of a run. The default target/ of the repository belongs to the server of development.
export WORK="${AM_TEST_ALL_FOLDER:-$BE/target/test-all}"
export LOGS="$WORK/logs" TARGET="$WORK/t" TOOLS="$WORK/tools"
export SANDBOX_CORE="$WORK/sandbox"

# LLVM : the tests of am-core and am-server abort under the cranelift code generator of the dev profile.
export CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm

# The services of services.sh.
export AM_TEST_MONGODB='mongodb://127.0.0.1:27197/am_test_all?replicaSet=rs0&directConnection=true'
export AM_TEST_MONGODB_LOGINS='mongodb://root:scratch@127.0.0.1:27198/?directConnection=true'
export AM_TEST_REDIS=127.0.0.1:6497
export AM_TEST_MYSQL='mysql://root:scratch@127.0.0.1:33417'
export AM_TEST_MARIADB='mysql://root:scratch@127.0.0.1:33418'
export AM_TEST_POSTGRESQL='postgres://postgres:scratch@127.0.0.1:54417/postgres'
# A PostgreSQL of Supabase's own image : what Supabase answers is compared on it. A test which misses it fails.
export AM_TEST_SUPABASE_DB='postgresql://postgres:postgres@127.0.0.1:54419/postgres'
# Tests which start containers of their own.
export AM_TEST_DOCKER=1

# What runs in Docker, and what the registry of npm answers.
export AM_TEST_SANDBOX_DOCKER=1 AM_TEST_LANGUAGES_IN_DOCKER=1 AM_TEST_SANDBOX_NPM=1

# Deno, which the Edge Functions run on when they are processes of this machine : the one of the PATH, else the newest one an
# engine of API Maker downloaded here. Without one those tests say so and do nothing ; the ones in Docker run all the same.
if ! command -v deno >/dev/null 2>&1; then
    AM_ALL_DENO="$(find "$HOME/Library/Caches/api_maker/deno" "${XDG_CACHE_HOME:-$HOME/.cache}/api_maker/deno" \
        -maxdepth 2 -name deno -type f 2>/dev/null | sort -V | tail -1)"
    [ -n "$AM_ALL_DENO" ] && export PATH="$(dirname "$AM_ALL_DENO"):$PATH"
fi
# The model of the embeddings of `Supabase.ai` (67 MB, downloaded once) is kept there, with the packages which run it.
export AM_TEST_SUPABASE_AI="${AM_TEST_SUPABASE_AI:-${XDG_CACHE_HOME:-$HOME/.cache}/am-test-all/supabase-ai}"

# The agents of this tree : the cores of the sandboxes (Linux) and of the native runners (this machine).
export AM_TEST_SANDBOX_CORE="$SANDBOX_CORE" AM_SANDBOX_CORE="$SANDBOX_CORE"
export AM_TEST_NATIVE_CORE="$TARGET/fast" AM_NATIVE_CORE="$TARGET/fast"
export AM_TOOLS_PROGRAM="$TARGET/debug/am_tools"

# The first two digits of the ports of the comparison with Supabase (tools/supabase_compat/place.mjs) : its containers, and the
# images below, are named after them. Another checkout which runs it at the same time has other ones.
export AM_COMPAT_PORTS="${AM_COMPAT_PORTS:-22}"

# The images of the sandboxes of a run : a scratch server removes the images it does not know of the name it has.
export am__sandbox__imageName__sandboxNode="am/sandbox-test-all$([ "$AM_COMPAT_PORTS" = 21 ] || echo "-$AM_COMPAT_PORTS")-node"

mkdir -p "$LOGS" "$TOOLS"

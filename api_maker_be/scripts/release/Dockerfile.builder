# The machine the releases are built on (scripts/release/build.sh).
#
# Ubuntu 22.04 : glibc 2.35, so the server runs on Ubuntu 22.04 and every newer release (a binary asks for the glibc it
# was linked against, or a newer one). Builds for x86_64 and aarch64 from either machine : the compiler of the other one
# is installed next to the native one, and the agent of the sandboxes is linked statically with musl by rust-lld. The
# server for Windows (x86_64-pc-windows-gnu) is cross-compiled here too, with MinGW-w64.
#
# build.sh names the image after the Rust it holds and this file : a change here makes a builder of its own.
FROM ubuntu:22.04

ARG RUST_VERSION
# RUSTUP_TOOLCHAIN wins over rust-toolchain.toml of the repository : the toolchain of this image, with its targets.
ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_TOOLCHAIN=${RUST_VERSION} \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

# nasm : the SIMD of MozJPEG on x86_64 (crates/am-images) ; without it the JPEG of the images of SSR websites is the
# same, written slower. It assembles for x86_64 from either machine, for Linux and for Windows. perl runs
# scripts/release/lto_places.pl, procps (ps) lets scripts/release/jobs.sh stop the builds of a failed release. The
# compilers of MinGW-w64 with the threads of Windows (-win32) : a program which needs no DLL of MinGW
# (libwinpthread-1.dll), and their binutils, whose dlltool Rust links the libraries of Windows with.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl build-essential cmake pkg-config perl clang \
       binutils file nasm procps gcc-mingw-w64-x86-64-win32 g++-mingw-w64-x86-64-win32 binutils-mingw-w64-x86-64 \
    && case "$(uname -m)" in \
         aarch64) apt-get install -y --no-install-recommends gcc-x86-64-linux-gnu g++-x86-64-linux-gnu libc6-dev-amd64-cross binutils-x86-64-linux-gnu ;; \
         x86_64) apt-get install -y --no-install-recommends gcc-aarch64-linux-gnu g++-aarch64-linux-gnu libc6-dev-arm64-cross binutils-aarch64-linux-gnu ;; \
       esac \
    && rm -rf /var/lib/apt/lists/*

RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}" \
    && rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
       x86_64-pc-windows-gnu \
    && rustup component add llvm-tools \
    && rustc --version

# The linkers of every target : the gcc of each architecture for the server, rust-lld for the static agent.
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CXX_x86_64_unknown_linux_gnu=x86_64-linux-gnu-g++ \
    AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
    AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
    CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
    CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++ \
    AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar

# The headers of MinGW-w64 in Ubuntu 22.04 (8.0) name Windows XP by default, and lack a code of error mimalloc reads
# (winerror.h of newer ones has it) : the C code for Windows is compiled for Windows 10, the oldest one Rust builds for,
# and is given that code.
ENV CFLAGS_x86_64_pc_windows_gnu="-D_WIN32_WINNT=0x0A00 -DERROR_COMMITMENT_MINIMUM=635" \
    CXXFLAGS_x86_64_pc_windows_gnu="-D_WIN32_WINNT=0x0A00 -DERROR_COMMITMENT_MINIMUM=635"

# The native gcc of the machine has no prefix in some images : name it the way the variables above do.
RUN for arch in x86_64 aarch64; do \
      for tool in gcc g++ ar; do \
        if ! command -v "$arch-linux-gnu-$tool" >/dev/null && [ "$(uname -m)" = "$arch" ]; then ln -s "$(command -v $tool)" "/usr/local/bin/$arch-linux-gnu-$tool"; fi; \
      done; \
    done

WORKDIR /src

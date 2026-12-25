//! The languages the native code of the accounts runs with, and the systems and processors their builds are for.
//!
//! A language is a runtime of API Maker (`node`, `bun`, `deno`) : the program its runner is started with, the oldest version
//! API Maker runs code on, who publishes its builds, and where the programs of a build are once it is unpacked
//! ([`Layout`]).

use std::fmt;

use am_sandbox::Family;

/// A system the builds of the languages are made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    /// Linux, with the C library of GNU.
    Linux,
    /// macOS.
    Mac,
    /// Windows.
    Windows,
}

/// A processor the builds of the languages are made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    /// x86-64.
    X64,
    /// 64-bit ARM.
    Arm64,
}

/// A system and a processor : what a build of a language is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Platform {
    /// The system.
    pub os: Os,
    /// The processor.
    pub arch: Arch,
}

impl Platform {
    /// The platform of this machine. `None` on a system or a processor no language publishes builds for.
    #[must_use]
    pub fn this() -> Option<Self> {
        Self::of(std::env::consts::OS, std::env::consts::ARCH)
    }

    /// A platform as Rust names its system and its processor (`std::env::consts`).
    #[must_use]
    pub fn of(os: &str, arch: &str) -> Option<Self> {
        let os = match os {
            "linux" => Os::Linux,
            "macos" => Os::Mac,
            "windows" => Os::Windows,
            _ => return None,
        };
        let arch = match arch {
            "x86_64" => Arch::X64,
            "aarch64" => Arch::Arm64,
            _ => return None,
        };
        Some(Self { os, arch })
    }

    /// A platform as [`Platform::name`] names it.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let (os, arch) = name.split_once('-')?;
        let os = match os {
            "linux" => Os::Linux,
            "darwin" => Os::Mac,
            "windows" => Os::Windows,
            _ => return None,
        };
        let arch = match arch {
            "x64" => Arch::X64,
            "arm64" => Arch::Arm64,
            _ => return None,
        };
        Some(Self { os, arch })
    }

    /// The system as most publishers name it : `linux`, `darwin`, `windows`.
    #[must_use]
    pub fn os_name(self) -> &'static str {
        match self.os {
            Os::Linux => "linux",
            Os::Mac => "darwin",
            Os::Windows => "windows",
        }
    }

    /// The processor as Node.js names it : `x64`, `arm64`.
    #[must_use]
    pub fn arch_name(self) -> &'static str {
        match self.arch {
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
        }
    }

    /// Whether it is Windows.
    #[must_use]
    pub fn is_windows(self) -> bool {
        self.os == Os::Windows
    }

    /// A program of a name as the system names it : `node.exe` on Windows, `node` elsewhere.
    #[must_use]
    pub fn exe(self, name: &str) -> String {
        if self.is_windows() { format!("{name}.exe") } else { name.to_owned() }
    }
}

impl fmt::Display for Platform {
    /// `linux-x64`, `darwin-arm64`, `windows-x64` : the name of the folder of its builds.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.os_name(), self.arch_name())
    }
}

/// A language, as the native code of the accounts runs with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// The runtime of API Maker it is (`node`).
    pub id: &'static str,
    /// What a person calls it (`Node.js`).
    pub name: &'static str,
    /// The family of languages of the code it runs.
    pub family: Family,
    /// What it is : `runtime`.
    pub what: &'static str,
    /// The program its runner is started with, found in its folders or on the PATH of the server.
    pub program: &'static str,
    /// The oldest version API Maker runs code on : an older one is neither offered nor installed.
    pub oldest: &'static str,
    /// The line the sandboxes of API Maker run when the settings name none ([`am_sandbox::Runtime::default_version`]) :
    /// its newest release is the one recommended. Empty : the newest release.
    pub recommended: &'static str,
    /// Who publishes the builds which are installed : `nodejs.org`.
    pub from: &'static str,
    /// Its site.
    pub homepage: &'static str,
    /// Where the packages of the code come from with it, in the words of a person.
    pub packages: &'static str,
}

/// Every language, in the order the Sandbox Settings list their families.
pub const LANGUAGES: [Language; 3] = [
    Language {
        id: "node",
        name: "Node.js",
        family: Family::JavaScript,
        what: "runtime",
        program: "node",
        oldest: "20",
        recommended: "24",
        from: "nodejs.org",
        homepage: "https://nodejs.org",
        packages: "npm installs the packages of the Sandbox Settings with this Node.js",
    },
    Language {
        id: "bun",
        name: "Bun",
        family: Family::JavaScript,
        what: "runtime",
        program: "bun",
        oldest: "1.0",
        recommended: "",
        from: "github.com/oven-sh/bun",
        homepage: "https://bun.sh",
        packages: "bun add installs the packages of the Sandbox Settings with this Bun",
    },
    Language {
        id: "deno",
        name: "Deno",
        family: Family::JavaScript,
        what: "runtime",
        program: "deno",
        oldest: "2.6.8",
        recommended: "2.9",
        from: "github.com/denoland/deno",
        homepage: "https://deno.com",
        packages: "deno install installs the packages of the Sandbox Settings with this Deno, of npm and of JSR",
    },
];

/// The language of a runtime.
#[must_use]
pub fn get(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.id == id)
}

/// Where the programs of an installed build are, below its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The folders put first on the PATH of its runner (`""` : the folder itself), the first first.
    pub bins: Vec<String>,
    /// The program run to check the build, below its folder.
    pub exe: String,
}

/// Where the programs of a build of a language are on a platform, below its folder.
#[must_use]
pub fn layout(id: &str, platform: Platform) -> Layout {
    let plain = |bin: &str, exe: String| Layout { bins: vec![bin.to_owned()], exe };
    match id {
        "node" if platform.is_windows() => plain("", "node.exe".to_owned()),
        "node" => plain("bin", "bin/node".to_owned()),
        "deno" => plain("", platform.exe("deno")),
        _ => plain("", platform.exe("bun")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_runtime_of_api_maker_is_a_language_of_the_native_code() {
        let runtimes = am_sandbox::Runtimes::built_in();
        let ids: Vec<&str> = LANGUAGES.iter().map(|language| language.id).collect();
        let names: Vec<&str> = runtimes.all().iter().map(|runtime| runtime.name()).collect();
        assert_eq!(ids, names);
        for language in LANGUAGES {
            let runtime = runtimes.get(language.id).expect("a runtime");
            assert_eq!(runtime.family(), language.family);
            // The program the runner is started with, or the one its script starts.
            assert_eq!(runtime.native_program(), language.program, "{}", language.id);
            assert!(super::super::version::is_valid(language.oldest) || language.oldest.contains('.'));
            assert_eq!(get(language.id), Some(&language));
        }
        assert_eq!(get("tinygo"), None);
    }

    #[test]
    fn a_platform_is_named_as_the_folders_of_its_builds() {
        for name in ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "windows-x64", "windows-arm64"] {
            assert_eq!(Platform::parse(name).map(|platform| platform.to_string()).as_deref(), Some(name));
        }
        assert_eq!(Platform::parse("freebsd-x64"), None);
        assert_eq!(Platform::of("macos", "aarch64"), Platform::parse("darwin-arm64"));
        assert_eq!(Platform::of("linux", "riscv64"), None);
        assert!(Platform::this().is_some(), "the machines API Maker runs on");
    }

    #[test]
    fn the_programs_of_a_build_are_where_its_publisher_puts_them() {
        let mac = Platform::parse("darwin-arm64").expect("a platform");
        let linux = Platform::parse("linux-x64").expect("a platform");
        let windows = Platform::parse("windows-x64").expect("a platform");
        assert_eq!(layout("node", linux).exe, "bin/node");
        assert_eq!(layout("node", windows).exe, "node.exe");
        assert_eq!(layout("bun", mac).exe, "bun");
        assert_eq!(layout("bun", windows).exe, "bun.exe");
        assert_eq!(
            (layout("deno", linux).exe, layout("deno", windows).exe),
            ("deno".to_owned(), "deno.exe".to_owned())
        );
    }
}

//! The machine this process runs on, as the `os` module of Node.js describes it : its name, its system, its
//! processors, its memory. The Node.js backend shows them on the page of the servers of an installation
//! (`getDetailedSystemInfoObject`), and sizes the heap of a sandbox from them.
//!
//! What does not change while the process lives is read once. Linux is read from `/proc`, macOS from `sysctl`,
//! `vm_stat`, `uname` and `ps` (what `libuv` reads through system calls, which are not made here). Elsewhere a
//! value which can not be read is `None`.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// One mebibyte.
pub const MB: u64 = 1024 * 1024;

/// What does not change while the process lives.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `os.hostname()`
    pub host_name: String,
    /// `os.platform()` : `linux`, `darwin`, `win32`...
    pub platform: &'static str,
    /// `os.type()` : `Linux`, `Darwin`, `Windows_NT`...
    pub os_type: &'static str,
    /// `os.release()`
    pub os_release: String,
    /// `os.version()`
    pub os_version: String,
    /// `os.homedir()`
    pub home_dir: String,
    /// `os.tmpdir()`
    pub temp_dir: String,
    /// `os.cpus().length`
    pub cpu_count: u64,
    /// The model of the first processor and its speed in MHz, as `os.cpus()[0]` gives them.
    pub cpu_model: String,
    /// `os.totalmem()`, in bytes.
    pub total_memory: u64,
}

/// The facts of this machine, read on first use.
pub fn facts() -> &'static Facts {
    static FACTS: OnceLock<Facts> = OnceLock::new();
    FACTS.get_or_init(read_facts)
}

fn read_facts() -> Facts {
    let platform = platform();
    let linux = platform == "linux";
    let mac = platform == "darwin";
    let first_line = |text: String| text.lines().next().unwrap_or_default().trim().to_owned();
    let host_name = if linux { file("/proc/sys/kernel/hostname") } else { output("hostname", &[]) };
    let (os_release, os_version) = if linux {
        (file("/proc/sys/kernel/osrelease"), file("/proc/sys/kernel/version"))
    } else {
        (output("uname", &["-r"]), output("uname", &["-v"]))
    };
    let home_dir = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    let temp = std::env::temp_dir().display().to_string();
    let temp_dir = if temp.len() > 1 { temp.trim_end_matches(['/', '\\']).to_owned() } else { temp };
    let parallelism = std::thread::available_parallelism().map_or(1, |count| count.get() as u64);
    let (cpu_count, cpu_model, total_memory) = if linux {
        let cpuinfo = file("/proc/cpuinfo");
        let count = cpuinfo.lines().filter(|line| line.starts_with("processor")).count() as u64;
        let field = |name: &str| {
            cpuinfo
                .lines()
                .find(|line| line.split(':').next().is_some_and(|key| key.trim() == name))
                .and_then(|line| line.split_once(':'))
                .map(|(_, value)| value.trim().to_owned())
        };
        let model = field("model name").or_else(|| field("Model")).unwrap_or_default();
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a speed in MHz")]
        let speed = field("cpu MHz").and_then(|speed| speed.parse::<f64>().ok()).map_or(0, |speed| speed as u64);
        let total = meminfo_kb(&file("/proc/meminfo"), "MemTotal").map_or(0, |kb| kb * 1024);
        (if count > 0 { count } else { parallelism }, cpu_model_of(&model, speed), total)
    } else if mac {
        let count = output("sysctl", &["-n", "hw.logicalcpu"]).parse().unwrap_or(parallelism);
        let model = output("sysctl", &["-n", "machdep.cpu.brand_string"]);
        // Apple gives no frequency for its own processors : `libuv` says 2400 MHz then.
        let speed = output("sysctl", &["-n", "hw.cpufrequency"])
            .parse::<u64>()
            .ok()
            .filter(|hz| *hz > 0)
            .map_or(2400, |hz| hz / 1_000_000);
        let total = output("sysctl", &["-n", "hw.memsize"]).parse().unwrap_or(0);
        (count, cpu_model_of(&model, speed), total)
    } else {
        (parallelism, String::new(), 0)
    };
    Facts {
        host_name: first_line(host_name),
        platform,
        os_type: os_type(platform),
        os_release: first_line(os_release),
        os_version: first_line(os_version),
        home_dir,
        temp_dir,
        cpu_count,
        cpu_model,
        total_memory,
    }
}

/// The model of a processor and its speed in MHz as `os.cpus()[0]` gives them, `<model>, <speed>` ; what the
/// machine does not tell is left out (Linux on arm64 has neither in /proc/cpuinfo : the page said "· , 0").
fn cpu_model_of(model: &str, speed: u64) -> String {
    match (model.is_empty(), speed) {
        (true, _) => String::new(),
        (false, 0) => model.to_owned(),
        (false, speed) => format!("{model}, {speed}"),
    }
}

/// `os.platform()` of this build.
fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

/// `os.type()` of a platform.
fn os_type(platform: &str) -> &'static str {
    match platform {
        "darwin" => "Darwin",
        "win32" => "Windows_NT",
        "linux" => "Linux",
        "freebsd" => "FreeBSD",
        "openbsd" => "OpenBSD",
        "aix" => "AIX",
        "sunos" => "SunOS",
        _ => "",
    }
}

/// The memory a program can still have, in bytes : `MemAvailable` on Linux, the free, speculative and inactive pages
/// on macOS ([`darwin_available`]).
#[must_use]
pub fn free_memory() -> Option<u64> {
    match platform() {
        "linux" => meminfo_kb(&file("/proc/meminfo"), "MemAvailable").map(|kb| kb * 1024),
        "darwin" => darwin_available(&output("vm_stat", &[])),
        _ => None,
    }
}

/// The available memory of macOS from the text of `vm_stat` : the free and speculative pages, and the inactive ones,
/// which macOS hands to a program at once (as `psutil` counts it). The free pages alone (Node's `os.freemem()`) are a
/// few hundred MB on a Mac at work, whose file cache keeps the rest : the memory alert of the servers said 97 % used
/// while macOS said 80 % free.
fn darwin_available(vm_stat: &str) -> Option<u64> {
    let size = vm_stat
        .split("page size of ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|size| size.parse::<u64>().ok())?;
    let count = |name: &str| {
        vm_stat
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split(':').nth(1))
            .and_then(|count| count.trim().trim_end_matches('.').parse::<u64>().ok())
    };
    Some((count("Pages free")? + count("Pages speculative").unwrap_or(0) + count("Pages inactive").unwrap_or(0)) * size)
}

/// `os.uptime()`, in seconds.
#[must_use]
pub fn up_time() -> Option<u64> {
    match platform() {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "seconds since the start")]
        "linux" => file("/proc/uptime").split_whitespace().next()?.parse::<f64>().ok().map(|seconds| seconds as u64),
        "darwin" => {
            // `{ sec = 1789177371, usec = 47506 } Sat Sep 12 07:12:51 2026`
            let boot = output("sysctl", &["-n", "kern.boottime"]);
            let started = boot
                .split("sec = ")
                .nth(1)?
                .split(|letter: char| !letter.is_ascii_digit())
                .next()?
                .parse::<u64>()
                .ok()?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            now.checked_sub(started)
        }
        _ => None,
    }
}

/// The memory of this process in use (its resident set), in bytes.
#[must_use]
pub fn resident_memory() -> Option<u64> {
    match platform() {
        "linux" => file("/proc/self/status")
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb * 1024),
        "darwin" => output("ps", &["-o", "rss=", "-p", &std::process::id().to_string()])
            .trim()
            .parse::<u64>()
            .ok()
            .map(|kb| kb * 1024),
        _ => None,
    }
}

/// The swap space of the machine and what of it is used, in MB. Linux only, as the Node.js backend reads it.
#[must_use]
pub fn swap_mb() -> (Option<u64>, Option<u64>) {
    if platform() != "linux" {
        return (None, None);
    }
    let meminfo = file("/proc/meminfo");
    let total = meminfo_kb(&meminfo, "SwapTotal");
    let free = meminfo_kb(&meminfo, "SwapFree");
    let mb = |kb: u64| (kb + 512) / 1024;
    (total.map(mb), total.zip(free).map(|(total, free)| mb(total.saturating_sub(free))))
}

/// The load of the machine over the last minute (`os.loadavg()[0]`).
#[must_use]
pub fn load_average() -> Option<f64> {
    let text = match platform() {
        "linux" => file("/proc/loadavg"),
        // `{ 2.34 2.10 1.98 }`
        "darwin" => output("sysctl", &["-n", "vm.loadavg"]),
        _ => return None,
    };
    text.trim_start_matches(['{', ' ']).split_whitespace().next()?.parse().ok()
}

/// The size of the file system which holds a folder and what of it is free for a program, in MB
/// (`fs.statfs` : `blocks` and `bavail`), as `df` gives them.
#[must_use]
pub fn disk_mb(folder: &Path) -> Option<(u64, u64)> {
    let printed = output("df", &["-k", &folder.display().to_string()]);
    // `Filesystem 1024-blocks Used Available Capacity ...` then the line of the file system, which a long name
    // can push to the next line.
    let numbers: Vec<u64> =
        printed.lines().skip(1).flat_map(str::split_whitespace).filter_map(|word| word.parse().ok()).collect();
    let (total_kb, available_kb) = (*numbers.first()?, *numbers.get(2)?);
    Some(((total_kb + 512) / 1024, (available_kb + 512) / 1024))
}

/// The heap a sandbox of Node.js gets, in MB (`getNodejsMaxOldSpaceValueForSandbox`) : the setting, else the
/// memory of one processor of the machine, 2500 at the least.
#[must_use]
pub fn sandbox_max_old_space_mb(setting: Option<u64>) -> u64 {
    if let Some(setting) = setting.filter(|setting| *setting > 0) {
        return setting;
    }
    let facts = facts();
    let per_cpu = facts.total_memory.div_ceil(facts.cpu_count.max(1));
    per_cpu.div_ceil(MB).max(2500)
}

/// "N Hour(s) M minute(s) and S second(s)" (`formatUpTime`). The hours wrap at 60, as they do there.
#[must_use]
pub fn format_up_time(seconds: u64) -> String {
    format!("{} Hour(s) {} minute(s) and {} second(s)", (seconds / 3600) % 60, (seconds / 60) % 60, seconds % 60)
}

/// A number of kB of `/proc/meminfo` (`MemTotal:   16318876 kB`).
fn meminfo_kb(meminfo: &str, label: &str) -> Option<u64> {
    meminfo
        .lines()
        .find(|line| line.split(':').next() == Some(label))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|kb| kb.parse().ok())
}

/// A file of the system, empty when it can not be read.
fn file(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// What a program of the system prints, empty when it can not be run.
fn output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|done| done.status.success())
        .map(|done| String::from_utf8_lossy(&done.stdout).trim().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_processor_is_named_with_what_the_machine_tells_of_it() {
        assert_eq!(cpu_model_of("AMD EPYC 7713 64-Core Processor", 2000), "AMD EPYC 7713 64-Core Processor, 2000");
        assert_eq!(cpu_model_of("Apple M1 Pro", 0), "Apple M1 Pro", "no speed : the model alone");
        assert_eq!(cpu_model_of("", 0), "", "neither (arm64 Linux) : nothing, the page shows the count alone");
        assert_eq!(cpu_model_of("", 2400), "", "a speed without a model says nothing");
    }

    #[test]
    fn up_time_is_written_as_the_node_backend_writes_it() {
        assert_eq!(format_up_time(0), "0 Hour(s) 0 minute(s) and 0 second(s)");
        assert_eq!(format_up_time(3 * 3600 + 25 * 60 + 7), "3 Hour(s) 25 minute(s) and 7 second(s)");
        assert_eq!(format_up_time(61 * 3600 + 5), "1 Hour(s) 0 minute(s) and 5 second(s)", "the hours wrap at 60");
    }

    #[test]
    fn the_heap_of_a_sandbox_is_the_setting_or_the_memory_of_one_processor() {
        assert_eq!(sandbox_max_old_space_mb(Some(3000)), 3000);
        let facts = facts();
        let computed = sandbox_max_old_space_mb(None);
        assert!(computed >= 2500);
        if facts.total_memory > 0 {
            assert_eq!(computed, facts.total_memory.div_ceil(facts.cpu_count.max(1)).div_ceil(MB).max(2500));
        }
        assert_eq!(sandbox_max_old_space_mb(Some(0)), computed, "0 is no setting");
    }

    #[test]
    fn meminfo_numbers_are_read_by_their_label() {
        let meminfo = "MemTotal:       16318876 kB\nMemAvailable:    8000000 kB\nSwapTotal:       2097148 kB\nSwapFree:        1048576 kB\n";
        assert_eq!(meminfo_kb(meminfo, "MemTotal"), Some(16_318_876));
        assert_eq!(meminfo_kb(meminfo, "SwapFree"), Some(1_048_576));
        assert_eq!(meminfo_kb(meminfo, "Mem"), None);
    }

    #[test]
    fn the_load_and_the_disk_are_read() {
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            assert!(load_average().is_some_and(|load| load >= 0.0));
            let (total, free) = disk_mb(&std::env::temp_dir()).expect("df answers");
            assert!(total > 0 && free <= total);
        }
    }

    #[test]
    fn the_available_memory_of_macos_counts_the_inactive_pages() {
        let vm_stat = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
                       Pages free:                              130480.\n\
                       Pages active:                            886341.\n\
                       Pages inactive:                          881367.\n\
                       Pages speculative:                         4189.\n\
                       Pages wired down:                        150000.\n";
        assert_eq!(darwin_available(vm_stat), Some((130_480 + 4_189 + 881_367) * 16_384));
        assert_eq!(darwin_available("Pages free: 10."), None, "no page size");
        assert_eq!(darwin_available("(page size of 4096 bytes)\nPages free: 10."), Some(40_960));
    }

    #[test]
    fn the_machine_is_described() {
        let facts = facts();
        assert!(facts.cpu_count >= 1);
        assert!(!facts.platform.is_empty());
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            assert!(!facts.host_name.is_empty());
            assert!(facts.total_memory > 0);
            assert!(free_memory().is_some_and(|free| free <= facts.total_memory));
            assert!(up_time().is_some());
            assert!(resident_memory().is_some_and(|rss| rss > 0));
        }
    }
}

#!/usr/bin/env perl
# The rustc of the release builds : compile_linux.sh (in Docker) and build_macos.sh name it in RUSTC_WRAPPER. Every
# compilation is rustc itself, except the ones which take gigabytes of memory : the ones which run an LTO (the last
# step of the server and of each library : a fat one, minutes on one core ; the thin one of a server of Linux,
# AM_RELEASE_LTO below, on several), and the compilation
# of a crate of AM_RELEASE_HEAVY_CRATES (am_core : minutes and gigabytes too ; every build of a
# machine compiles it, six at once in the container, which killed them all for its memory). Such a one first takes one
# of the AM_RELEASE_LTO_PLACES places of the folder AM_RELEASE_LTO_LOCKS, so that the builds which run at once never
# hold more of them than the memory of the machine takes. The first one which waits takes the turn, and the ones
# after it wait for that turn : one which needs much is not passed by the ones which need little. While it waits,
# its token of the jobserver of cargo (CARGO_MAKEFLAGS) is given back, so that the other compilations go on in its
# stead ; it takes one again before it starts. It says when it starts, and when it ends how long it ran, how long it
# waited, and the most memory it held.
#
# The places count them, not their memory, and the same one does not take the same memory everywhere : on arm64 the
# fat LTO of am_pyo3 held 8.6 GB where it holds 4.1 GB on x64, and two of them at once were more than the 12 GB of the
# container (2026-10-21). With AM_RELEASE_LTO_MEMORY (GB, compile_linux.sh : the memory of the container less 2 GB),
# each one also takes as many GB of it as it held the last time and a tenth more (2 GB more for a crate of which only
# what changed is compiled), which AM_RELEASE_LTO_PEAKS (a folder) keeps for each of them : <kind>.<crate>.<target>. The
# first time on a platform, what the same one held on another platform (the folders next to that one : /target/<volume>/peaks),
# and where none was built yet what it held in the releases before (%first below). One which is killed all the same (SIGKILL :
# the memory of the container, or of the machine, was not enough) runs once more, alone : all the places and all the
# memory, as soon as the ones which run ended.
#
# The board of release.sh (scripts/release/board.py) reads each of them from a file of AM_RELEASE_PROGRESS named after
# the build (AM_RELEASE_JOB) and the crate (<job>.lto.<crate> for a link, <job>.heavy.<crate> for a compilation), which
# this script rewrites whole as it goes : `waits <since>`, `runs <since> <GB at most>` (every 5 seconds), `ended
# <since> <seconds> <GB at most> <seconds waited>`. Not the lines of stderr : cargo keeps what rustc printed and prints
# it again when the crate is fresh, and nothing runs then.
#
# A place (and half a GB) is a lock (flock) on a file of the folder : the system lets it go when the compilation ends,
# however it ends.
use strict;
use warnings;
use Fcntl qw(:flock);
use File::Path qw(remove_tree);
use POSIX qw(O_RDWR WNOHANG);
use Time::HiRes qw(sleep time);

my @rustc = @ARGV;
die "the rustc of the release builds : RUSTC_WRAPPER=$0 cargo build …\n" unless @rustc;
# What a build adds for the crates of its target (AM_RELEASE_RUSTC_FLAGS : the profile of the server, scripts/release/pgo.sh).
# Here and not in RUSTFLAGS : the crate `cc` reads those in the build scripts and hands them to clang, which writes and
# reads other profiles than rustc, and the C code of mimalloc then stops the program when it starts.
if (($ENV{AM_RELEASE_RUSTC_FLAGS} // '') ne '' && grep { $_ eq '--target' } @rustc) {
    push @rustc, split ' ', $ENV{AM_RELEASE_RUSTC_FLAGS};
}
# The same for the programs alone, not the libraries (AM_RELEASE_PROGRAM_FLAGS : what build_macos.sh tells the linker).
if (($ENV{AM_RELEASE_PROGRAM_FLAGS} // '') ne '' && grep({ $_ eq '--target' } @rustc)
    && grep { $rustc[$_] eq '--crate-type' && ($rustc[$_ + 1] // '') eq 'bin' } 1 .. $#rustc) {
    push @rustc, split ' ', $ENV{AM_RELEASE_PROGRAM_FLAGS};
}
# The LTO a build asks for its link (AM_RELEASE_LTO : thin or fat), in place of the one of its cargo profile : the
# crate cargo links (`-C lto=…`) gets it, the others are compiled as before. Invisible to cargo, as the flags above : a
# build which changes it needs a target folder of its own, or cargo takes the program linked the other way for fresh.
# compile_linux.sh gives `thin` to the servers of Linux built with the profile of their runs : one fat LTO of those took
# 36 min (x64) and 58 min (arm64, 15.9 GB), its thin LTO 2 min (3.9 and 6.1 GB, 2 Dec 2026). The other crates of the
# build are the same either way (cargo compiles them for the LTO of the crate it links, fat or thin, with
# `-C linker-plugin-lto`), so their names stay the ones the profile knows.
my $lto = $ENV{AM_RELEASE_LTO} // '';
die "AM_RELEASE_LTO : thin or fat, not $lto\n" unless $lto =~ /^(?:|thin|fat)$/;
my $lto_on = qr/^lto(?:=(?:fat|thin|true|yes|on|y))?$/;
if ($lto ne '' && grep { $_ eq '--target' } @rustc) {
    for my $index (1 .. $#rustc) {
        if ($rustc[$index] eq '-C' && ($rustc[$index + 1] // '') =~ $lto_on) {
            $rustc[$index + 1] = "lto=$lto";
        } elsif ($rustc[$index] =~ /^-C(.+)$/ && $1 =~ $lto_on) {
            $rustc[$index] = "-Clto=$lto";
        }
    }
}
# The folder where rustc keeps the state of a crate it compiles incrementally (`-C incremental=<folder>` : the crates of
# API Maker with the profile quick) ; '' for every other one.
my ($state) = map { /^(?:-C)?incremental=(.+)$/ ? $1 : () } @rustc;
$state //= '';
# The symbols of such a crate have short names (`hashed`) : the long ones, with every type of a generic function in them,
# were a third of the objects of am_core (47 of 130 MB), to write, to copy and to link, and the programs are stripped of
# them. rustc does not promise that option yet, so it wants RUSTC_BOOTSTRAP for it.
# Never -Zincremental-ignore-spans here, which leaves what only moved in its file alone : rustc 1.100 falls with it when a
# structure with a derive of serde changes, or when a file got shorter, and the whole crate is compiled anew.
my @incrementally = qw(-Zunstable-options -Csymbol-mangling-version=hashed);
if ($state ne '') {
    push @rustc, @incrementally;
    $ENV{RUSTC_BOOTSTRAP} = 1;
}
my $folder = $ENV{AM_RELEASE_LTO_LOCKS} // '';
my $places = $ENV{AM_RELEASE_LTO_PLACES} // 0;
my $memory = int($ENV{AM_RELEASE_LTO_MEMORY} || 0);
$memory = 0 if $memory < 0;
my $peaks = $ENV{AM_RELEASE_LTO_PEAKS} // '';

# `-C lto=fat` (lto = "fat"), `-C lto` (lto = true), `-C lto=thin` : what cargo gives the crate it links (or
# AM_RELEASE_LTO above). The LTO it runs : thin, fat, or '' (none : the crate is compiled).
sub lto_of {
    for my $index (1 .. $#rustc) {
        my $flag = $rustc[$index] eq '-C' ? ($rustc[$index + 1] // '') : $rustc[$index] =~ /^-C(.+)$/ ? $1 : '';
        return $flag eq 'lto=thin' ? 'thin' : 'fat' if $flag =~ $lto_on;
    }
    return '';
}
sub runs_lto { return lto_of() ne '' }
# An LTO for arm64 held twice what the same one holds for x86-64 (the server of 4.8.1 : 13.8 GB against 6.2), so that nothing
# ran beside it : LLVM ends such a module with its machine outliner, over all of it, and keeps the machine code of every
# function in memory until then. That pass shortens what is compiled with `opt-level = "z"`, which no crate here is : without
# it the program is the same, byte for byte.
push @rustc, '-Cllvm-args=-enable-machine-outliner=never'
    if runs_lto() && grep { $rustc[$_ - 1] eq '--target' && $rustc[$_] =~ /^aarch64-/ } 1 .. $#rustc;

my %argument;
for my $index (1 .. $#rustc - 1) {
    $argument{$rustc[$index]} //= $rustc[$index + 1] if $rustc[$index] =~ /^--(?:crate-name|target)$/;
}
my %heavy = map { $_ => 1 } split /[\s,]+/, $ENV{AM_RELEASE_HEAVY_CRATES} // 'am_core';
# lto (an LTO link, fat or thin), heavy (the compilation of a crate of AM_RELEASE_HEAVY_CRATES), else rustc itself.
my $kind = runs_lto() ? 'lto' : $heavy{$argument{'--crate-name'} // ''} ? 'heavy' : '';
$kind = '' unless $folder ne '' && $places > 0;
exec { $rustc[0] } @rustc or die "$rustc[0] : $!\n" if $kind eq '' && $state eq '';

my $name = ($argument{'--crate-name'} // '?') . (defined $argument{'--target'} ? " ($argument{'--target'})" : '');
my $linked = $kind eq 'lto' ? lto_of() : '';
my $what = $kind eq 'lto' ? "the $linked LTO of $name" : "the compilation of $name";
# The places it takes : one, whatever it is (all of them when it runs once more, alone : below).
my $needs = 1;
my $board = ($ENV{AM_RELEASE_PROGRESS} // '') ne '' && ($ENV{AM_RELEASE_JOB} // '') ne ''
    ? "$ENV{AM_RELEASE_PROGRESS}/$ENV{AM_RELEASE_JOB}.$kind." . ($argument{'--crate-name'} // 'crate') : undef;
# kept_state : the folders of what rustc kept of this crate when it compiled it incrementally (<crate>-<hash>).
sub kept_state {
    my $crate = $argument{'--crate-name'} // '';
    opendir(my $folder, $state) or return ();
    return map { "$state/$_" } grep { /^\Q$crate\E-[^-]+$/ } readdir($folder);
}
# Such a folder serves one form of the crate : the hash cargo gives it (`-C metadata=` : its dependencies, its features,
# its profile), with the options above. The file `form` in it says which (rustc leaves a file it does not know alone).
my ($form) = map { /^(?:-C)?metadata=(.+)$/ ? "$1 @incrementally\n" : () } @rustc;
$form //= '';
sub form_of {
    open(my $file, '<', "$_[0]/form") or return '';
    return <$file> // '';
}
# What was kept of this form : none, and all of the crate is compiled.
my @kept = $state ne '' ? grep { form_of($_) eq $form } kept_state() : ();

# A thin LTO holds far less than the fat one of the same crate : its peak is kept apart (lto-thin.<crate>.<target>), and
# the fat ones still book what they held. So is the one of a crate of which only what changed is compiled
# (heavy-warm.<crate>.<target>) : am_core held 4.8 GB then, and 6.5 GB when all of it was.
my $crate = $argument{'--crate-name'} // 'crate';
my $measured = $kind . ($linked eq 'thin' ? '-thin' : @kept ? '-warm' : '');
my $peak = $peaks ne '' ? "$peaks/$measured.$crate." . ($argument{'--target'} // 'host') : undef;

# What each held at most in the releases before, in GB : where no platform measured it yet (a new release cache). Measured
# in the container with the sources of 4.8.1, am_core as four units compiled at once.
my %first = (
    'heavy.am_core' => 9.7,
    'lto.api_maker_be' => 6.4, 'lto.am_engine' => 6.4, 'lto.am_ffi' => 4.6, 'lto.am_tools' => 2.0,
    'lto-thin.api_maker_be' => 6.5, 'lto-thin.am_engine' => 6.5, 'lto-thin.am_ffi' => 4, 'lto-thin.am_tools' => 2.5,
    # The programs and the libraries which hold no engine.
    map({ ("lto.$_" => 0.3, "lto-thin.$_" => 0.3) } qw(am_agent am_engine_napi am_jni am_napi am_pyo3)),
);

# read_peak <file> : the GB it keeps (0 : none).
sub read_peak {
    open(my $file, '<', $_[0]) or return 0;
    my $line = <$file> // '';
    return $line =~ /^(\d+(?:\.\d+)?)/ ? $1 : 0;
}

# most_in <folder> <name>… : the most memory the ones of those names (<kind>.<crate>, for any target ; none : every one) held,
# as that folder keeps it, in GB (0 : it knows none).
sub most_in {
    my ($folder, @names) = @_;
    opendir(my $entries, $folder) or return 0;
    my $most = 0;
    for my $entry (grep { !/^\.|\.\d+$/ } readdir($entries)) {
        next if @names && !grep { index($entry, "$_.") == 0 } @names;
        my $gb = read_peak("$folder/$entry");
        $most = $gb if $gb > $most;
    }
    return $most;
}

# most_on_other_platforms <name> : the most memory it held on the platforms next to this one : their folders of peaks are
# where this one's is (<volumes>/<volume>/peaks).
sub most_on_other_platforms {
    my ($name) = @_;
    my ($volumes) = $peaks =~ m{^(.+)/[^/]+/[^/]+/*$} or return 0;
    opendir(my $entries, $volumes) or return 0;
    my $most = 0;
    for my $gb (map { most_in("$volumes/$_/peaks", $name) } grep { !/^\./ } readdir($entries)) {
        $most = $gb if $gb > $most;
    }
    return $most;
}

# last_peak : the most memory it held the last time, in GB. Never measured on this platform : three quarters of what it held
# here when all of it was compiled, if only what changed is now ; else what it held on another platform ; else what it held
# in the releases before (%first). One nobody measured, a new crate : the most another one held here, else 0.
sub last_peak {
    return 0 unless defined $peak;
    my ($now, $all) = ("$measured.$crate", "$kind.$crate");
    return read_peak($peak)
        || (@kept ? 0.75 * most_in($peaks, $all) : 0)
        || most_on_other_platforms($now)
        || (@kept ? 0.75 * most_on_other_platforms($all) : 0)
        || ($first{$now} // 0)
        || (@kept ? 0.75 * ($first{$all} // 0) : 0)
        || most_in($peaks);
}

# The GB of AM_RELEASE_LTO_MEMORY it takes : what it held and a tenth more, never more than there are. Where only what
# changed is compiled, 2 GB more : rustc reads all it kept of the crate and writes it anew (1.3 GB of am_core), and the
# builds of every platform come to that at once. Without room for those files too, each of them waits for the disk and
# the whole machine compresses its memory : with other work on it, three of am_core at once took twice as long as two and
# then one.
# It is booked by the half : in whole GB two links of 7.2 GB each would be more than the 15 GB which hold them.
my $last = last_peak();
my $gigabytes = $memory == 0 ? 0 : $last > 0 ? POSIX::ceil(2 * (@kept ? $last + 2 : $last * 1.1)) / 2 : int($memory / 2) || 1;
$gigabytes = $memory if $gigabytes > $memory;

# tell_board <word>… : the state of the link, for the board, written whole (a file of its own, then renamed).
sub tell_board {
    return unless defined $board;
    my $temporary = "$board.$$";
    open(my $file, '>', $temporary) or return;
    print $file join(' ', @_), "\n";
    close($file);
    rename($temporary, $board);
}

# keep_peak <GB> : what last_peak reads the next time, written whole.
sub keep_peak {
    return unless defined $peak;
    mkdir $peaks unless -d $peaks;
    my $temporary = "$peak.$$";
    open(my $file, '>', $temporary) or return;
    print $file "$_[0]\n";
    close($file);
    rename($temporary, $peak);
}

sub duration {
    my $seconds = int(shift() + 0.5);
    return $seconds >= 60 ? sprintf('%d min %02d s', $seconds / 60, $seconds % 60) : "$seconds s";
}

# The places and the halves of a GB it holds, by file (lto-<number>, gb-<number>) : each a handle on its locked file. The
# descriptors stay open in rustc too (no close-on-exec : $^F), so they stay taken while the compilation runs even if
# this process goes first.
my %held;
# The seconds it waited for them.
my $waited = 0;

# take <file name> <how many there are> <how many it needs> : the free ones it still needs, kept ; true once it holds
# all it needs.
sub take {
    my ($prefix, $there, $wanted) = @_;
    my $holds = grep { /^\Q$prefix\E-/ } keys %held;
    for my $number (1 .. $there) {
        last if $holds >= $wanted;
        next if $held{"$prefix-$number"};
        local $^F = 1023;
        open(my $lock, '>>', "$folder/$prefix-$number") or die "$folder/$prefix-$number : $!\n";
        if (flock($lock, LOCK_EX | LOCK_NB)) {
            $held{"$prefix-$number"} = $lock;
            $holds++;
        } else {
            close($lock);
        }
    }
    return $holds >= $wanted;
}

# take_places : the places it still needs, then the GB ; true once it holds all of them.
sub take_places {
    return take('lto', $places, $needs) && take('gb', 2 * $memory, 2 * $gigabytes);
}

# The jobserver cargo hands its rustc, as two raw descriptors : a fifo (`fifo:<path>`, the one start_jobserver of
# jobs.sh makes), or the pipe of cargo (`<read>,<write>`, inherited : left as they are, rustc uses them too).
sub jobserver {
    my $flags = $ENV{CARGO_MAKEFLAGS} // '';
    if ($flags =~ /--jobserver-auth=fifo:(\S+)/) {
        my $fifo = POSIX::open($1, O_RDWR);
        return defined $fifo ? ($fifo, $fifo) : ();
    }
    return $flags =~ /--jobserver-auth=(\d+),(\d+)/ ? ($1, $2) : ();
}

# A token again. Cargo's pipe may not wait for a read : wait until it can be read first, and again when another
# process took the token meanwhile. The end of the jobserver (nothing more to read) : go on without one.
sub take_token {
    my ($read) = @_;
    while (1) {
        my $bits = '';
        vec($bits, $read, 1) = 1;
        select(my $ready = $bits, undef, undef, undef);
        return if defined POSIX::read($read, my $token, 1);
    }
}

# wait_for_places : until it holds its places and its GB ; the seconds it waited. The turn, held only while it takes
# them (close-on-exec : rustc never holds it), is taken at once when nobody waits, with the places when they are free.
sub wait_for_places {
    my $asked = time;
    open(my $turn, '>>', "$folder/turn") or die "$folder/turn : $!\n";
    if (flock($turn, LOCK_EX | LOCK_NB) && take_places()) {
        close($turn);
        return 0;
    }
    my ($read, $write) = jobserver();
    POSIX::write($write, '+', 1) if defined $write;
    print STDERR "release : $what waits for " . ($needs > 1 ? "$needs places" : 'a place')
        . ($gigabytes ? " and $gigabytes GB" : '') . " ($places at a time" . ($memory ? ", $memory GB" : '') . ")\n";
    tell_board('waits', int($asked));
    flock($turn, LOCK_EX) or die "$folder/turn : $!\n";
    sleep 1 until take_places();
    close($turn);
    my $waited = time - $asked;
    take_token($read) if defined $read;
    return $waited;
}

# The memory it holds, in kilobytes. On Linux, an LTO : its peak (VmHWM) ; the compilation of a crate : what is its own now
# (RssAnon), without the files it maps (rustc, LLVM, the crates it reads : 0.8 GB for am_core), which the kernel takes
# back when it needs the memory and the ones which run at once share. Elsewhere what it holds now (ps).
sub memory {
    my ($pid) = @_;
    if (open(my $status, '<', "/proc/$pid/status")) {
        my $wanted = $kind eq 'lto' ? 'VmHWM' : 'RssAnon';
        while (<$status>) {
            return $1 if /^$wanted:\s+(\d+)/;
        }
        return 0;
    }
    my $rss = `ps -o rss= -p $pid 2>/dev/null`;
    return $rss =~ /(\d+)/ ? $1 : 0;
}

# oom_kills : how many processes the memory of the container killed so far (cgroup v2) ; undef where it is not known.
sub oom_kills {
    open(my $events, '<', '/sys/fs/cgroup/memory.events') or return undef;
    while (<$events>) {
        return $1 if /^oom_kill\s+(\d+)/;
    }
    return undef;
}

# The lines of rustc which tell cargo a file is written (`{"$message_type":"artifact",…}` : the .rmeta, then the
# .rlib), printed so far. Cargo takes each one once : the .rmeta of a crate another one waits for (pipelining) starts
# that one, and the same line again, from the run once more after a kill, stopped cargo itself (`called
# Option::unwrap() on a None value`, dependency_queue.rs, 4.8.0 linux-x64 : am_core killed after it wrote its .rmeta).
my %artifacts;
my $pending = '';
# say_lines <bytes> : what rustc printed, given to cargo line by line, without the artifact lines given already.
sub say_lines {
    $pending .= $_[0];
    while ($pending =~ s/^([^\n]*\n)//) {
        my $line = $1;
        next if $line =~ /^\{"\$message_type":"artifact"/ && $artifacts{$line}++;
        syswrite(STDERR, $line);
    }
}

# run : rustc in a process of its own, so that its memory can be read while it runs and its time said when it ends ;
# the way it ended ($?), the seconds it ran, the most memory it held (kilobytes). Its stderr comes through here (say_lines).
sub run {
    print STDERR "release : $what starts\n" if $kind ne '';
    my $started = time;
    tell_board('runs', int($started), 0);
    pipe(my $from_rustc, my $to_us) or die "pipe : $!\n";
    my $child = fork() // die "fork : $!\n";
    if ($child == 0) {
        close($from_rustc);
        open(STDERR, '>&', $to_us) or die "stderr : $!\n";
        close($to_us);
        exec { $rustc[0] } @rustc or die "$rustc[0] : $!\n";
    }
    close($to_us);
    my $most = 0;
    my $told = time;
    my $open = 1;
    my $status;
    while (1) {
        if ($open) {
            my $bits = '';
            vec($bits, fileno($from_rustc), 1) = 1;
            if (select(my $ready = $bits, undef, undef, 1) > 0) {
                my $read = sysread($from_rustc, my $bytes, 65536);
                if ($read) { say_lines($bytes) } else { $open = 0 }
            }
        }
        # The end of its stderr is its end : wait for it, not for the next second.
        if (waitpid($child, $open ? WNOHANG : 0) != 0) {
            $status = $?;
            last;
        }
        next if $kind eq '';
        my $now = memory($child);
        $most = $now if $now > $most;
        if (time - $told >= 5) {
            $told = time;
            tell_board('runs', int($started), sprintf('%.1f', $most / 1048576));
        }
    }
    # What it printed last : until the end of the pipe, or 5 s without a byte (a process it started which still holds it).
    while ($open) {
        my $bits = '';
        vec($bits, fileno($from_rustc), 1) = 1;
        last unless select(my $ready = $bits, undef, undef, 5) > 0;
        my $read = sysread($from_rustc, my $bytes, 65536);
        last unless $read;
        say_lines($bytes);
    }
    close($from_rustc);
    say_lines("\n") if $pending ne '';
    $? = $status;
    exit 1 if $status == -1;
    return ($status) if $kind eq '';
    my $signal = $status & 127;
    tell_board($signal ? 'killed' : 'ended', int($started), int(time - $started + 0.5), sprintf('%.1f', $most / 1048576),
        int($waited + 0.5));
    return ($status, time - $started, $most);
}

# keep_form : what rustc kept last is of this form (form_of).
sub keep_form {
    my ($last) = sort { (stat($b))[9] <=> (stat($a))[9] } kept_state();
    return if $form eq '' || !defined $last || form_of($last) eq $form;
    open(my $file, '>', "$last/form") or return;
    print $file $form;
    close($file);
}

# report <seconds> <kilobytes at most> : what it says when rustc ended.
sub report {
    my ($seconds, $most) = @_;
    my $report = "release : $what : " . duration($seconds);
    $report .= sprintf(', %.1f GB at most', $most / 1048576) if $most;
    $report .= ', after ' . duration($waited) . ' waiting for a place' if $waited >= 1;
    return $report;
}

# fell <status> : the compiler itself fell, not the crate it compiled : an internal compiler error ends with 101, or with
# a signal of its own when it meets another one meanwhile (it aborts). Killed (9) is the memory, below.
sub fell {
    my $signal = $_[0] & 127;
    return $signal ? scalar(grep { $signal == $_ } 4, 6, 7, 10, 11) : ($_[0] >> 8) == 101;
}

# run_anew : run ; when rustc itself fell on a crate it compiles incrementally, once more without the state it kept of it,
# which is what such an error is mostly about.
sub run_anew {
    my @ended = run();
    return @ended unless $state ne '' && fell($ended[0]);
    print STDERR "release : rustc fell while it compiled $name : once more, without what it kept of it\n";
    remove_tree(kept_state());
    return run();
}

if ($kind eq '') {
    my ($status) = run_anew();
    my $signal = $status & 127;
    kill($signal, $$) if $signal;
    exit($signal ? 128 + $signal : $status >> 8);
}
mkdir $folder unless -d $folder;
$waited = wait_for_places();
my $kills = oom_kills();
my ($status, $seconds, $most) = run_anew();
my $signal = $status & 127;
# Killed for the memory (or by something which can not be told from it) : once more, alone, with the most it held
# kept, so that the next release gives it at least that.
if ($signal == 9 && (!defined $kills || (oom_kills() // 0) > $kills)) {
    keep_peak(sprintf('%.1f', ($most / 1048576 > $last ? $most / 1048576 : $last)));
    print STDERR report($seconds, $most) . " : killed by signal 9, out of memory : once more, alone\n";
    close($_) for values %held;
    %held = ();
    ($needs, $gigabytes) = ($places, $memory);
    $waited += wait_for_places();
    ($status, $seconds, $most) = run();
    $signal = $status & 127;
}
keep_peak(sprintf('%.1f', $most / 1048576)) if $status == 0 && $most;
keep_form() if $status == 0 && $state ne '';
my $report = report($seconds, $most);
$report .= " : killed by signal $signal (out of memory ?)" if $signal;
print STDERR "$report\n";
# The way rustc ended, so that cargo says the same.
kill($signal, $$) if $signal;
exit($signal ? 128 + $signal : $status >> 8);

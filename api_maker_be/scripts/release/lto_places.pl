#!/usr/bin/env perl
# The rustc of the release builds : compile_linux.sh (in Docker) and build_macos.sh name it in RUSTC_WRAPPER. Every
# compilation is rustc itself, except the ones which take gigabytes of memory : the ones which run an LTO (the last
# step of the server and of each agent library : a fat one, minutes on one core ; the thin one of a server of Linux,
# AM_RELEASE_LTO below, on several), and the compilation of a crate of
# AM_RELEASE_HEAVY_CRATES (am_core : one unit of code at opt-level 3, minutes and gigabytes too ; every build of a
# machine compiles it, six at once in the container, which killed them all for its memory). Such a one first takes one
# of the AM_RELEASE_LTO_PLACES places of the folder AM_RELEASE_LTO_LOCKS, so that the builds which run at once never
# hold more of them than the memory of the machine takes ; the fat LTO of a program (the server : 5.5 GB on Linux, the
# most of all) or of the library of the engine (am_engine : the whole engine too, as a library of an app) takes two, so
# that it runs beside no other one. The first one which waits takes the turn, and the ones
# after it wait for that turn : one which needs two places is not passed by the ones which need one. While it waits,
# its token of the jobserver of cargo (CARGO_MAKEFLAGS) is given back, so that the other compilations go on in its
# stead ; it takes one again before it starts. It says when it starts, and when it ends how long it ran, how long it
# waited, and the most memory it held.
#
# The places count them, not their memory, and the same one does not take the same memory everywhere : on arm64 the
# fat LTO of am_pyo3 held 8.6 GB where it holds 4.1 GB on x64, and two of them at once were more than the 12 GB of the
# container (2026-10-21). With AM_RELEASE_LTO_MEMORY (GB, compile_linux.sh : the memory of the container less 2 GB),
# each one also takes as many GB of it as it held the last time and a tenth more, which AM_RELEASE_LTO_PEAKS (a
# folder) keeps for each of them : <kind>.<crate>.<target>. The first time, the most another one of that folder held,
# else half of them. One which is killed all the same (SIGKILL : the memory of the container, or of the machine, was
# not enough) runs once more, alone : all the places and all the memory, as soon as the ones which run ended.
#
# The board of release.sh (scripts/release/board.py) reads each of them from a file of AM_RELEASE_PROGRESS named after
# the build (AM_RELEASE_JOB) and the crate (<job>.lto.<crate> for a link, <job>.heavy.<crate> for a compilation), which
# this script rewrites whole as it goes : `waits <since>`, `runs <since> <GB at most>` (every 5 seconds), `ended
# <since> <seconds> <GB at most> <seconds waited>`. Not the lines of stderr : cargo keeps what rustc printed and prints
# it again when the crate is fresh, and nothing runs then.
#
# A place (and a GB) is a lock (flock) on a file of the folder : the system lets it go when the compilation ends,
# however it ends.
use strict;
use warnings;
use Fcntl qw(:flock);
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

my %argument;
for my $index (1 .. $#rustc - 1) {
    $argument{$rustc[$index]} //= $rustc[$index + 1] if $rustc[$index] =~ /^--(?:crate-name|target)$/;
}
my $program = grep { $rustc[$_] eq '--crate-type' && ($rustc[$_ + 1] // '') eq 'bin' } 1 .. $#rustc;
my %heavy = map { $_ => 1 } split /[\s,]+/, $ENV{AM_RELEASE_HEAVY_CRATES} // 'am_core';
# lto (an LTO link, fat or thin), heavy (the compilation of a crate of AM_RELEASE_HEAVY_CRATES), else rustc itself.
my $kind = runs_lto() ? 'lto' : $heavy{$argument{'--crate-name'} // ''} ? 'heavy' : '';
exec { $rustc[0] } @rustc or die "$rustc[0] : $!\n" unless $folder ne '' && $places > 0 && $kind ne '';

my $name = ($argument{'--crate-name'} // '?') . (defined $argument{'--target'} ? " ($argument{'--target'})" : '');
my $linked = $kind eq 'lto' ? lto_of() : '';
my $what = $kind eq 'lto' ? "the $linked LTO of $name" : "the compilation of $name";
# The places it takes : never more than there are. The whole engine takes two : a program, or the library of the engine.
my $whole = $program || ($argument{'--crate-name'} // '') eq 'am_engine';
my $needs = $kind eq 'lto' && $whole ? 2 : 1;
$needs = $places if $needs > $places;
my $board = ($ENV{AM_RELEASE_PROGRESS} // '') ne '' && ($ENV{AM_RELEASE_JOB} // '') ne ''
    ? "$ENV{AM_RELEASE_PROGRESS}/$ENV{AM_RELEASE_JOB}.$kind." . ($argument{'--crate-name'} // 'crate') : undef;
# A thin LTO holds far less than the fat one of the same crate : its peak is kept apart (lto-thin.<crate>.<target>), and
# the fat ones still book what they held.
my $peak = $peaks ne ''
    ? "$peaks/$kind" . ($linked eq 'thin' ? '-thin' : '') . '.' . ($argument{'--crate-name'} // 'crate') . '.'
        . ($argument{'--target'} // 'host') : undef;

# read_peak <file> : the GB it keeps (0 : none).
sub read_peak {
    open(my $file, '<', $_[0]) or return 0;
    my $line = <$file> // '';
    return $line =~ /^(\d+(?:\.\d+)?)/ ? $1 : 0;
}

# last_peak : the most memory it held the last time, in GB. Never measured : the most another one of the folder held
# (the same volume : the same processor), else 0.
sub last_peak {
    return 0 unless defined $peak;
    my $most = read_peak($peak);
    return $most if $most > 0 || !opendir(my $folder, $peaks);
    for my $entry (grep { /^(?:lto|heavy)\./ && !/\.\d+$/ } readdir($folder)) {
        my $gb = read_peak("$peaks/$entry");
        $most = $gb if $gb > $most;
    }
    return $most;
}

# The GB of AM_RELEASE_LTO_MEMORY it takes : never more than there are.
my $last = last_peak();
my $gigabytes = $memory == 0 ? 0 : $last > 0 ? POSIX::ceil($last * 1.1) : int($memory / 2) || 1;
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

# The places and the GB it holds, by file (lto-<number>, gb-<number>) : each a handle on its locked file. The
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
    return take('lto', $places, $needs) && take('gb', $memory, $gigabytes);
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

# The most memory it held, in kilobytes : its peak on Linux (VmHWM), what it holds now elsewhere (ps).
sub memory {
    my ($pid) = @_;
    if (open(my $status, '<', "/proc/$pid/status")) {
        while (<$status>) {
            return $1 if /^VmHWM:\s+(\d+)/;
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

# run : rustc in a process of its own, so that its memory can be read while it runs and its time said when it ends ;
# the way it ended ($?), the seconds it ran, the most memory it held (kilobytes).
sub run {
    print STDERR "release : $what starts\n";
    my $started = time;
    tell_board('runs', int($started), 0);
    my $child = fork() // die "fork : $!\n";
    exec { $rustc[0] } @rustc or die "$rustc[0] : $!\n" if $child == 0;
    my $most = 0;
    my $ticks = 0;
    while (waitpid($child, WNOHANG) == 0) {
        my $now = memory($child);
        $most = $now if $now > $most;
        tell_board('runs', int($started), sprintf('%.1f', $most / 1048576)) if ++$ticks % 5 == 0;
        sleep 1;
    }
    my $status = $?;
    exit 1 if $status == -1;
    my $signal = $status & 127;
    tell_board($signal ? 'killed' : 'ended', int($started), int(time - $started + 0.5), sprintf('%.1f', $most / 1048576),
        int($waited + 0.5));
    return ($status, time - $started, $most);
}

# report <seconds> <kilobytes at most> : what it says when rustc ended.
sub report {
    my ($seconds, $most) = @_;
    my $report = "release : $what : " . duration($seconds);
    $report .= sprintf(', %.1f GB at most', $most / 1048576) if $most;
    $report .= ', after ' . duration($waited) . ' waiting for a place' if $waited >= 1;
    return $report;
}

mkdir $folder unless -d $folder;
$waited = wait_for_places();
my $kills = oom_kills();
my ($status, $seconds, $most) = run();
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
my $report = report($seconds, $most);
$report .= " : killed by signal $signal (out of memory ?)" if $signal;
print STDERR "$report\n";
# The way rustc ended, so that cargo says the same.
kill($signal, $$) if $signal;
exit($signal ? 128 + $signal : $status >> 8);

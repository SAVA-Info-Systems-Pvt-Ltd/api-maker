#!/usr/bin/env perl
# Writes the number of a release into the programs and the libraries which were compiled for it :
#
#   perl scripts/release/number.pl <number> <file>…
#
# The crates of a release are compiled with a placeholder for its number (COPY_VERSION of snapshot.py), so that another
# number compiles none of them again : for cargo, a crate which stands on one compiled again is to be compiled too, and the
# whole engine stands on the crate which says the number. That crate (am-version) keeps the number in a place of its own
# among the data of a program, `AM-VERSION-NUMBER:` and 64 bytes, the number and zeros, and reads it from there while the
# program runs. This writes those 64 bytes where they stand : a program stays as long as it was. (On a Mac it is to be
# signed again then : build_macos.sh.)
#
# Every file has to have that place, and the placeholder nowhere else (a crate which reads `CARGO_PKG_VERSION` itself : it
# asks am_version::version()) : one which does not would say another number, or none. It ends with 1 then, and nothing is
# written into any of them.
#
# compile_linux.sh, build_macos.sh and pgo.sh run it. Perl, as lto_places.pl : the builder has it, and so has a Mac.
use strict;
use warnings;

my $MARK = 'AM-VERSION-NUMBER:';
my $ROOM = 64;
my $PLACEHOLDER = '0.0.0-release';

my ($number, @files) = @ARGV;
die "perl $0 <number> <file>…\n" unless defined $number && @files;
die "number.pl : $number is no number of a release\n"
    unless $number =~ /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/ && length($number) < $ROOM;

# places_in <file> : where the number stands in it. The mark alone is no place (a text which names it) : a number and zeros
# are behind it, ROOM bytes in all.
sub places_in {
    my ($name) = @_;
    open(my $file, '<:raw', $name) or die "number.pl : $name : $!\n";
    my $bytes = do { local $/; <$file> } // '';
    close($file);
    my ($at, @places) = (0);
    while (($at = index($bytes, $MARK, $at)) >= 0) {
        $at += length($MARK);
        my $room = substr($bytes, $at, $ROOM);
        next unless length($room) == $ROOM && $room =~ /^[0-9A-Za-z.+-]+\0+\z/;
        push @places, $at;
        substr($bytes, $at, $ROOM) = "\0" x $ROOM;
    }
    die "number.pl : $name says $PLACEHOLDER in another place : what says the number asks am_version::version()\n"
        if index($bytes, $PLACEHOLDER) >= 0;
    return @places;
}

my %places = map { $_ => [places_in($_)] } @files;
my @without = grep { !@{$places{$_}} } @files;
die "number.pl : no place for the number of a release in @without (crate am-version)\n" if @without;
for my $name (@files) {
    open(my $file, '+<:raw', $name) or die "number.pl : $name : $!\n";
    for my $at (@{$places{$name}}) {
        seek($file, $at, 0) && print {$file} $number . "\0" x ($ROOM - length($number)) or die "number.pl : $name : $!\n";
    }
    close($file) or die "number.pl : $name : $!\n";
}

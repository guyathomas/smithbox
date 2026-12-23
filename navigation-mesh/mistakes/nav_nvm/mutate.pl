# usage: mutate.pl first last ; reads mutations.txt, records "file<TAB>from<TAB>to"
use strict;
my ($first, $last) = @ARGV;
my $dir = "crates/sb-navmesh/src/nav_nvm";
open my $f, "<", "$ENV{T}/mutations.txt" or die; my @m = map { chomp; [split /\t/] } grep { /\S/ && !/^#/ } <$f>;
for my $i ($first .. ($last < $#m ? $last : $#m)) {
    my ($file, $from, $to) = @{$m[$i]};
    my $path = "$dir/$file"; local $/; open my $h, "<", $path or die $path; my $s = <$h>; close $h;
    my $n = () = $s =~ /\Q$from\E/g; if ($n != 1) { print "$i $file: found $n times: $from\n"; next }
    (my $t = $s) =~ s/\Q$from\E/$to/;
    open $h, ">", $path; print $h $t; close $h;
    my $out = `nice -n 10 cargo test -j 2 -p sb-navmesh --locked --test nav_nvm --lib 2>&1`;
    open $h, ">", $path; print $h $s; close $h;
    my @failed = $out =~ /^test (\S+) \.\.\. FAILED/mg;
    my $verdict = @failed ? "noticed by @failed" : $out =~ /^error/m ? "DOES NOT COMPILE" : "UNNOTICED";
    print "$i $file: $verdict: $from -> $to\n"; $| = 1;
}

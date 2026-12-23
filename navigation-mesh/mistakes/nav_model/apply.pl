use strict; my ($list, $dir) = @ARGV; my %f; my $n = 0; my $bad = 0;
open my $h, '<', $list or die; 
while (<$h>) { chomp; next if /^#/ || !/\S/;
  my ($file, $id, $old, $new) = split / ## /, $_, 4; $old =~ s/\\n/\n/g; $new =~ s/\\n/\n/g;
  # leading spaces of old are kept
  unless (exists $f{$file}) { local $/; open my $g, '<', "$dir/$file" or die "$file"; $f{$file} = <$g>; }
  my $c = () = $f{$file} =~ /\Q$old\E/g;
  if ($c != 1) { print "mutant $id: $c matches in $file\n"; $bad++; next; }
  my $at = index($f{$file}, $old); substr($f{$file}, $at, length $old) = $new; $n++;
}
for (keys %f) { open my $g, '>', "$dir/$_" or die; print $g $f{$_}; }
print "$n applied, $bad bad\n";

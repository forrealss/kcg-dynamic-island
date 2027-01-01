#!/usr/bin/perl
# Menulis masukannya sebagai anotasi GitHub, supaya terbaca tanpa membuka log atau mengunduh apa pun: kirim.pl <judul>
# Satu anotasi paling banyak 4096 huruf, dan satu langkah paling banyak 10 per jenis. Jadi isinya dipotong, dan jenisnya bergantian.
use strict;
use warnings;
binmode STDIN, ':utf8';
binmode STDOUT, ':utf8';
my $judul = shift;
my $isi = do { local $/; <STDIN> } // '';
my @bagian = unpack '(a3900)*', $isi;
$#bagian = 28 if @bagian > 29;
for my $i (0 .. $#bagian) {
    my $b = $bagian[$i];
    $b =~ s/%/%25/g;
    $b =~ s/\r/%0D/g;
    $b =~ s/\n/%0A/g;
    printf "::%s title=%s %d/%d::%s\n", ('notice', 'warning', 'error')[int($i / 10)], $judul, $i + 1, scalar @bagian, $b;
}

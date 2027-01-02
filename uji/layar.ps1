# Dipakai skrip uji Windows: jendela milik sebuah program, mouse dan keyboard tiruan, dan foto layar.
# Ketikannya lewat jalur yang sama dengan keyboard sungguhan, jadi pintasan global dan tombol Windows ikut teruji.
# Jangan dijalankan di komputer sendiri: mouse, keyboard, dan papan kliknya benar-benar dipakai.
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public struct Kotak { public int Kiri, Atas, Kanan, Bawah; }
public class Jendela
{
    public IntPtr Alamat; public string Judul; public Kotak Letak;
    public int Lebar { get { return Letak.Kanan - Letak.Kiri; } }
    public int Tinggi { get { return Letak.Bawah - Letak.Atas; } }
}
public static class Layar
{
    struct Titik { public int X, Y; }
    delegate bool Tiap(IntPtr jendela, IntPtr nilai);
    [DllImport("user32.dll")] static extern bool EnumWindows(Tiap tiap, IntPtr nilai);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr jendela, out uint proses);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr jendela);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr jendela, out Kotak kotak);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr jendela, StringBuilder teks, int panjang);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr jendela, StringBuilder teks, int panjang);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr jendela, ref Titik titik);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Titik titik);
    [DllImport("user32.dll")] static extern void mouse_event(uint apa, int x, int y, int data, UIntPtr lain);
    [DllImport("user32.dll")] static extern void keybd_event(byte tombol, byte kode, uint apa, UIntPtr lain);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScanW(char huruf);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint tombol, uint jenis);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int apa);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint apa, uint nilai, IntPtr isi, uint kabar);
    [DllImport("user32.dll")] static extern uint GetDpiForSystem();

    public static int Lebar { get { return GetSystemMetrics(0); } }
    public static int Tinggi { get { return GetSystemMetrics(1); } }
    public static double Skala() { return GetDpiForSystem() / 96.0; }

    /// Pilihan "Efek animasi" di Pengaturan Windows, yang di server bawaannya mati. Program yang berjalan ikut dikabari.
    public static void Animasi(bool nyala) { SystemParametersInfoW(0x1043, 0, new IntPtr(nyala ? 1 : 0), 3); }

    /// Jendela milik program ini yang sedang tampil, tanpa yang hanya beberapa piksel.
    public static List<Jendela> Milik(int proses)
    {
        var semua = new List<Jendela>();
        EnumWindows(delegate(IntPtr h, IntPtr l)
        {
            uint milik; Kotak k;
            GetWindowThreadProcessId(h, out milik);
            if (milik != proses || !IsWindowVisible(h) || !GetWindowRect(h, out k) || k.Kanan - k.Kiri <= 60 || k.Bawah - k.Atas <= 10) return true;
            var teks = new StringBuilder(200);
            GetWindowTextW(h, teks, 200);
            semua.Add(new Jendela { Alamat = h, Judul = teks.ToString(), Letak = k });
            return true;
        }, IntPtr.Zero);
        return semua;
    }

    /// Jendela yang sedang menerima ketikan: judul, kelas, dan programnya.
    public static string Depan() { return Nama(GetForegroundWindow()); }
    /// Jendela yang akan menerima klik di titik ini.
    public static string Di(int x, int y) { return Nama(WindowFromPoint(new Titik { X = x, Y = y })); }
    public static int PemilikDi(int x, int y) { uint milik; GetWindowThreadProcessId(WindowFromPoint(new Titik { X = x, Y = y }), out milik); return (int)milik; }
    static string Nama(IntPtr h)
    {
        uint milik; var judul = new StringBuilder(200); var kelas = new StringBuilder(200);
        GetWindowTextW(h, judul, 200); GetClassNameW(h, kelas, 200); GetWindowThreadProcessId(h, out milik);
        string program = "?";
        try { program = System.Diagnostics.Process.GetProcessById((int)milik).ProcessName; } catch { }
        return "'" + judul + "' (" + kelas + ", " + program + ")";
    }

    static void Satu(int tombol, bool lepas)
    {
        // Tombol Windows, panah, dan sejenisnya bertanda khusus di keyboard sungguhan.
        bool khusus = tombol >= 0x21 && tombol <= 0x2E || tombol >= 0x5B && tombol <= 0x5D;
        keybd_event((byte)tombol, (byte)MapVirtualKeyW((uint)tombol, 0), (khusus ? 1u : 0u) | (lepas ? 2u : 0u), UIntPtr.Zero);
    }
    /// Ditekan berurutan dengan jeda sekian milidetik, lalu dilepas dari yang terakhir, atau dari yang pertama bila `urut`.
    public static void Tekan(int[] tombol, int jeda = 60, bool urut = false)
    {
        foreach (int t in tombol) { Satu(t, false); Thread.Sleep(jeda); }
        for (int i = 0; i < tombol.Length; i++) { Satu(tombol[urut ? i : tombol.Length - 1 - i], true); Thread.Sleep(15); }
    }
    public static void Ketik(string teks)
    {
        foreach (char huruf in teks)
        {
            short kode = VkKeyScanW(huruf);
            if ((kode & 0x100) != 0) Satu(0x10, false);
            Satu(kode & 255, false); Thread.Sleep(25); Satu(kode & 255, true);
            if ((kode & 0x100) != 0) Satu(0x10, true);
            Thread.Sleep(25);
        }
    }
    public static void Ke(int x, int y) { SetCursorPos(x, y); mouse_event(1, 0, 0, 0, UIntPtr.Zero); }
    public static void Klik(int x, int y)
    {
        Ke(x, y); Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    /// Mengeklik isi jendela ini, dihitung dari sudut kiri atas isinya.
    public static void KlikDi(IntPtr jendela, int x, int y)
    {
        var t = new Titik { X = x, Y = y };
        ClientToScreen(jendela, ref t);
        Klik(t.X, t.Y);
    }
}
'@

function Save-Layar([string]$berkas) {
    $b = [Drawing.Bitmap]::new([Layar]::Lebar, [Layar]::Tinggi)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $g.Dispose(); $b.Save($berkas); $b.Dispose()
}
function Get-Jendela([int]$proses, [string]$judul) { [Layar]::Milik($proses) | Where-Object Judul -EQ $judul | Select-Object -First 1 }
# Menunggu sampai syaratnya benar, paling lama sekian detik, dan diperiksa tiap sekian milidetik.
function Wait-Sampai([scriptblock]$benar, [double]$detik = 4, [int]$jeda = 20) {
    $jam = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $benar)) {
        if ($jam.Elapsed.TotalSeconds -gt $detik) { return $false }
        Start-Sleep -Milliseconds $jeda
    }
    $true
}

//! Dock karangan: isi dan jendelanya tidak pernah berasal dari komputer penggunanya, dan tidak ada yang menyentuh Windows.
use super::*;
use crate::{
    app::bmp,
    core::{dock::PRESETS, docking::separate, wallpaper as painter},
    gfx::Surface,
    parts::flyout::Flyouts,
    settings::*,
    theme::Theme,
    win::appwindows::AppWindow,
};
use crate::win::keys::*;

const WIDE: i32 = 1920;
const TALL: i32 = 1080;

fn known(name: &str) -> KnownApp {
    KnownApp { name: name.into(), target: format!(r"shell:AppsFolder\contoh.{}", name.to_lowercase().replace(' ', "")), path: format!(r"C:\Contoh\{name}.exe") }
}
const NAMES: [&str; 9] = ["File Explorer", "Notepad", "Kalkulator", "Paint", "Foto", "Toko", "Pengaturan", "Jam", "Sketsa"];

fn pin(i: usize) -> DockItem {
    let k = known(NAMES[i % NAMES.len()]);
    DockItem::app(&k.name, &k.target)
}
fn of(kind: DockKind) -> DockItem {
    DockItem::of(kind)
}
fn usual() -> Vec<DockItem> {
    use DockKind::*;
    let group = DockItem { name: "Alat".into(), items: vec![pin(2), pin(3), pin(7), pin(8)], ..of(Group) };
    vec![of(Start), of(Search), pin(0), pin(1), pin(4), pin(5), group, of(Separator), of(Player), of(Notes), of(Control), of(Desktop), of(Downloads), of(Trash)]
}
fn monitor() -> Monitor {
    Monitor { device: "contoh".into(), primary: true, left: 0, top: 0, w: WIDE, h: TALL, work: (0, 0, WIDE, TALL), dpi: 1.25, hz: 60, roof: 0 }
}

fn app() -> App {
    let folder = std::env::temp_dir().join(format!("kcgnotch-dock-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::create_dir_all(&folder);
    let mut a = App::quiet(folder).unwrap();
    (a.set.theme, a.th) = (NotchTheme::Dark, Theme::of(&Settings { theme: NotchTheme::Dark, ..Default::default() }, false));
    (a.set.dock_seeded, a.set.dock_items) = (true, usual());
    let window = |hwnd: isize, title: &str, minimized: bool| AppWindow { hwnd, id: String::new(), path: String::new(), title: title.into(), minimized, monitor: "contoh".into() };
    let all = vec![
        RunningApp { app: known(NAMES[0]), windows: vec![window(1, "Dokumen", false), window(2, "Gambar liburan", false), window(3, "Unduhan", true)] },
        RunningApp { app: known(NAMES[1]), windows: vec![window(4, "catatan rapat.txt - Notepad", false)] },
        RunningApp { app: known(NAMES[6]), windows: vec![window(5, "Pengaturan", false)] },
    ];
    a.with::<Running>(|r, _| r.show(all, AppMatch::new(NAMES.iter().map(|n| known(n))), 1));
    a
}
/// Dock karangan yang sudah terpasang di layarnya.
fn start(a: &mut App, animate: bool) {
    a.with::<Dock>(|d, a| {
        (d.windows, d.shared.animate) = (vec![], false);
        let mut w = Window::new(a, monitor()).unwrap();
        w.apply(a, &mut d.shared);
        w.settle(a, &mut d.shared);
        d.shared.animate = animate;
        d.windows.push(w);
    });
}
fn with<T>(a: &mut App, f: impl FnOnce(&mut Window, &mut Shared, &mut App) -> T) -> T {
    let mut out = None;
    a.with::<Dock>(|d, a| out = Some(f(&mut d.windows[0], &mut d.shared, a)));
    a.run_soon();
    out.unwrap()
}
fn settle(a: &mut App) {
    with(a, |w, s, a| w.settle(a, s));
}
fn find(a: &mut App, which: impl Fn(&window::Tile) -> bool) -> u64 {
    with(a, |w, _, _| w.find(which))
}
fn pinned(i: usize) -> impl Fn(&window::Tile) -> bool {
    move |t| t.pin.as_ref().is_some_and(|p| p.target == pin(i).target)
}
fn middle(a: &mut App, id: u64) -> (f64, f64) {
    with(a, |w, _, _| w.middle(id))
}
fn order(a: &App) -> Vec<String> {
    a.set.dock_items.iter().map(|i| if i.kind == DockKind::App { i.name.clone() } else if i.kind == DockKind::Group { format!("[{}]", i.items.len()) } else { format!("{:?}", i.kind) }).collect()
}
fn place(a: &App, i: usize) -> Option<usize> {
    a.set.dock_items.iter().position(|d| d.target == pin(i).target)
}
/// Menyeret satu ikon ke titik ini, seperti dengan mouse.
fn drag(a: &mut App, id: u64, to: (f64, f64)) {
    let from = middle(a, id);
    with(a, |w, s, a| w.pointer_down(a, s, Some(id), from));
    for i in 1..=8 {
        let k = i as f64 / 8.0;
        with(a, |w, s, a| {
            w.pointer_move((from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k), true);
            let now = a.now() + i as f64 * 17.0;
            w.frame(a, s, now);
        });
    }
    with(a, |w, s, a| w.pointer_up(a, s, None, false));
    settle(a);
}
fn clean(a: App) {
    let _ = std::fs::remove_dir_all(a.folder());
}

#[test]
fn geseran_mengubah_urutan_grup_dan_sematan() {
    let mut a = app();
    start(&mut a, true);
    let (second, photo) = (find(&mut a, pinned(1)), find(&mut a, pinned(4)));
    let to = middle(&mut a, photo);
    drag(&mut a, second, (to.0 + 12.0, to.1));
    assert_eq!(place(&a, 1), place(&a, 4).map(|p| p + 1), "geser ke kanan mengubah urutan: {:?}", order(&a));

    let (second, group) = (find(&mut a, pinned(1)), find(&mut a, |t| t.kind() == DockKind::Group));
    let to = middle(&mut a, group);
    drag(&mut a, second, to);
    let inside = a.set.dock_items.iter().find(|i| i.kind == DockKind::Group).unwrap().items.len();
    assert!(inside == 5 && place(&a, 1).is_none(), "dijatuhkan di grup masuk ke grup: {:?}", order(&a));

    let photo = find(&mut a, pinned(4));
    drag(&mut a, photo, (400.0, 6.0));
    assert!(place(&a, 4).is_none(), "digeser keluar dilepas dari Dock: {:?}", order(&a));

    // Aplikasi berjalan yang tidak tersemat; di grup sudah ada Notepad.
    let loose = find(&mut a, |t| t.pin.is_none());
    let first = find(&mut a, pinned(0));
    let to = middle(&mut a, first);
    drag(&mut a, loose, (to.0 - 12.0, to.1));
    let at = place(&a, 6).expect("menjadi tersemat");
    assert_eq!(place(&a, 0), Some(at + 1), "{:?}", order(&a));
    clean(a);
}

#[test]
fn ikon_di_bawah_mouse_tetap_sama_saat_membesar() {
    let mut a = app();
    start(&mut a, true);
    let aim = find(&mut a, |t| t.kind() == DockKind::Notes);
    let spot = middle(&mut a, aim);
    with(&mut a, |w, s, a| {
        w.pointer_move(spot, false);
        let now = a.now();
        for i in 0..40 {
            w.frame(a, s, now + i as f64 * 17.0);
            assert_eq!(w.tile_at(spot), Some(aim), "bingkai {i}");
        }
        assert!(w.hits((spot.0, w.plate_top() - 10.0)), "area penahan menjangkau atas alasnya");
        w.leave_now();
        w.settle(a, s);
        assert!(!w.hits((spot.0, w.plate_top() - 10.0)) && !w.hits((40.0, spot.1)), "di luar alasnya klik diteruskan");
    });
    clean(a);
}

#[test]
fn dua_pemisah_tidak_dibuat_ulang_dan_yang_pergi_menyusut() {
    let mut a = app();
    start(&mut a, true);
    a.change(|s| s.dock_items = separate(&s.dock_items, 3));
    settle(&mut a);
    let lines = |a: &mut App| with(a, |w, _, _| w.tiles.iter().filter(|t| t.kind() == DockKind::Separator).map(|t| t.id).collect::<Vec<_>>());
    let before = lines(&mut a);
    a.change(|s| s.dock_items.retain(|i| i.kind != DockKind::Notes));
    let leaving = with(&mut a, |w, _, _| w.tiles.iter().filter(|t| t.leaving).map(|t| t.kind()).collect::<Vec<_>>());
    assert_eq!(leaving, [DockKind::Notes]);
    settle(&mut a);
    assert_eq!((before.len(), &before), (2, &lines(&mut a)));
    assert!(with(&mut a, |w, _, _| w.tiles.iter().all(|t| !t.leaving)));
    clean(a);
}

#[test]
fn isi_berkurang_selagi_diseret() {
    let mut a = app();
    start(&mut a, true);
    let held = find(&mut a, |t| t.kind() == DockKind::Trash);
    let from = middle(&mut a, held);
    with(&mut a, |w, s, a| w.pointer_down(a, s, Some(held), from));
    for i in 1..=4 {
        with(&mut a, |w, _, _| w.pointer_move((from.0 - 6.0 * i as f64, from.1), true));
    }
    a.change(|s| s.dock_items.retain(|i| matches!(i.kind, DockKind::Start | DockKind::Trash)));
    for i in 1..=4 {
        with(&mut a, |w, _, _| w.pointer_move((700.0 + i as f64 * 6.0, from.1), true));
    }
    with(&mut a, |w, s, a| w.pointer_up(a, s, None, false));
    settle(&mut a);
    assert!(order(&a).contains(&"Trash".into()), "{:?}", order(&a));
    clean(a);
}

#[test]
fn melepas_dan_mengembalikan_tidak_membatalkan_perubahan_lain() {
    let mut a = app();
    start(&mut a, false);
    let place = place(&a, 1).unwrap();
    actions::unpin(&mut a, &pin(1), place);
    a.run_soon();
    assert!(super::tests::place(&a, 1).is_none());
    let call = a.alert.as_ref().unwrap().actions[0].1;
    a.change(|s| s.dock_items.retain(|i| i.kind != DockKind::Downloads));
    a.order(call);
    assert_eq!(super::tests::place(&a, 1), Some(place));
    assert!(a.set.dock_items.iter().all(|i| i.kind != DockKind::Downloads));

    let many = a.set.dock_items.len();
    pin_to_dock(&mut a, NAMES[1], &pin(1).target, "");
    assert_eq!(a.set.dock_items.len(), many, "menyematkan dua kali tidak menggandakan");
    a.change(|s| s.dock_items = (0..MOST).map(|i| DockItem::app(&i.to_string(), &format!(r"C:\contoh\{i}.exe"))).collect());
    pin_to_dock(&mut a, NAMES[1], &pin(1).target, "");
    assert!(a.set.dock_items.len() == MOST && a.set.dock_items[MOST - 1].name == (MOST - 1).to_string(), "Dock yang penuh tidak membuang isi lain");
    clean(a);
}

#[test]
fn urutan_isi() {
    let mut a = app();
    start(&mut a, false);
    let names = |a: &App| entries(a).iter().map(|e| e.0.as_ref().map_or_else(|| "jalan".to_owned(), |p| format!("{:?}", p.1.kind))).collect::<Vec<_>>();
    // Aplikasi berjalan yang tidak tersemat menyusul setelah aplikasi atau grup terakhir.
    assert_eq!(names(&a)[6..9], ["Group", "jalan", "Separator"]);
    assert_eq!(a.dock_order(), [1, 2, 3, 4, 5]);
    a.change(|s| s.dock_items = vec![of(DockKind::Start), of(DockKind::Trash)]);
    assert_eq!(names(&a), ["Start", "jalan", "jalan", "jalan", "Trash"]);
    a.change(|s| s.dock_running = false);
    assert_eq!(names(&a), ["Start", "Trash"]);
    clean(a);
}

#[test]
fn tombol_mulai_dan_cari_membuka_spotlight() {
    let mut a = app();
    start(&mut a, false);
    let open = |a: &App| a.part::<crate::parts::spotlight::Spotlight>().unwrap().is_open();
    for kind in [DockKind::Start, DockKind::Search] {
        let id = find(&mut a, |t| t.kind() == kind);
        for now in [true, false] {
            with(&mut a, |w, s, a| actions::click(a, s, w, id, false));
            assert_eq!(open(&a), now, "{kind:?}: klik kedua menutupnya lagi");
        }
    }
    clean(a);
}

#[test]
fn isi_awal_dari_taskbar() {
    let mut s = Settings::default();
    seed(&mut s, vec![pin(1), pin(2), DockItem::app("File Explorer", r"SHELL:AppsFolder\Microsoft.Windows.Explorer"), DockItem::app("kosong", "")]);
    assert!(s.dock_seeded);
    let got: Vec<String> = s.dock_items.iter().map(|i| if i.name.is_empty() { format!("{:?}", i.kind) } else { i.name.clone() }).collect();
    assert_eq!(got, ["Start", "Notepad", "Kalkulator", "File Explorer", "Separator", "Downloads", "Trash"]);
    // Isi yang sudah diatur pengguna tidak ditimpa.
    s.dock_items = vec![pin(5)];
    seed(&mut s, vec![pin(1)]);
    assert_eq!(s.dock_items, [pin(5)]);
}

#[test]
fn pintasan_disalin_ke_folder_sendiri() {
    let folder = std::env::temp_dir().join(format!("kcgnotch-pintasan-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("asal")).unwrap();
    let data = folder.to_string_lossy().into_owned();
    let (link, known) = (folder.join("asal/Kerja.lnk"), AppMatch::default());
    let s = shortcuts::Shortcut { name: "Kerja".into(), path: link.to_string_lossy().into_owned(), target: r"C:\alat.exe".into(), ..Default::default() };
    let keep = |text: &str| {
        std::fs::write(&link, text).unwrap();
        crate::core::shelf::name_of(&actions::keep(&data, &s, &known).target).to_owned()
    };
    assert_eq!([keep("satu"), keep("satu"), keep("dua"), keep("satu")], ["Kerja", "Kerja", "Kerja 2", "Kerja"].map(|n| format!("{n}{}", actions::LINK)));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn aplikasi_dari_menu_mulai_dijatuhkan_ke_dock() {
    let mut a = app();
    start(&mut a, false);
    let drop = |a: &mut App, at: (i32, i32)| {
        a.carry_app("Kamera", "kamera");
        a.with::<Dock>(|d, a| d.carry(a, at, true));
        a.with::<Dock>(|d, a| d.carry(a, at, false));
        a.set.dock_items.iter().any(|i| i.target == "kamera")
    };
    assert!(!drop(&mut a, (WIDE / 2, 300)), "di luar Dock tidak terjadi apa-apa");
    assert!(drop(&mut a, (WIDE / 2, TALL - 40)));
    assert!(a.part::<Dock>().unwrap().carried.is_none());
    clean(a);
}

#[test]
fn bersembunyi_lalu_muncul_dari_tepi_layar() {
    let mut a = app();
    start(&mut a, true);
    a.change(|s| s.dock_hiding = DockHiding::Always);
    with(&mut a, |w, s, a| {
        w.hide_for_test(true);
        w.settle(a, s);
        assert!(!w.hits((WIDE as f64 / 2.5, 100.0)) && w.hits((WIDE as f64 / 2.5, w.middle(0).1 + 32.0)), "hanya garis tipis di tepi layar");
        w.pointer_move((WIDE as f64 / 2.5, w.middle(0).1 + 32.0), false);
        w.settle(a, s);
        assert!(w.place_of(&w.tiles[0].clone()).is_some(), "ikonnya terlihat lagi");
    });
    clean(a);
}

#[test]
fn menu_klik_kanan_dan_isinya() {
    let _bahasa = crate::lang::only("id");
    let mut a = app();
    start(&mut a, false);
    let open = |a: &mut App, which: &dyn Fn(&window::Tile) -> bool| {
        let id = find(a, which);
        with(a, |w, s, a| menus::open(a, s, w, Some(id)));
        a.flyout_labels()
    };
    let found = open(&mut a, &pinned(0));
    assert_eq!(found, ["File Explorer", "Dokumen", "Gambar liburan", "Unduhan", "Jendela baru", "Buka lokasi berkas", "Ganti ikon", "Masukkan ke grup", "Tutup semua jendela", "Lepas dari Dock", "Pengaturan Dock"]);
    assert_eq!(a.part::<Dock>().unwrap().shared.menu.as_deref(), Some("contoh"), "panel lama yang menutup tidak dianggap menutup yang baru");
    assert_eq!(open(&mut a, &|t| t.pin.is_none()), ["Pengaturan", "Pengaturan", "Jendela baru", "Buka lokasi berkas", "Sematkan di Dock", "Tutup jendela", "Pengaturan Dock"]);
    assert_eq!(open(&mut a, &|t| t.kind() == DockKind::Trash), ["Tempat Sampah", "Buka", "Kosongkan Tempat Sampah", "Lepas dari Dock", "Pengaturan Dock"]);
    assert_eq!(open(&mut a, &|t| t.kind() == DockKind::Separator), ["Tambah aplikasi", "Tambah pemisah", "Lepas dari Dock", "Pengaturan Dock"]);
    assert_eq!(open(&mut a, &|t| t.kind() == DockKind::Start), ["Menu Mulai", "Pengaturan Windows", "Pengelola Tugas", "Terminal", "Daya", "Pengaturan Menu Mulai", "Lepas dari Dock", "Pengaturan Dock"]);
    assert_eq!(open(&mut a, &|t| t.kind() == DockKind::Player), ["Tidak ada lagu", "Buka halaman musik", "Lepas dari Dock", "Pengaturan Dock"]);
    // Memindahkan ke grup, mengganti namanya, lalu memisahkan isinya.
    open(&mut a, &pinned(5));
    a.flyout_press("Masukkan ke grup");
    a.flyout_press("Alat");
    assert!(order(&a).contains(&"[5]".into()) && place(&a, 5).is_none(), "{:?}", order(&a));
    open(&mut a, &|t| t.kind() == DockKind::Group);
    a.flyout_press("Ubah nama");
    a.flyout_type("Kerja");
    a.flyout_press("Simpan");
    assert_eq!(a.set.dock_items.iter().find(|i| i.kind == DockKind::Group).unwrap().name, "Kerja");
    open(&mut a, &|t| t.kind() == DockKind::Group);
    a.flyout_press("Pisahkan isinya");
    assert!(place(&a, 5).is_some() && !order(&a).iter().any(|o| o.starts_with('[')), "{:?}", order(&a));
    clean(a);
}

#[test]
fn pilihan_jendela_terbuka_menutup_dan_mengikuti_isinya() {
    let mut a = app();
    start(&mut a, false);
    let id = find(&mut a, pinned(0));
    a.with::<Dock>(|d, a| {
        let Dock { windows, shared, .. } = d;
        let tile = windows[0].tile(id).cloned().unwrap();
        shared.peek.hover("contoh", Some(&tile), 1000.0);
        shared.peek.step(a, windows, 1379.0);
        assert!(!shared.peek.is_open(), "menunggu mouse berhenti sebentar");
        shared.peek.step(a, windows, 1381.0);
        assert!(shared.peek.is_on("contoh") && shared.peek.shown_windows() == [1, 2, 3]);
        // Mouse menyeberang ke panelnya, jadi tidak menutup.
        shared.peek.hover("contoh", None, 2000.0);
        let layer = shared.peek.layer_id().unwrap();
        assert!(shared.peek.input(a, layer, Pane::Move(40, 40), 2100.0));
        shared.peek.step(a, windows, 2400.0);
        assert!(shared.peek.is_open());
        shared.peek.input(a, layer, Pane::Leave, 2500.0);
        shared.peek.step(a, windows, 2821.0);
        assert!(!shared.peek.is_open());
    });
    clean(a);
}

#[test]
fn susunan_dan_pengaturan() {
    let mut a = app();
    a.order(("dock", "susunan", 2));
    let p = &PRESETS[2];
    assert_eq!((a.set.dock_size, a.set.dock_magnify, a.set.dock_running), (p.size, p.magnify, false));
    assert!(a.set.dock_items.iter().any(|i| i.kind == DockKind::Group) && place(&a, 5).is_some());
    a.order(("dock", "ulang", 0));
    assert!(a.set.dock_items == DockItem::defaults() && !a.set.dock_seeded);
    clean(a);
}

#[test]
fn foto_dock() {
    let Some(to) = std::env::var_os("KCGNOTCH_FOTO").map(PathBuf::from) else { return };
    crate::win::com_alone();
    let _bahasa = crate::lang::only("id");
    let _ = std::fs::create_dir_all(&to);
    let mut a = app();
    crate::clock::set_style(ClockStyle::Hours24);
    a.sample();
    a.stats = crate::app::sample_stats();
    (a.set.theme, a.th) = (NotchTheme::Dark, Theme::of(&Settings { theme: NotchTheme::Dark, ..Default::default() }, false));
    let save = |name: &str, s: Surface| std::fs::write(to.join(format!("{name}.bmp")), bmp(&s)).unwrap();
    // Wallpaper karangan; kacanya memakai gambar yang sama.
    let paper = painter::paint(&painter::recipe(WallpaperKind::Gradient, 2, 11, 0, ""), 480, 270);
    for blur in [30, 60] {
        let picture = icons::picture(480, 270, paper.clone());
        a.with::<Glass>(|g, _| g.sample(&monitor(), blur, picture));
    }
    let base = a.set.clone();
    let many: Vec<DockItem> = std::iter::once(of(DockKind::Start)).chain((0..34).map(|i| DockItem::app(&format!("Aplikasi {}", i + 1), &format!(r"C:\contoh\{i}.exe")))).collect();
    type Change = Box<dyn Fn(&mut Settings)>;
    let all: Vec<(&str, Option<f64>, Change)> = vec![
        ("dock-kaca", None, Box::new(|_| {})),
        ("dock-kaca-besar", Some(700.0), Box::new(|_| {})),
        ("dock-kaca-tanpa-batas", None, Box::new(|s| (s.dock_border, s.dock_opacity, s.dock_blur) = (false, 20, 30))),
        ("dock-nama", None, Box::new(|s| (s.dock_labels, s.dock_size, s.dock_spacing) = (true, 48, 18))),
        ("dock-polos", None, Box::new(|s| (s.dock_material, s.dock_opacity, s.dock_corner, s.dock_size) = (DockMaterial::Flat, 90, 10, 36))),
        ("dock-terang", Some(620.0), Box::new(|s| (s.dock_theme, s.dock_opacity) = (PartTheme::Light, 70))),
        ("dock-kiri-besar", Some(260.0), Box::new(|s| (s.dock_place, s.dock_size, s.dock_magnify) = (DockPlace::Left, 56, 170))),
        ("dock-taskbar", None, Box::new(|s| (s.dock_layout, s.dock_size, s.dock_place) = (DockLayout::Taskbar, 36, DockPlace::Center))),
        ("dock-sistem", None, Box::new(|s| (s.dock_system, s.dock_fade) = (DockSystem::Always, 60))),
        ("dock-sistem-kanan", Some(1200.0), Box::new(|s| (s.dock_system, s.dock_place, s.dock_tray) = (DockSystem::Always, DockPlace::Right, false))),
        ("dock-penuh", None, Box::new({ let many = many.clone(); move |s| (s.dock_items, s.dock_size, s.dock_labels, s.dock_system) = (many.clone(), 56, true, DockSystem::Always) })),
        ("dock-penuh-taskbar", None, Box::new(move |s| (s.dock_items, s.dock_layout, s.dock_size) = (many.clone(), DockLayout::Taskbar, 48))),
    ];
    for (name, mouse, change) in all {
        a.set = base.clone();
        change(&mut a.set);
        start(&mut a, false);
        let s = with(&mut a, |w, s, a| w.photo(a, s, mouse, true));
        save(name, s.unwrap());
    }
    a.set = base.clone();
    start(&mut a, false);
    for (name, which) in [("dock-menu-aplikasi", 0), ("dock-menu-berjalan", 1), ("dock-menu-sampah", 2), ("dock-menu-mulai", 3)] {
        let id = find(&mut a, |t| match which {
            0 => pinned(0)(t),
            1 => t.pin.is_none(),
            2 => t.kind() == DockKind::Trash,
            _ => t.kind() == DockKind::Start,
        });
        with(&mut a, |w, s, a| menus::open(a, s, w, Some(id)));
        save(name, a.flyout_photo().unwrap());
    }
    a.flyout_press("Daya");
    save("dock-menu-daya", a.flyout_photo().unwrap());
    let group = find(&mut a, |t| t.kind() == DockKind::Group);
    with(&mut a, |w, s, a| {
        let tile = w.tile(group).cloned().unwrap();
        menus::open_group(a, s, w, &tile);
    });
    save("dock-grup", a.flyout_photo().unwrap());
    with(&mut a, |w, s, a| menus::open(a, s, w, Some(group)));
    a.flyout_press("Ubah nama");
    save("dock-grup-nama", a.flyout_photo().unwrap());
    let beside = with(&mut a, |w, _, _| w.beside(Some(group)));
    let day = |n: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(n * 3600);
    let files = ["Laporan triwulan yang namanya cukup panjang.pdf", "foto pantai.jpg", "pemasang.exe"].iter().enumerate().map(|(i, n)| (PathBuf::from(format!(r"C:\Contoh\{n}")), day([0, 5, 60][i]))).collect::<Vec<_>>();
    for f in &files {
        icons::sample(&f.0.to_string_lossy(), 48);
    }
    menus::show_downloads(&mut a, beside, r"C:\Contoh".into(), files);
    save("dock-unduhan", a.flyout_photo().unwrap());

    let id = find(&mut a, pinned(0));
    let peek = |a: &mut App, mouse: Option<(f32, f32)>| {
        let mut out = None;
        a.with::<Dock>(|d, a| out = d.shared.peek.photo(a, &mut d.windows, id, mouse));
        out.unwrap()
    };
    a.with::<crate::parts::pictures::Pictures>(|p, _| {
        for i in 1..=2u32 {
            let px = painter::paint(&painter::recipe(WallpaperKind::Abstract, i as i32 + 3, i as i32, 0, ""), 320, 200);
            p.put(i as isize, icons::picture(320, 200, px));
        }
    });
    save("dock-intip", peek(&mut a, Some((300.0, 20.0))));
    a.with::<Running>(|r, _| {
        let many = (1..=14).map(|i| AppWindow { hwnd: i, id: String::new(), path: String::new(), title: format!("Jendela nomor {i}"), minimized: false, monitor: "contoh".into() }).collect();
        r.show(vec![RunningApp { app: known(NAMES[0]), windows: many }], AppMatch::new(NAMES.iter().map(|n| known(n))), 1);
    });
    a.with::<Dock>(|d, a| d.running(a));
    save("dock-intip-baris", peek(&mut a, None));

    // Panel ikon sistem dari ujung Dock.
    a.set.dock_system = DockSystem::Always;
    start(&mut a, false);
    for (name, item) in [("dock-suara", BarItem::Volume), ("dock-baterai", BarItem::Battery), ("dock-status-menu", BarItem::Clock)] {
        a.close_flyout(false); // klik pertama di luar panel yang terbuka hanya menutupnya
        with(&mut a, |w, _, a| w.press_strip(a, item, item == BarItem::Clock));
        save(name, a.flyout_photo().unwrap());
    }
    a.close_flyout(false);
    a.with::<Flyouts>(|f, _| *f = Flyouts::default());
    for (name, query) in [("dock-pemilih", ""), ("dock-pemilih-alamat", "contoh.id")] {
        save(name, crate::parts::picker::Picker::photo(&mut a, query).unwrap());
    }
    let section = crate::options::SECTIONS.iter().position(|s| s.title == "Dock").unwrap();
    a.set.dock_icon_folder = r"C:\Contoh\Ikon Bulat".into();
    let first = a.option_photo(section).unwrap();
    save("dock-atur", first);
    for i in 1..=4 {
        let s = a.option_photo_at(section, i as f32 * 560.0).unwrap();
        save(&format!("dock-atur-{i}"), s);
    }
    clean(a);
}

#[test]
fn klik_ikon_sistem_tidak_menekan_ikon_aplikasi() {
    let mut a = app();
    a.sample();
    a.stats = crate::app::sample_stats();
    a.set.dock_system = DockSystem::Always;
    start(&mut a, false);
    let id = a.part::<Dock>().unwrap().windows[0].layer.id();
    let at = with(&mut a, |w, _, _| w.strip_point(BarItem::Battery).expect("baterai tampil di Dock"));
    a.with::<Dock>(|d, a| {
        d.layer(a, id, Pane::Down(at.0, at.1), 0.0);
        d.layer(a, id, Pane::Up(at.0, at.1), 10.0);
    });
    a.run_soon();
    assert!(a.flyout_open() && a.flyout_on("dock", "contoh"));
    // Tombol keyboard di panelnya tidak pernah sampai ke Dock.
    assert!(!window_key(&mut a, id));
    clean(a);
}
fn window_key(a: &mut App, id: isize) -> bool {
    let before = a.set.dock_items.clone();
    a.with::<Dock>(|d, a| {
        d.layer(a, id, Pane::Key(VK_DELETE.0), 20.0);
    });
    before != a.set.dock_items
}

#[test]
fn dock_yang_diam_tidak_bekerja() {
    let mut a = app();
    start(&mut a, true);
    let id = a.part::<Dock>().unwrap().windows[0].layer.id();
    // Meniru lingkaran utama: `step` hanya dipanggil pada waktu yang diminta `wake`.
    let run = |a: &mut App, from: f64| {
        let (mut now, mut frames) = (from, 0);
        while let Some(t) = a.part::<Dock>().unwrap().wake(a, now) {
            now = now.max(t);
            a.with::<Dock>(|d, a| d.step(a, now));
            frames += 1;
            assert!(frames < 900, "Dock tidak pernah diam");
        }
        (frames, now)
    };
    let from = a.now() + 5000.0;
    let (_, now) = run(&mut a, from);
    assert_eq!(run(&mut a, now + 1000.0).0, 0, "tidak ada yang berubah, jadi tidak ada yang dikerjakan");

    let notes = find(&mut a, |t| t.kind() == DockKind::Notes);
    let (x, y) = middle(&mut a, notes);
    let input = |a: &mut App, pane: Pane, now: f64| a.with::<Dock>(|d, a| assert!(d.layer(a, id, pane, now)));
    let client = with(&mut a, |w, _, _| w.client((x, y)));
    input(&mut a, Pane::Move(client.0, client.1), now + 2000.0);
    let (frames, now) = run(&mut a, now + 2000.0);
    assert!(frames > 5, "membesar sedikit demi sedikit: {frames}");
    assert_eq!(with(&mut a, |w, _, _| w.tile_at((x, y))), Some(notes));
    assert_eq!(run(&mut a, now + 500.0).0, 0, "mouse diam di atas ikon");
    input(&mut a, Pane::Leave, now + 1000.0);
    let (frames, end) = run(&mut a, now + 1000.0);
    assert!(frames > 5 && end > now + 1160.0, "kembali kecil setelah jeda sebentar");
    assert_eq!(run(&mut a, end + 1.0).0, 0);

    // Aplikasi berjalan berubah: cukup satu kali penataan, tanpa berputar terus.
    a.with::<Running>(|r, _| r.version += 1);
    assert!(run(&mut a, end + 50.0).0 < 20);
    clean(a);
}

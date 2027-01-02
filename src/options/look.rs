//! Warna dan kontrol jendela Pengaturan. Ukuran, batas, dan keadaannya mengikuti `SettingsKit.xaml` versi C#.
use super::*;

/// Pembulatan ke piksel layar, seperti `UseLayoutRounding` di WPF: yang tepat di tengah dibulatkan ke angka genap.
#[derive(Clone, Copy)]
pub struct Grid(pub f32);
impl Grid {
    pub fn at(self, v: f32) -> f32 {
        (v * self.0).round_ties_even() / self.0
    }
    /// Jarak dari tepi supaya isi sepanjang `part` berada di tengah ruang ini.
    pub fn mid(self, room: f32, part: f32) -> f32 {
        self.at((room - part) / 2.0)
    }
    /// Kotak dengan keempat sisinya tepat di tepi piksel, supaya garisnya tajam di skala layar apa pun.
    pub fn snap(self, r: Rect) -> Rect {
        let (x, y) = (self.at(r.x), self.at(r.y));
        rect(x, y, self.at(r.right()) - x, self.at(r.bottom()) - y)
    }
}

/// Tulisan jendela ini; judul dan nama aplikasinya saja yang memakai huruf besar notch.
pub const fn word(size: f32, c: Color) -> Txt {
    Txt::new(size, c).small()
}

/// Warna jendela, dengan kepekatan yang selalu cukup untuk dibaca.
pub struct Look {
    pub ink: Color,
    pub muted: Color,
    pub mark: Color,
    pub accent: Color,
    pub field: Color,
    /// Teks redup notch, dipakai keterangan singkat di kiri tombol.
    pub dim: Color,
    on_accent: Color,
    off: Color,
    off_over: Color,
    hair: Color,
    pub(super) menu: Color,
    pub(super) status: Color,
    wash: Color,
    edge: Color,
    /// Cahaya aksen di kanan atas.
    pub(super) shine: Color,
    pub(super) rim: (Color, Color),
    button: (Color, Color),
    chosen: (Color, Color),
    pub(super) sheet: (Color, Color),
    pub(super) desk: (Color, Color),
    pub(super) side: [(f32, Color); 3],
    /// Warnanya dari tema kontras tinggi Windows.
    system: bool,
}

impl Look {
    pub(super) fn of(th: &Theme, accent: Color) -> Look {
        match pane::contrast() {
            Some(system) => Look::contrast(th, system),
            None => Look::plain(th, accent),
        }
    }
    /// Tema kontras tinggi: latar, tulisan, tombol, tepi, sorotan, dan yang mati, semuanya polos.
    fn contrast(th: &Theme, [paper, ink, control, edge, mark, off]: [Color; 6]) -> Look {
        let same = |c: Color| (c, c);
        Look {
            ink,
            muted: ink,
            mark,
            accent: mark,
            field: paper,
            dim: th.dim,
            on_accent: th.on_accent,
            off,
            off_over: off,
            hair: edge,
            menu: paper,
            status: paper,
            wash: control,
            edge: mark,
            shine: paper.fade(0.0),
            rim: same(edge),
            button: same(control),
            chosen: same(paper),
            sheet: same(paper),
            desk: same(paper),
            side: [(0.0, paper), (0.45, paper), (1.0, paper)],
            system: true,
        }
    }
    fn plain(th: &Theme, accent: Color) -> Look {
        let light = th.light;
        let pick = |dark: Color, pale: Color| if light { pale } else { dark };
        let tint = |a: u8| Color { a: a as f32 / 255.0, ..accent };
        let ground = pick(rgb(0x30343C), rgb(0xECF0F5));
        let goal = pick(WHITE, rgb(0));
        let mut mark = accent;
        while mark.contrast(ground) < 4.5 {
            mark = mark.mix(goal, 0.1);
        }
        Look {
            ink: pick(rgb(0xF6F7FA), rgb(0x181C24)),
            muted: pick(rgb(0xB9BFCB), rgb(0x535D6D)),
            mark,
            accent,
            field: pick(rgba(0x06070E, 0x58), rgba(0xFFFFFF, 0xB3)),
            dim: th.dim,
            on_accent: th.on_accent,
            off: pick(rgb(0x696E79), rgb(0xA1A8B5)),
            off_over: pick(rgb(0x858A94), rgb(0x848E9D)),
            hair: pick(rgba(0xFFFFFF, 0x1B), rgba(0x15223B, 0x1C)),
            menu: pick(rgb(0x30343D), rgb(0xFEFEFF)),
            status: pick(rgba(0x15171D, 0x59), rgba(0xFFFFFF, 0x55)),
            wash: pick(rgba(0xFFFFFF, 0x15), rgba(0x091C38, 0x10)),
            edge: tint(if light { 140 } else { 84 }),
            shine: tint(if light { 29 } else { 30 }),
            rim: (pick(rgba(0xFFFFFF, 0x35), rgba(0x162440, 0x23)), pick(rgba(0xFFFFFF, 0x12), rgba(0x162440, 0x27))),
            button: (pick(rgba(0xFFFFFF, 0x20), rgb(0xFFFFFF)), pick(rgba(0xFFFFFF, 0x15), rgba(0xF2F4F9, 0xEB))),
            chosen: (tint(65), tint(27)),
            sheet: (pick(rgba(0xFFFFFF, 0x14), rgba(0xFFFFFF, 0xFC)), pick(rgba(0xFFFFFF, 0x0D), rgba(0xFFFFFF, 0xCF))),
            desk: (pick(rgb(0x1D222B), rgb(0xE9EFF7)), pick(rgb(0x131418), rgb(0xF5F6F9))),
            side: [(0.0, tint(if light { 31 } else { 38 })), (0.45, pick(rgba(0x2E3543, 0x19), rgba(0xFFFFFF, 0x75))), (1.0, pick(rgba(0x3F4659, 0x46), rgba(0xE5EAF3, 0xB7)))],
            system: false,
        }
    }
    /// Petunjuk kecilnya bergaya jendela Windows biasa, seperti tema Fluent di WPF.
    pub(super) fn tip(&self, light: bool) -> TipLook {
        let (paper, edge, ink) = match light {
            _ if self.system => (self.field, self.ink, self.ink),
            true => (rgb(0xF9F9F9), rgba(0, 0x0F), rgba(0, 0xE4)),
            false => (rgb(0x2C2C2C), rgba(0, 0x33), WHITE),
        };
        TipLook { paper, edge, text: word(12.0, ink), radius: 4.0, pad: [9.0, 6.0, 8.0], room: 300.0 }
    }
    /// Warna judul jendela saat aktif atau tidak: latar, tulisan, dan tepinya. None di tema kontras tinggi.
    pub(super) fn title(&self, active: bool) -> Option<[Color; 3]> {
        if self.system {
            return None;
        }
        let top = self.desk.0.mix(self.accent, if active { 0.055 } else { 0.025 });
        let text = if active { self.ink } else { self.muted };
        Some([top, text, top.mix(text, if active { 0.17 } else { 0.09 })])
    }
}

/// Isian sebuah bidang.
pub(super) enum Back {
    Flat(Color),
    /// Dari atas ke bawah.
    Down((Color, Color)),
    /// Miring sekian derajat.
    Slant((Color, Color), f32),
}

/// Ukuran huruf tombol, lalu jarak isinya dari sisi, atas, dan bawah.
type Snug = (f32, [f32; 3]);
const BUTTON: Snug = (13.0, [14.0, 6.0, 6.0]);
pub const SMALL: Snug = (12.5, [8.0, 3.0, 4.0]);
const GLYPH: Snug = (12.0, [8.0, 5.0, 5.0]);
/// Tinggi tombol, dan ukuran sakelar termasuk ruang kliknya.
pub const TALL: f32 = 29.0;
pub const SWITCH: (f32, f32) = (46.0, 32.0);
/// Lebar penggeser dan pegangannya.
pub(super) const SLIDER: (f32, f32) = (160.0, 24.0);

/// Alat untuk menggambar di jendela ini, dipakai juga oleh fitur yang menggambar barisnya sendiri.
pub struct Paper<'a> {
    pub g: &'a Gfx,
    pub look: &'a Look,
    pub px: Grid,
    pub(super) mouse: Option<(f32, f32)>,
    pub(super) pressed: Option<Hit>,
    /// Yang sedang dituju keyboard.
    pub(super) focus: Option<Hit>,
    /// Bagian jendela yang sedang digambar; yang tergulir keluar tidak menanggapi mouse.
    pub(super) view: Cell<Rect>,
    pub(super) tip: RefCell<Option<(Rect, String)>>,
    /// Semua daerah yang tampilannya berubah selama ditunjuk.
    pub(super) watch: Watch,
}
/// Dicatat selama menggambar, supaya jendelanya tidak perlu digambar ulang setiap kali mouse bergerak.
pub(super) type Watch = std::rc::Rc<RefCell<Vec<Rect>>>;

impl Paper<'_> {
    /// Petunjuk yang muncul bila mouse diam di daerah ini.
    pub fn tip(&self, r: Rect, text: impl Into<String>) {
        if self.over(r) {
            *self.tip.borrow_mut() = Some((r, text.into()));
        }
    }
    /// Salah bila daerah ini tergulir keluar, jadi tidak perlu digambar.
    pub fn seen(&self, r: Rect) -> bool {
        let view = self.view.get();
        r.bottom() > view.y && r.y < view.bottom()
    }
    pub fn over(&self, r: Rect) -> bool {
        let r = r.cross(&self.view.get());
        self.watch.borrow_mut().push(r);
        self.mouse.is_some_and(|m| r.has(m))
    }
    /// Sedang ditunjuk. Selama tombol mouse ditahan, hanya yang ditekan yang menanggapinya.
    fn lit(&self, r: Rect, hit: Hit) -> bool {
        self.over(r) && self.pressed.is_none_or(|p| p == hit)
    }
    /// Tempat ini sedang dituju keyboard.
    pub fn focus(&self, call: Call) -> bool {
        self.focus == Some(Hit::Call(call))
    }
    /// Setebal satu garis.
    pub(super) fn line(&self) -> f32 {
        self.px.at(1.0).max(1.0 / self.px.0)
    }

    // ---------------------------------------------------------------- tulisan

    /// Lebar dan tinggi tulisan, sudah dibulatkan. `room` membatasi yang boleh turun baris.
    pub fn size(&self, text: &str, t: Txt, room: f32) -> (f32, f32) {
        let (w, h) = self.g.measure(text, t, if t.wrap { room } else { 100_000.0 });
        (self.px.at(w), self.px.at(h))
    }
    /// Menulis mulai dari titik ini. Tulisan satu baris yang lebih panjang dari `w` diakhiri elipsis.
    pub fn write(&self, text: &str, x: f32, y: f32, w: f32, t: Txt) {
        // Lebarnya sudah dibulatkan, jadi sisa pecahannya tidak boleh dianggap kepanjangan.
        self.g.text(text, rect(x, y, if t.wrap { w } else { w + 1.0 }, 10_000.0), t.top());
    }
    /// Ikon di tengah kotaknya.
    pub fn glyph(&self, icon: &str, r: Rect, t: Txt) {
        let t = Txt { align: crate::gfx::Align::Left, ..t };
        let (w, h) = self.size(icon, t, 0.0);
        self.write(icon, r.x + self.px.mid(r.w, w), r.y + self.px.mid(r.h, h), w, t);
    }

    // ---------------------------------------------------------------- bidang dan kontrol

    /// Bidang dengan garis tepi. Seperti `Border` di WPF, isiannya hanya sampai sisi dalam garisnya. `rim` mengganti warna garisnya.
    pub(super) fn face(&self, r: Rect, radius: f32, back: Back, rim: Option<Color>) {
        let (g, line, r) = (self.g, self.line(), self.px.snap(r));
        let (inner, round) = (r.inset(line, line), (radius - line / 2.0).max(0.0));
        match back {
            Back::Flat(c) => g.fill(inner, round, c),
            Back::Down((a, b)) => g.fade_fill(inner, round, a, b),
            Back::Slant((a, b), angle) => g.sweep(inner, round, &[a, b], angle),
        }
        match rim {
            Some(c) => g.frame(r.inset(line / 2.0, line / 2.0), radius, c, line),
            None => g.rim(r, radius, self.look.rim.0, self.look.rim.1, line),
        }
    }
    /// Menggambar sebagai satu kesatuan yang pudar, misalnya kontrol yang mati.
    pub(super) fn fade(&self, r: Rect, share: f32, draw: impl FnOnce()) {
        if share >= 1.0 { draw() } else { self.g.layer(r.inset(-8.0, -8.0), 0.0, share, |_| draw()) }
    }
    /// Yang sedang dipilih di daftar.
    pub(super) fn chosen(&self, r: Rect, radius: f32) {
        self.g.sweep(self.px.snap(r), radius, &[self.look.chosen.0, self.look.chosen.1], 25.0);
    }
    pub(super) fn wash(&self, r: Rect, radius: f32) {
        self.g.fill(self.px.snap(r), radius, self.look.wash);
    }
    /// Garis pemisah yang mengisi kotak ini.
    pub(super) fn edge(&self, r: Rect) {
        self.g.fill(self.px.snap(r), 0.0, self.look.hair);
    }
    /// Garis pemisah setebal satu garis mulai dari titik ini ke kanan.
    pub(super) fn hair(&self, x: f32, y: f32, w: f32) {
        self.edge(rect(x, y, w, self.line()));
    }
    /// Baris di daftar kiri.
    pub(super) fn tab(&self, r: Rect, chosen: bool) {
        let line = self.line();
        if chosen {
            self.face(r, 10.0, Back::Slant(self.look.chosen, 25.0), Some(self.look.edge));
        } else if self.over(r) {
            self.wash(r.inset(line, line), 10.0 - line / 2.0);
        }
    }

    fn snug(label: &str) -> Snug {
        if is_icon(label) { GLYPH } else { BUTTON }
    }
    fn label(&self, label: &str, size: f32, c: Color) -> Txt {
        if is_icon(label) { Txt { weight: 600, align: crate::gfx::Align::Left, ..Txt::icon(size, c) } } else { word(size, c).bold() }
    }
    /// Lebar tombol dengan tulisan ini.
    pub fn wide(&self, label: &str) -> f32 {
        self.wide_as(label, Self::snug(label))
    }
    pub fn wide_as(&self, label: &str, (size, pad): Snug) -> f32 {
        self.size(&t(label), self.label(label, size, WHITE), 0.0).0 + pad[0] * 2.0
    }
    /// Menggambar tombol; `call` perintahnya, supaya yang sedang ditekan tampak tertekan. `main` untuk tombol utama.
    pub fn button(&self, r: Rect, label: &str, on: bool, main: bool, call: Call) {
        self.push(r, label, Self::snug(label), on, main, Hit::Call(call));
    }
    pub fn small_button(&self, r: Rect, label: &str, call: Call) {
        self.push(r, label, SMALL, true, false, Hit::Call(call));
    }
    pub(super) fn press(&self, r: Rect, label: &str, on: bool, hit: Hit) {
        self.push(r, label, Self::snug(label), on, false, hit);
    }
    fn push(&self, r: Rect, label: &str, (size, pad): Snug, on: bool, main: bool, hit: Hit) {
        let over = on && self.lit(r, hit);
        let down = over && self.pressed.is_some();
        self.fade(r, if !on { 0.44 } else if down { 0.8 } else { 1.0 }, || {
            self.face(r, 8.0, if main { Back::Flat(self.look.accent) } else { Back::Down(self.look.button) }, None);
            if down {
                self.chosen(r, 8.0);
            } else if over {
                self.wash(r, 8.0);
            }
            let (label, ink) = (t(label), self.label(label, size, if main { self.look.on_accent } else { self.look.ink }));
            let (w, h) = self.size(&label, ink, 0.0);
            self.write(&label, r.x + self.px.at(pad[0] + (r.w - pad[0] * 2.0 - w) / 2.0), r.y + self.px.at(pad[1] + (r.h - pad[1] - pad[2] - h) / 2.0), w, ink);
        });
    }

    /// Bayangan lembut di bawah bulatan, seperti `DropShadowEffect`.
    fn shadow(&self, x: f32, y: f32, radius: f32, blur: f32, share: f32) {
        // Kepekatan di tepi yang diburamkan, tiap setengah simpangan baku dari dua di dalam sampai dua setengah di luar.
        const EDGE: [f32; 10] = [0.977, 0.933, 0.841, 0.691, 0.5, 0.309, 0.159, 0.067, 0.023, 0.0];
        let (soft, y) = (blur / 3.0, y + 1.1);
        let far = radius + soft * 2.5;
        let stops: Vec<(f32, Color)> = EDGE.iter().enumerate().map(|(i, a)| (((radius + soft * (i as f32 / 2.0 - 2.0)) / far).max(0.0), rgba(0, 255).fade(a * share))).collect();
        self.g.shine(rect(x - far, y - far, far * 2.0, far * 2.0), (x, y), (far, far), &stops);
    }
    /// Menggambar sakelar. `at` letak bolanya, 0 mati dan 1 menyala, lalu terang warnanya; `size` besar bolanya selagi ditekan.
    pub(super) fn switch_at(&self, r: Rect, (at, light): (f32, f32), size: (f32, f32), enabled: bool, hit: Hit) {
        let (g, look, over) = (self.g, self.look, enabled && self.lit(r, hit));
        self.fade(r, if enabled { 1.0 } else { 0.42 }, || {
            let rail = self.px.snap(rect(r.x, r.y + self.px.mid(r.h, 26.0), r.w, 26.0));
            g.fill(rail, 13.0, if over { look.off_over } else { look.off });
            g.fill(rail, 13.0, look.accent.fade(light.clamp(0.0, 1.0)));
            g.rim(rail, 13.0, look.rim.0, look.rim.1, self.line());
            let (x, y) = (r.x + 13.0 + 20.0 * at, rail.cy());
            self.shadow(x, y, 11.0 * (size.0 + size.1) / 2.0, 4.0, 0.26);
            g.oval(x, y, 11.0 * size.0, 11.0 * size.1, WHITE);
        });
    }
    /// Menggambar sakelar, di kotak seukuran `SWITCH`.
    pub fn switch(&self, r: Rect, on: bool, enabled: bool, call: Call) {
        let at = if on { 1.0 } else { 0.0 };
        self.switch_at(r, (at, at), (1.0, 1.0), enabled, Hit::Call(call));
    }
    /// Penggeser dengan nilai 0 sampai 1; `size` besarnya pegangan selagi ditahan.
    pub(super) fn slider(&self, r: Rect, value: f32, size: (f32, f32), enabled: bool, hit: Hit) {
        let (g, look) = (self.g, self.look);
        self.fade(r, if enabled { 1.0 } else { 0.42 }, || {
            let line = self.px.snap(rect(r.x + 4.0, r.y + self.px.mid(r.h, 5.0), r.w - 8.0, 5.0));
            let go = self.px.at((r.w - SLIDER.1) * value);
            g.fill(line, 2.5, look.off);
            g.fill(rect(line.x, line.y, go + 8.0, line.h), 2.5, look.accent);
            let (x, y) = (r.x + go + SLIDER.1 / 2.0, r.y + 16.0);
            // Pegangannya sebesar 24 x 30, lebih luas dari bulatannya.
            let over = enabled && self.lit(rect(x - 12.0, r.y + 1.0, 24.0, 30.0), hit);
            self.shadow(x, y, 8.5 * (size.0 + size.1) / 2.0, 5.0, 0.28);
            g.oval(x, y, 8.5 * size.0, 8.5 * size.1, WHITE);
            g.oval_ring(x, y, 8.5 * size.0, 8.5 * size.1, if over { look.mark } else { rgba(0, 0x18) }, 1.0);
        });
    }
    /// Kotak pilihan yang tertutup.
    pub(super) fn combo(&self, r: Rect, text: &str, open: bool, hit: Hit) {
        let rim = if open { Some(self.look.mark) } else { self.lit(r, hit).then_some(self.look.muted) };
        self.face(r, 8.0, Back::Down(self.look.button), rim);
        let (ink, room) = (word(13.5, self.look.ink).wrap(), r.w - 43.0);
        let h = self.size(text, ink, room).1;
        self.write(text, r.x + 12.0, r.y + self.px.at(6.0 + (r.h - 12.0 - h) / 2.0), room, ink);
        let (x, y) = (r.right() - 21.0, r.y + self.px.mid(r.h, 5.0));
        self.g.polygon(&ARROW.map(|(a, b)| (x + a, y + b)), self.look.muted);
    }
    /// Ikon berwarna di depan nama.
    pub(super) fn tile(&self, r: Rect, (glyph, color): (&str, &str)) {
        let (r, c) = (self.px.snap(r), hex(color));
        self.g.sweep(r, r.w * 0.28, &[c.mix(WHITE, 0.23), c], 80.0);
        self.glyph(glyph, r, Txt::icon(r.w * 0.61, WHITE));
    }
    /// Contoh warna yang bisa dipilih, di kotak 42 x 34. `focus` bila sedang dituju keyboard.
    pub fn swatch(&self, r: Rect, colors: &[Color], chosen: bool, focus: bool) {
        let fill = r.inset(4.5, 4.5);
        self.g.sweep(fill, 7.0, colors, 35.0);
        self.g.frame(fill, 7.0, rgba(0x808080, 0x60), 1.0);
        let ring = if chosen { self.look.mark } else if focus { self.look.ink } else if self.over(r) { self.look.muted } else { return };
        self.g.frame(r.inset(1.0, 1.0), 11.0, ring, 2.0);
    }
    /// Bulatan warna aksen, di kotak 34 x 34.
    pub(super) fn accent(&self, r: Rect, c: Color, chosen: bool) {
        let (g, at) = (self.g, self.px.mid(34.0, 25.0) + 12.5);
        g.dot(r.x + at, r.y + at, 12.0, c);
        g.circle(r.x + at, r.y + at, 12.0, rgba(0, 0x26), 1.0);
        if chosen || self.over(r) {
            g.circle(r.cx(), r.cy(), 15.0, if chosen { c } else { self.look.muted }, 2.0);
        }
        if chosen {
            let (x, y) = (r.x + 10.0, r.y + 12.0);
            g.curve(&[(x, y + 5.0), (x + 4.0, y + 9.0), (x + 12.0, y)], rgb(0x13161C), 2.0);
        }
    }
    /// Enam titik untuk menggeser barisnya, di kotak 18 x 26.
    pub(super) fn grip(&self, r: Rect) {
        let c = self.look.muted.fade(if self.over(r) { 1.0 } else { 0.6 });
        for i in 0..6 {
            self.g.dot(r.cx() + if i % 2 == 0 { -2.75 } else { 2.75 }, r.cy() + (i / 2 - 1) as f32 * 5.5, 1.4, c);
        }
    }
    /// Batang gulir selebar 10 di kotak ini. `most` sejauh apa isinya bisa digulir; mengembalikan letak pegangannya.
    pub(super) fn bar(&self, r: Rect, scroll: f32, most: f32, held: bool) -> Rect {
        let (at, tall) = thumb(r.h, scroll, most);
        let grip = rect(r.x, r.y + self.px.at(at), r.w, self.px.at(tall));
        let share = if held || self.over(r) { 0.86 } else { 0.42 };
        self.g.fill(self.px.snap(grip.inset(3.0, 3.0)), 2.0, self.look.muted.fade(share));
        grip
    }
}

/// Letak dan tinggi pegangan batang gulir di jalur setinggi `view`.
pub(super) fn thumb(view: f32, scroll: f32, most: f32) -> (f32, f32) {
    let tall = (view * view / (view + most)).max(8.0).min(view);
    ((view - tall) * (scroll / most.max(0.001)).clamp(0.0, 1.0), tall)
}

/// Panah kotak pilihan: garis setebal 1,5 dengan ujung rata dan siku membulat.
const ARROW: [(f32, f32); 11] = [(0.53, -0.53), (4.0, 2.94), (7.47, -0.53), (8.53, 0.53), (4.53, 4.53), (4.29, 4.69), (4.0, 4.75), (3.71, 4.69), (3.47, 4.53), (-0.53, 0.53), (0.53, -0.53)];

/// Tombol berisi huruf ikon Windows, bukan tulisan.
fn is_icon(label: &str) -> bool {
    label.starts_with(|c| ('\u{E000}'..='\u{F8FF}').contains(&c))
}

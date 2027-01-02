#!/usr/bin/env python3
"""Mouse, keyboard, dan kamera tiruan di GNOME Shell, lewat D-Bus miliknya: gnome.py <folder foto> <perintah>...

Perintahnya: siap, foto:<nama>, ke:<x>,<y>, klik, ketik:<teks>, tombol:<nama>, tunggu:<detik>.
"""
import subprocess
import sys
import time

from gi.repository import Gio, GLib

BUS = Gio.bus_get_sync(Gio.BusType.SESSION)
REMOTE = "org.gnome.Mutter.RemoteDesktop"
# Ukuran layar tiruannya di gnome.sh.
SIZE = (1440, 900)
KEYS = {"Return": 0xFF0D, "Escape": 0xFF1B, "Control_L": 0xFFE3, "Alt_L": 0xFFE9}


def call(to, path, face, name, args=None):
    return BUS.call_sync(to, path, face, name, args, None, Gio.DBusCallFlags.NONE, 15000, None).unpack()


def shell(code):
    return call("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "Eval", GLib.Variant("(s)", (code,)))


# Sesinya hilang begitu sambungannya putus, jadi semua perintah dijalankan dalam satu proses.
session = call(REMOTE, "/org/gnome/Mutter/RemoteDesktop", REMOTE, "CreateSession")[0]


def tell(name, form, *values):
    call(REMOTE, session, REMOTE + ".Session", name, GLib.Variant(form, values) if form else None)


def press(key, hold=0.03):
    tell("NotifyKeyboardKeysym", "(ub)", key, True)
    time.sleep(hold)
    tell("NotifyKeyboardKeysym", "(ub)", key, False)


tell("Start", None)
folder = sys.argv[1]
for step in sys.argv[2:]:
    what, _, rest = step.partition(":")
    if what == "siap":
        # GNOME membuka ikhtisarnya saat baru mulai.
        print("ikhtisar:", shell("Main.overview.hide(); Main.sessionMode.currentMode"))
        time.sleep(1.5)
    elif what == "foto":
        done = call("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot", "org.gnome.Shell.Screenshot", "Screenshot", GLib.Variant("(bbs)", (True, False, f"{folder}/{rest}.png")))
        print("foto", rest, done[0])
    elif what == "ke":
        x, y = (float(v) for v in rest.split(","))
        # Dihitung dari pojok kanan bawah, karena pojok kiri atas membuka ikhtisar GNOME.
        tell("NotifyPointerMotionRelative", "(dd)", 5000.0, 5000.0)
        tell("NotifyPointerMotionRelative", "(dd)", x - SIZE[0] + 5, y - SIZE[1] + 1)
        time.sleep(0.05)
        tell("NotifyPointerMotionRelative", "(dd)", -4.0, 0.0)
    elif what == "klik":
        for down in (True, False):
            tell("NotifyPointerButton", "(ib)", 0x110, down)
            time.sleep(0.05)
    elif what == "ketik":
        for letter in rest:
            press(ord(letter))
            time.sleep(0.03)
    elif what == "tombol":
        keys = [KEYS.get(k) or ord(k) for k in rest.split("+")]
        for k in keys:
            tell("NotifyKeyboardKeysym", "(ub)", k, True)
        for k in reversed(keys):
            tell("NotifyKeyboardKeysym", "(ub)", k, False)
    elif what == "periksa":
        # Siapa yang menerima mouse-nya menurut GNOME, lalu menurut XWayland.
        x, y = rest.split(",")
        print("GNOME:", shell(f"const [x, y] = global.get_pointer(); x + ',' + y + ' ' + global.stage.get_actor_at_pos(1, {x}, {y})"))
        print("jendela:", shell("global.get_window_actors().map(a => { const r = a.meta_window.get_frame_rect(), b = a.meta_window.get_buffer_rect(); return [a.meta_window.get_title(), a.meta_window.get_window_type(), a.meta_window.get_layer(), a.visible, a.reactive, r.x, r.y, r.width, r.height, b.x, b.y, b.width, b.height].join(' ') }).join(' | ')"))
        sys.stdout.flush()
        subprocess.run("xdotool getmouselocation; id=$(xdotool search --name '^HanzDeck$' | tail -1); echo notch $id; xwininfo -id $id -shape -events | grep -v '^$'; xwininfo -root -tree | head -40", shell=True)
    elif what == "tunggu":
        time.sleep(float(rest))

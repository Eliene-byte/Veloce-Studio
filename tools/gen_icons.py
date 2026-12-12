#!/usr/bin/env python3
"""Gera os ícones nativos do Veloce Studio a partir da arte do obturador-V
(assets/icons/veloce-logo.svg): PNGs, ICO (PNG embutido) e SVGs de empacotamento."""
import math, struct, zlib, pathlib

DARK = (0x12, 0x12, 0x14, 255)
PANEL = (0x1B, 0x1B, 0x1F, 255)
BORDER = (0x2A, 0x2A, 0x32, 255)
CYAN = (0x00, 0xE5, 0xFF, 255)
BLUE = (0x00, 0x77, 0xFF, 255)

def grad(t):
    return tuple(int(CYAN[i] + (BLUE[i] - CYAN[i]) * t) for i in range(3)) + (255,)

def inside_poly(x, y, poly):
    c = False
    n = len(poly)
    j = n - 1
    for i in range(n):
        xi, yi = poly[i]; xj, yj = poly[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi + 1e-12) + xi:
            c = not c
        j = i
    return c

def render(size):
    base = min(size, 512)
    ss = 2 if base >= 256 else 4
    n = base * ss
    img = [[None] * n for _ in range(n)]
    cx = cy = n / 2
    ring_r = n * 0.344
    ring_w = n * 0.055
    v_top = n * 0.258; v_bot = n * 0.742
    vx1 = n * 0.293; vx2 = n * 0.707
    w = n * 0.114
    for j in range(n):
        for i in range(n):
            x = i + 0.5; y = j + 0.5
            r = math.hypot(x - cx, y - cy)
            px = DARK
            if r <= n * 0.46:  # disco interno
                px = PANEL
            # lâminas do obturador (triângulos escuros)
            for tri in (((cx, cy), (cx, n * 0.19), (n * 0.767, n * 0.344)),
                        ((cx, cy), (n * 0.807, cy), (n * 0.648, n * 0.773)),
                        ((cx, cy), (n * 0.234, n * 0.656), (n * 0.234, n * 0.344))):
                if inside_poly(x, y, tri):
                    px = BORDER
            if abs(r - ring_r) <= ring_w / 2:  # anel
                t = min(1.0, max(0.0, (x / n + y / n) / 2))
                px = grad(t)
            # V: dois traços grossos
            def bar(x1, y1, x2, y2, half):
                dx, dy = x2 - x1, y2 - y1
                L2 = dx * dx + dy * dy + 1e-12
                tpar = max(0.0, min(1.0, ((x - x1) * dx + (y - y1) * dy) / L2))
                px_, py_ = x1 + tpar * dx, y1 + tpar * dy
                return math.hypot(x - px_, y - py_) <= half
            if bar(vx1, v_top, cx, v_bot, w) or bar(vx2, v_top, cx, v_bot, w):
                t = min(1.0, max(0.0, (y - v_top) / (v_bot - v_top)))
                px = grad(t)
            if math.hypot(x - cx, y - v_bot) <= n * 0.05:  # vértice
                px = CYAN
            img[j][i] = px
    # downsample ss x ss -> base, depois upscale por repeticao para size
    small = []
    for j in range(base):
        row = bytearray()
        for i in range(base):
            r = g = b = a = 0
            for sj in range(ss):
                for si in range(ss):
                    p = img[j * ss + sj][i * ss + si]
                    r += p[0]; g += p[1]; b += p[2]; a += p[3]
            k = ss * ss
            row += bytes((r // k, g // k, b // k, a // k))
        small.append(bytes(row))
    if size == base:
        return small
    out = []
    for j in range(size):
        src = small[j * base // size]
        row = bytearray()
        for i in range(size):
            o = (i * base // size) * 4
            row += src[o:o + 4]
        out.append(bytes(row))
    return out

def png_bytes(rows):
    size = len(rows)
    raw = b"".join(b"\x00" + r for r in rows)
    def chunk(tag, data):
        c = tag + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

def ico_bytes(sizes):
    entries = b""
    blobs = b""
    for s in sizes:
        blob = png_bytes(render(s))
        w = 0 if s == 256 else s
        entries += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(blob), 6 + 16 * len(sizes) + len(blobs))
        blobs += blob
    return struct.pack("<HHH", 0, 1, len(sizes)) + entries + blobs

SVG_APP = '''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{w}" height="{h}">
  <defs>
    <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#00E5FF"/><stop offset="1" stop-color="#0077FF"/>
    </linearGradient>
    <linearGradient id="g2" x1="0" y1="1" x2="1" y2="0">
      <stop offset="0" stop-color="#00E5FF"/><stop offset="1" stop-color="#0077FF"/>
    </linearGradient>
  </defs>
  <rect x="0" y="0" width="512" height="512" rx="96" fill="#121214"/>
  <circle cx="256" cy="256" r="176" fill="none" stroke="url(#g)" stroke-width="28"/>
  <polygon points="256,256 256,96 392,176" fill="#1B1B1F" stroke="#2A2A32" stroke-width="4"/>
  <polygon points="256,256 412,256 332,396" fill="#1B1B1F" stroke="#2A2A32" stroke-width="4"/>
  <polygon points="256,256 120,336 120,176" fill="#1B1B1F" stroke="#2A2A32" stroke-width="4"/>
  <path d="M150 132 L208 132 L292 380 L234 380 Z" fill="url(#g)"/>
  <path d="M362 132 L304 132 L220 380 L278 380 Z" fill="url(#g2)"/>
  <circle cx="256" cy="380" r="26" fill="#00E5FF"/>
</svg>
'''

if __name__ == "__main__":
    root = pathlib.Path("assets/app-icon")
    (root / "veloce-1024.png").write_bytes(png_bytes(render(1024)))
    print("veloce-1024.png ok")
    (root / "veloce.ico").write_bytes(ico_bytes([16, 24, 32, 48, 64, 128, 256]))
    print("veloce.ico ok")
    for s in (16, 24, 32, 48, 64, 128, 256, 512):
        d = root / "hicolor" / f"{s}x{s}" / "apps"
        d.mkdir(parents=True, exist_ok=True)
        (d / "ai.storyteller.veloce.png").write_bytes(png_bytes(render(s)))
    print("hicolor ok")
    (root / "veloce.svg").write_text(SVG_APP, encoding="utf-8")
    (root / "veloce-small.svg").write_text(SVG_APP, encoding="utf-8")
    sc = root / "hicolor" / "scalable" / "apps"
    sc.mkdir(parents=True, exist_ok=True)
    (sc / "ai.storyteller.veloce.svg").write_text(SVG_APP, encoding="utf-8")
    print("svgs de empacotamento ok")

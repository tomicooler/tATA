#!/usr/bin/env python3
"""
Exact analytical, 100% watertight manifold binary STL generator for the tATA case.

Produces:
  - case/tata_case_bottom.stl
  - case/tata_case_lid.stl (pre-oriented upside-down on Z=0 for support-free FDM)
  - case/tata_case_battery_spacer.stl

All dimensions match case/blueprint.md and case/tata_case.scad exactly (units: mm).
Runs strict topological manifold checks (0 boundary edges, 0 non-manifold edges,
consistent outward winding, positive signed volume, 0 degenerate triangles).
"""

from __future__ import annotations

import math
import os
import struct
from collections import defaultdict
from pathlib import Path
from typing import Iterable, List, Sequence, Tuple

import numpy as np

# =============================================================================
# Parameters (mm) — must match blueprint.md & tata_case.scad
# =============================================================================
WALL = 2.5
FLOOR_T = 2.5
LID_T = 3.0
R_OUT = 4.0
N_CORNER_ARC = 12  # segments per 90-deg outer corner
N_CIRCLE = 32      # segments per circular hole

X_IN = 122.0
Y_IN = 72.0
Z_IN = 34.0

X_OUT = X_IN + 2.0 * WALL   # 127.0
Y_OUT = Y_IN + 2.0 * WALL   # 77.0
Z_OUT = Z_IN + FLOOR_T      # 36.5

BOSS_SIZE = 7.5
BOSS_END = WALL + BOSS_SIZE  # 10.0
BOSS_CX = WALL + BOSS_SIZE / 2.0  # 6.25
BOSS_CY = WALL + BOSS_SIZE / 2.0  # 6.25
PILOT_R = 2.8 / 2.0          # 1.4
PILOT_H = 14.0

LID_HOLE_R = 3.4 / 2.0       # 1.7
LID_CS_R = 6.0 / 2.0         # 3.0
LID_CS_H = LID_CS_R - LID_HOLE_R  # 1.3 (45 deg)

LIP_CLEAR = 0.25
LIP_W = 1.8
LIP_H = 2.5

# Engraved tATA logo on lid outer top face (from app/tataicons/logo-watcher-sms-512x512.png)
LOGO_ENGRAVE_DEPTH = 0.60     # 3 layers @ 0.20 mm; leaves 2.40 mm solid lid thickness
LOGO_TARGET_W = 68.0          # mm wide, centered on lid (aspect ~1.354 -> ~50.2 mm tall)
LOGO_BOX_X0 = 27.5            # outer planar patch bounds on lid top face
LOGO_BOX_X1 = 99.5
LOGO_BOX_Y0 = 11.4
LOGO_BOX_Y1 = 65.6
LOGO_PNG_REL = Path("app/tataicons/logo-watcher-sms-512x512.png")

# Port specs (absolute coordinates)
USBC_Y_CENTER = WALL + 26.5   # 29.0
USBC_Z_CENTER = FLOOR_T + 29.0  # 31.5
USBC_W = 11.6
USBC_H = 6.6
USBC_Y0 = USBC_Y_CENTER - USBC_W / 2.0  # 23.2
USBC_Y1 = USBC_Y_CENTER + USBC_W / 2.0  # 34.8
USBC_Z0 = USBC_Z_CENTER - USBC_H / 2.0  # 28.2
USBC_Z1 = USBC_Z_CENTER + USBC_H / 2.0  # 34.8

CRADLE_DEPTH = 9.0            # x = 2.5 .. 11.5
CHEEK_T = 1.6
CHEEK_H = 4.0
CRADLE_Y0 = USBC_Y0 - CHEEK_T  # 21.6
CRADLE_Y1 = USBC_Y1 + CHEEK_T  # 36.4
CRADLE_Z_BOT = USBC_Z0 - CRADLE_DEPTH  # 19.2 (45 deg gusset)
CRADLE_Z_TOP = USBC_Z0 + CHEEK_H       # 32.2

SMA_R = 7.3 / 2.0             # 3.65
SMA_PATCH_HALF = 6.0          # 12x12 mm square patch around SMA hole
GSM_X = WALL + 105.0          # 107.5 (-Y wall)
GSM_Z = FLOOR_T + 17.5        # 20.0
GPS_Y = WALL + 48.0           # 50.5 (+X wall)
GPS_Z = FLOOR_T + 17.5        # 20.0

# Internal vertical ribs/posts: (x0_in, x1_in, y0_in, y1_in, height_in)
INTERNAL_RIBS: List[Tuple[float, float, float, float, float]] = [
    # 4 Pico + SIM868 alignment posts (25.0 mm clear width y_in = 14.0..39.0)
    (22.0, 32.0, 12.4, 14.0, 14.0),
    (58.0, 68.0, 12.4, 14.0, 14.0),
    (22.0, 32.0, 39.0, 40.6, 14.0),
    (58.0, 68.0, 39.0, 40.6, 14.0),
    # 2 Bluetooth antenna floor retaining clips (-Y channel, 5.4 mm slot)
    (22.0, 28.0, 5.4, 7.0, 7.0),
    (56.0, 62.0, 5.4, 7.0, 7.0),
    # Speaker front stop rib (starts flush with front-right boss x_in = 7.5)
    (7.5, 9.1, 46.0, 63.0, 8.0),
    # Speaker / Battery divider wall (5.4 mm wire notch at y_in = 40.6..46.0)
    (30.0, 31.6, 46.0, 72.0, 14.0),
    # Rear battery stop wall (5.4 mm GNSS notch at y_in = 40.6..46.0)
    (100.0, 101.6, 46.0, 72.0, 16.0),
]


# =============================================================================
# Exact Manifold Mesh Builder & Validator
# =============================================================================
class ManifoldMesh:
    """Vertex-deduplicated triangle mesh with strict topological verification."""

    def __init__(self, quant: float = 1e-5) -> None:
        self.quant = quant
        self.verts: List[Tuple[float, float, float]] = []
        self._vmap: dict[Tuple[int, int, int], int] = {}
        self.tris: List[Tuple[int, int, int]] = []

    def add_vertex(self, x: float, y: float, z: float) -> int:
        key = (round(x / self.quant), round(y / self.quant), round(z / self.quant))
        idx = self._vmap.get(key)
        if idx is None:
            idx = len(self.verts)
            self._vmap[key] = idx
            self.verts.append((key[0] * self.quant, key[1] * self.quant, key[2] * self.quant))
        return idx

    def add_tri(self, p0: Tuple[float, float, float],
                p1: Tuple[float, float, float],
                p2: Tuple[float, float, float]) -> None:
        i0 = self.add_vertex(*p0)
        i1 = self.add_vertex(*p1)
        i2 = self.add_vertex(*p2)
        if i0 == i1 or i1 == i2 or i2 == i0:
            return
        self.tris.append((i0, i1, i2))

    def add_quad(self, p0: Tuple[float, float, float],
                 p1: Tuple[float, float, float],
                 p2: Tuple[float, float, float],
                 p3: Tuple[float, float, float]) -> None:
        """Add CCW quad (p0, p1, p2, p3) split into 2 triangles."""
        self.add_tri(p0, p1, p2)
        self.add_tri(p0, p2, p3)

    def transform(self, fn) -> "ManifoldMesh":
        out = ManifoldMesh(self.quant)
        new_verts = [fn(*v) for v in self.verts]
        for i0, i1, i2 in self.tris:
            out.add_tri(new_verts[i0], new_verts[i1], new_verts[i2])
        return out

    def verify(self, name: str, expected_bbox: Tuple[float, float, float] | None = None) -> dict:
        v = np.array(self.verts, dtype=np.float64)
        t = np.array(self.tris, dtype=np.int64)
        assert len(t) > 0, f"{name}: empty mesh"

        # 1. Check degenerate triangles
        p0, p1, p2 = v[t[:, 0]], v[t[:, 1]], v[t[:, 2]]
        cross = np.cross(p1 - p0, p2 - p0)
        areas = 0.5 * np.linalg.norm(cross, axis=1)
        min_area = float(areas.min())
        degen = int(np.sum(areas <= 1e-10))
        assert degen == 0, f"{name}: {degen} degenerate triangles (min area={min_area})"

        # 2. Signed volume (must be > 0 for outward normals)
        signed_vol = float(np.sum(np.einsum("ij,ij->i", p0, cross)) / 6.0)
        assert signed_vol > 0, f"{name}: non-positive signed volume {signed_vol:.3f} (inverted normals)"

        # 3. Strict watertight 2-manifold check on half-edges
        directed = defaultdict(int)
        undirected = defaultdict(int)
        for i0, i1, i2 in self.tris:
            for a, b in ((i0, i1), (i1, i2), (i2, i0)):
                directed[(a, b)] += 1
                undirected[(min(a, b), max(a, b))] += 1

        boundary = [e for e, c in undirected.items() if c == 1]
        non_manifold = [e for e, c in undirected.items() if c != 2]
        bad_winding = [e for e, c in directed.items() if c != 1 or directed.get((e[1], e[0]), 0) != 1]

        assert len(boundary) == 0, f"{name}: {len(boundary)} boundary edges (sample: {boundary[:5]})"
        assert len(non_manifold) == 0, f"{name}: {len(non_manifold)} non-manifold edges (sample: {non_manifold[:5]})"
        assert len(bad_winding) == 0, f"{name}: {len(bad_winding)} winding-mismatched edges (sample: {bad_winding[:5]})"

        # 4. Bounding box check
        bmin = v.min(axis=0)
        bmax = v.max(axis=0)
        dims = bmax - bmin
        if expected_bbox is not None:
            for axis, (got, exp) in enumerate(zip(dims, expected_bbox)):
                assert abs(got - exp) < 1e-3, f"{name}: axis {axis} dim {got:.4f} != expected {exp:.4f}"

        stats = {
            "name": name,
            "vertices": len(self.verts),
            "triangles": len(self.tris),
            "volume_cm3": signed_vol / 1000.0,
            "bbox_min": tuple(round(float(x), 4) for x in bmin),
            "bbox_max": tuple(round(float(x), 4) for x in bmax),
            "dims_mm": tuple(round(float(x), 4) for x in dims),
        }
        return stats

    def write_binary_stl(self, path: Path) -> None:
        v = np.array(self.verts, dtype=np.float64)
        header = f"tATA 3D Printable Case - {path.name}".encode("ascii")[:80].ljust(80, b"\x00")
        with open(path, "wb") as f:
            f.write(header)
            f.write(struct.pack("<I", len(self.tris)))
            for i0, i1, i2 in self.tris:
                p0, p1, p2 = v[i0], v[i1], v[i2]
                n = np.cross(p1 - p0, p2 - p0)
                norm = np.linalg.norm(n)
                if norm > 0:
                    n = n / norm
                f.write(struct.pack(
                    "<12fH",
                    float(n[0]), float(n[1]), float(n[2]),
                    float(p0[0]), float(p0[1]), float(p0[2]),
                    float(p1[0]), float(p1[1]), float(p1[2]),
                    float(p2[0]), float(p2[1]), float(p2[2]),
                    0,
                ))


# =============================================================================
# Geometry Primitives (Exact Shared-Edge Patches)
# =============================================================================
def unique_sorted(vals: Iterable[float], tol: float = 1e-4) -> List[float]:
    s = sorted(vals)
    out: List[float] = []
    for x in s:
        if not out or abs(x - out[-1]) > tol:
            out.append(round(x, 5))
    return out


def corner_arc_pts(corner: str, x_max: float = X_OUT, y_max: float = Y_OUT,
                   r: float = R_OUT, n: int = N_CORNER_ARC) -> List[Tuple[float, float]]:
    """Return outer arc points in CCW order around the box perimeter."""
    if corner == "SE":
        cx, cy, a0, a1 = x_max - r, r, -math.pi / 2, 0.0
    elif corner == "NE":
        cx, cy, a0, a1 = x_max - r, y_max - r, 0.0, math.pi / 2
    elif corner == "NW":
        cx, cy, a0, a1 = r, y_max - r, math.pi / 2, math.pi
    elif corner == "SW":
        cx, cy, a0, a1 = r, r, math.pi, 1.5 * math.pi
    else:
        raise ValueError(corner)
    return [
        (cx + r * math.cos(a0 + (a1 - a0) * k / n),
         cy + r * math.sin(a0 + (a1 - a0) * k / n))
        for k in range(n + 1)
    ]


def circle_ring_2d(cx: float, cy: float, r: float, n: int = N_CIRCLE,
                   ccw: bool = True) -> List[Tuple[float, float]]:
    pts = []
    for k in range(n):
        ang = (2.0 * math.pi * k / n) if ccw else (-2.0 * math.pi * k / n)
        pts.append((cx + r * math.cos(ang), cy + r * math.sin(ang)))
    return pts


def triangulate_polygon_with_hole_2d(
    outer_ccw: Sequence[Tuple[float, float]],
    hole_cx: float,
    hole_cy: float,
    hole_r: float,
    n_hole: int = N_CIRCLE,
) -> List[Tuple[Tuple[float, float], Tuple[float, float], Tuple[float, float]]]:
    """
    Exact star-triangulation of a convex-like outer polygon (CCW) containing a
    strictly interior circle centered at (hole_cx, hole_cy) of radius hole_r.

    Each outer edge connects to the angularly matching inner circle vertices so
    there are zero crossings and every outer boundary edge is preserved verbatim.
    """
    m = len(outer_ccw)
    hole = circle_ring_2d(hole_cx, hole_cy, hole_r, n_hole, ccw=True)

    # Compute angles of outer vertices around hole center
    outer_ang = [math.atan2(y - hole_cy, x - hole_cx) % (2.0 * math.pi) for x, y in outer_ccw]
    # Map each outer vertex to its nearest hole vertex index
    outer_hidx = [int(round(a / (2.0 * math.pi) * n_hole)) % n_hole for a in outer_ang]

    tris: List[Tuple[Tuple[float, float], Tuple[float, float], Tuple[float, float]]] = []
    for i in range(m):
        p0 = outer_ccw[i]
        p1 = outer_ccw[(i + 1) % m]
        h0 = outer_hidx[i]
        h1 = outer_hidx[(i + 1) % m]
        # Walk CCW along hole from h0 to h1
        steps = (h1 - h0) % n_hole
        if steps == 0:
            # Outer edge shares same nearest hole vertex: single triangle
            tris.append((p0, p1, hole[h0]))
        else:
            # Connect p0 -> p1 -> hole[h1], and fan p0 across hole[h0..h1]
            # Wait: check winding! For CCW area between outer (CCW) and hole (CW):
            # (p0, p1, hole[h1]) has positive area if outer is CCW.
            # And for each step k = 0..steps-1: (p0, hole[cur+1], hole[cur])!
            # Let's verify sign: vector p0->hole[cur] points inward; rotating CCW
            # around hole goes cur -> cur+1, so from p0 looking inward, hole[cur] is
            # to the right and hole[cur+1] is to the left -> (p0, hole[cur+1], hole[cur]) is CCW!
            tris.append((p0, p1, hole[h1]))
            cur = h0
            for _ in range(steps):
                nxt = (cur + 1) % n_hole
                tris.append((p0, hole[nxt], hole[cur]))
                cur = nxt
    return tris


def add_planar_2d_tris(
    mesh: ManifoldMesh,
    tris_2d: Sequence[Tuple[Tuple[float, float], Tuple[float, float], Tuple[float, float]]],
    to_3d,
    flip: bool = False,
) -> None:
    for a, b, c in tris_2d:
        pa, pb, pc = to_3d(*a), to_3d(*b), to_3d(*c)
        if flip:
            mesh.add_tri(pa, pc, pb)
        else:
            mesh.add_tri(pa, pb, pc)


def add_cylinder_wall(
    mesh: ManifoldMesh,
    ring0: Sequence[Tuple[float, float, float]],
    ring1: Sequence[Tuple[float, float, float]],
    flip: bool = False,
) -> None:
    n = len(ring0)
    for k in range(n):
        kn = (k + 1) % n
        if flip:
            mesh.add_quad(ring0[k], ring0[kn], ring1[kn], ring1[k])
        else:
            mesh.add_quad(ring0[k], ring1[k], ring1[kn], ring0[kn])


def add_rect_patch_with_hole(
    mesh: ManifoldMesh,
    u0: float, u1: float, v0: float, v1: float,
    cu: float, cv: float, r: float,
    to_3d,
    u_grid: Sequence[float],
    v_grid: Sequence[float],
    flip: bool = False,
    n: int = N_CIRCLE,
) -> None:
    """Emit flat rectangle [u0,u1]x[v0,v1] with a circular hole (cu,cv,r),
    subdividing its 4 outer edges along u_grid/v_grid to match adjacent walls."""
    us = [u0] + [u for u in u_grid if u0 + 1e-4 < u < u1 - 1e-4] + [u1]
    vs = [v0] + [v for v in v_grid if v0 + 1e-4 < v < v1 - 1e-4] + [v1]
    outer: List[Tuple[float, float]] = []
    outer.extend((u, v0) for u in us[:-1])
    outer.extend((u1, v) for v in vs[:-1])
    outer.extend((u, v1) for u in reversed(us[1:]))
    outer.extend((u0, v) for v in reversed(vs[1:]))
    tris = triangulate_polygon_with_hole_2d(outer, cu, cv, r, n)
    add_planar_2d_tris(mesh, tris, to_3d, flip=flip)


def corner_block_outer_loop(
    corner: str,
    xs: Sequence[float] = (),
    ys: Sequence[float] = (),
    b_size: float = BOSS_END,
) -> List[Tuple[float, float]]:
    """
    CCW outer boundary of a 10x10 mm corner block (rounded outer corner R=4.0),
    including all intermediate grid points on its straight inner edges so
    adjacent rim strips and vertical boss faces match vertex-for-vertex.
    """
    b = b_size  # 10.0
    w = WALL    # 2.5

    def seg_x(x_start: float, x_end: float, y_const: float) -> List[Tuple[float, float]]:
        lo, hi = min(x_start, x_end), max(x_start, x_end)
        mids = [x for x in xs if lo + 1e-4 < x < hi - 1e-4]
        if x_end < x_start:
            mids = list(reversed(mids))
        return [(x_start, y_const)] + [(x, y_const) for x in mids]

    def seg_y(x_const: float, y_start: float, y_end: float) -> List[Tuple[float, float]]:
        lo, hi = min(y_start, y_end), max(y_start, y_end)
        mids = [y for y in ys if lo + 1e-4 < y < hi - 1e-4]
        if y_end < y_start:
            mids = list(reversed(mids))
        return [(x_const, y_start)] + [(x_const, y) for y in mids]

    if corner == "SW":
        arc = corner_arc_pts("SW")  # (0,4) -> (4,0)
        return (
            [(0.0, b)] + arc
            + seg_y(b, 0.0, w) + seg_y(b, w, b)
            + seg_x(b, w, b) + seg_x(w, 0.0, b)
        )
    elif corner == "SE":
        arc = corner_arc_pts("SE")  # (123,0) -> (127,4)
        return (
            [(X_OUT - b, 0.0)] + arc
            + seg_x(X_OUT, X_OUT - w, b) + seg_x(X_OUT - w, X_OUT - b, b)
            + seg_y(X_OUT - b, b, w) + seg_y(X_OUT - b, w, 0.0)
        )
    elif corner == "NE":
        arc = corner_arc_pts("NE")  # (127,73) -> (123,77)
        return (
            [(X_OUT, Y_OUT - b)] + arc
            + seg_y(X_OUT - b, Y_OUT, Y_OUT - w) + seg_y(X_OUT - b, Y_OUT - w, Y_OUT - b)
            + seg_x(X_OUT - b, X_OUT - w, Y_OUT - b) + seg_x(X_OUT - w, X_OUT, Y_OUT - b)
        )
    elif corner == "NW":
        arc = corner_arc_pts("NW")  # (4,77) -> (0,73)
        return (
            [(b, Y_OUT)] + arc
            + seg_x(0.0, w, Y_OUT - b) + seg_x(w, b, Y_OUT - b)
            + seg_y(b, Y_OUT - b, Y_OUT - w) + seg_y(b, Y_OUT - w, Y_OUT)
        )
    raise ValueError(corner)


# =============================================================================
# Mesh 1: Bottom Enclosure Shell
# =============================================================================
def build_bottom_case() -> ManifoldMesh:
    mesh = ManifoldMesh()

    # --- 1. Master X, Y, Z grids ---
    xs_set = {
        WALL, BOSS_END, X_OUT - BOSS_END, X_OUT - WALL,
        GSM_X - SMA_PATCH_HALF, GSM_X + SMA_PATCH_HALF,
    }
    ys_set = {
        WALL, BOSS_END, Y_OUT - BOSS_END, Y_OUT - WALL,
        CRADLE_Y0, USBC_Y0, USBC_Y1, CRADLE_Y1,
        GPS_Y - SMA_PATCH_HALF, GPS_Y + SMA_PATCH_HALF,
    }
    zs_set = {
        FLOOR_T, Z_OUT,
        CRADLE_Z_BOT, USBC_Z0, CRADLE_Z_TOP, USBC_Z1,
        GSM_Z - SMA_PATCH_HALF, GSM_Z + SMA_PATCH_HALF,
        GPS_Z - SMA_PATCH_HALF, GPS_Z + SMA_PATCH_HALF,
    }
    for x0i, x1i, y0i, y1i, hi in INTERNAL_RIBS:
        xs_set.add(WALL + x0i)
        xs_set.add(WALL + x1i)
        ys_set.add(WALL + y0i)
        ys_set.add(WALL + y1i)
        zs_set.add(FLOOR_T + hi)

    xs = unique_sorted(xs_set)
    ys = unique_sorted(ys_set)
    zs = unique_sorted(zs_set)

    # Outer straight-wall grids include outer fillet boundaries (R_OUT, X_OUT-R_OUT)
    # and corner-block seams (BOSS_END, X_OUT-BOSS_END)
    xs_outer = unique_sorted([R_OUT, X_OUT - R_OUT] + [x for x in xs if BOSS_END - 1e-4 <= x <= X_OUT - BOSS_END + 1e-4])
    ys_outer = unique_sorted([R_OUT, Y_OUT - R_OUT] + [y for y in ys if BOSS_END - 1e-4 <= y <= Y_OUT - BOSS_END + 1e-4])

    # --- 2. Build interior heightfield H[ix][iy] ---
    nx = len(xs) - 1
    ny = len(ys) - 1
    # Value is top Z of cell (FLOOR_T for floor, FLOOR_T+h for rib, Z_OUT for corner boss)
    H = [[FLOOR_T for _ in range(ny)] for _ in range(nx)]
    is_boss = [[False for _ in range(ny)] for _ in range(nx)]

    for ix in range(nx):
        xm = 0.5 * (xs[ix] + xs[ix + 1])
        for iy in range(ny):
            ym = 0.5 * (ys[iy] + ys[iy + 1])
            # Corner bosses
            in_left = xm < BOSS_END
            in_right = xm > X_OUT - BOSS_END
            in_bot = ym < BOSS_END
            in_top = ym > Y_OUT - BOSS_END
            if (in_left or in_right) and (in_bot or in_top):
                H[ix][iy] = Z_OUT
                is_boss[ix][iy] = True
                continue
            for x0i, x1i, y0i, y1i, hi in INTERNAL_RIBS:
                if (WALL + x0i) < xm < (WALL + x1i) and (WALL + y0i) < ym < (WALL + y1i):
                    H[ix][iy] = max(H[ix][iy], FLOOR_T + hi)

    # Helper: emit vertical strip subdivided by `zs` between z_low and z_high
    def add_vertical_strip(p_start: Tuple[float, float], p_end: Tuple[float, float],
                           z_lo: float, z_hi: float) -> None:
        if z_hi <= z_lo + 1e-6:
            return
        z_pts = [z for z in zs if z_lo - 1e-5 <= z <= z_hi + 1e-5]
        if abs(z_pts[0] - z_lo) > 1e-5:
            z_pts.insert(0, z_lo)
        if abs(z_pts[-1] - z_hi) > 1e-5:
            z_pts.append(z_hi)
        for k in range(len(z_pts) - 1):
            za, zb = z_pts[k], z_pts[k + 1]
            mesh.add_quad(
                (p_start[0], p_start[1], za),
                (p_end[0], p_end[1], za),
                (p_end[0], p_end[1], zb),
                (p_start[0], p_start[1], zb),
            )

    # --- 3. Emit interior floor & rib tops + internal vertical faces ---
    for ix in range(nx):
        x0, x1 = xs[ix], xs[ix + 1]
        for iy in range(ny):
            y0, y1 = ys[iy], ys[iy + 1]
            z_cur = H[ix][iy]
            # Top face (skip corner boss cells; handled by corner blocks with pilot holes)
            if not is_boss[ix][iy]:
                mesh.add_quad((x0, y0, z_cur), (x1, y0, z_cur), (x1, y1, z_cur), (x0, y1, z_cur))

            # Vertical transitions to +X neighbor
            if ix + 1 < nx:
                z_nb = H[ix + 1][iy]
                if z_cur > z_nb:
                    # Face normal +X: (x1, y0) -> (x1, y1) going up
                    add_vertical_strip((x1, y0), (x1, y1), z_nb, z_cur)
                elif z_nb > z_cur:
                    # Face normal -X: (x1, y1) -> (x1, y0) going up
                    add_vertical_strip((x1, y1), (x1, y0), z_cur, z_nb)

            # Vertical transitions to +Y neighbor
            if iy + 1 < ny:
                z_nb = H[ix][iy + 1]
                if z_cur > z_nb:
                    # Face normal +Y: (x1, y1) -> (x0, y1) going up
                    add_vertical_strip((x1, y1), (x0, y1), z_nb, z_cur)
                elif z_nb > z_cur:
                    # Face normal -Y: (x0, y1) -> (x1, y1) going up
                    add_vertical_strip((x0, y1), (x1, y1), z_cur, z_nb)

    # --- 4. Four Corner Blocks (top faces at Z_OUT + blind M3 pilot holes) ---
    corners = [
        ("SW", BOSS_CX, BOSS_CY),
        ("SE", X_OUT - BOSS_CX, BOSS_CY),
        ("NE", X_OUT - BOSS_CX, Y_OUT - BOSS_CY),
        ("NW", BOSS_CX, Y_OUT - BOSS_CY),
    ]
    for cname, cx, cy in corners:
        outer_loop = corner_block_outer_loop(cname, xs=xs, ys=ys)
        tris = triangulate_polygon_with_hole_2d(outer_loop, cx, cy, PILOT_R, N_CIRCLE)
        add_planar_2d_tris(mesh, tris, lambda x, y: (x, y, Z_OUT), flip=False)

        # Pilot hole cylinder wall (from Z_OUT down to Z_OUT - PILOT_H, inward normal)
        ring_2d = circle_ring_2d(cx, cy, PILOT_R, N_CIRCLE, ccw=True)
        ring_top = [(x, y, Z_OUT) for x, y in ring_2d]
        ring_bot = [(x, y, Z_OUT - PILOT_H) for x, y in ring_2d]
        # Inside of cylinder: normal points toward center
        add_cylinder_wall(mesh, ring_top, ring_bot, flip=True)

        # Flat bottom cap of blind pilot hole (normal +Z)
        z_bot = Z_OUT - PILOT_H
        for k in range(N_CIRCLE):
            kn = (k + 1) % N_CIRCLE
            mesh.add_tri((cx, cy, z_bot), ring_bot[k], ring_bot[kn])

    # --- 5. Four Top Rim Strips (Z = Z_OUT) ---
    # -Y rim: x in [BOSS_END, X_OUT-BOSS_END], y in [0, WALL]
    for ix in range(nx):
        x0, x1 = xs[ix], xs[ix + 1]
        if x0 >= BOSS_END - 1e-4 and x1 <= X_OUT - BOSS_END + 1e-4:
            mesh.add_quad((x0, 0.0, Z_OUT), (x1, 0.0, Z_OUT), (x1, WALL, Z_OUT), (x0, WALL, Z_OUT))
            mesh.add_quad((x0, Y_OUT - WALL, Z_OUT), (x1, Y_OUT - WALL, Z_OUT),
                          (x1, Y_OUT, Z_OUT), (x0, Y_OUT, Z_OUT))
    # -X & +X rims: y in [BOSS_END, Y_OUT-BOSS_END]
    for iy in range(ny):
        y0, y1 = ys[iy], ys[iy + 1]
        if y0 >= BOSS_END - 1e-4 and y1 <= Y_OUT - BOSS_END + 1e-4:
            mesh.add_quad((0.0, y0, Z_OUT), (WALL, y0, Z_OUT), (WALL, y1, Z_OUT), (0.0, y1, Z_OUT))
            mesh.add_quad((X_OUT - WALL, y0, Z_OUT), (X_OUT, y0, Z_OUT),
                          (X_OUT, y1, Z_OUT), (X_OUT - WALL, y1, Z_OUT))

    # --- 6. Inner Walls (between H and Z_OUT, with hole patches & cradle cutout) ---
    # 6a. +Y inner wall (y = Y_OUT - WALL, x in [BOSS_END, X_OUT - BOSS_END], normal -Y)
    for ix in range(nx):
        x0, x1 = xs[ix], xs[ix + 1]
        if x0 >= BOSS_END - 1e-4 and x1 <= X_OUT - BOSS_END + 1e-4:
            add_vertical_strip((x0, Y_OUT - WALL), (x1, Y_OUT - WALL), H[ix][ny - 1], Z_OUT)

    # 6b. -Y inner wall (y = WALL, x in [BOSS_END, X_OUT - BOSS_END], normal +Y)
    #     Has GSM SMA circular hole patch at x in [GSM_X-6, GSM_X+6], z in [GSM_Z-6, GSM_Z+6]
    gsm_x0, gsm_x1 = GSM_X - SMA_PATCH_HALF, GSM_X + SMA_PATCH_HALF
    gsm_z0, gsm_z1 = GSM_Z - SMA_PATCH_HALF, GSM_Z + SMA_PATCH_HALF
    for ix in range(nx):
        x0, x1 = xs[ix], xs[ix + 1]
        if not (x0 >= BOSS_END - 1e-4 and x1 <= X_OUT - BOSS_END + 1e-4):
            continue
        z_lo = H[ix][0]
        xm = 0.5 * (x0 + x1)
        if gsm_x0 < xm < gsm_x1:
            # Below patch, patch itself (handled once), above patch
            add_vertical_strip((x1, WALL), (x0, WALL), z_lo, gsm_z0)
            add_vertical_strip((x1, WALL), (x0, WALL), gsm_z1, Z_OUT)
        else:
            add_vertical_strip((x1, WALL), (x0, WALL), z_lo, Z_OUT)
    # Inner GSM SMA patch (normal +Y): u=x, v=z; (u,v) -> (u, WALL, v); cross((1,0,0),(0,0,1)) = (0,-1,0) -> flip=True for +Y!
    add_rect_patch_with_hole(
        mesh, gsm_x0, gsm_x1, gsm_z0, gsm_z1, GSM_X, GSM_Z, SMA_R,
        lambda u, v: (u, WALL, v), u_grid=xs, v_grid=zs, flip=True, n=N_CIRCLE
    )

    # 6c. +X inner wall (x = X_OUT - WALL, y in [BOSS_END, Y_OUT - BOSS_END], normal -X)
    #     Has GPS SMA circular hole patch at y in [GPS_Y-6, GPS_Y+6], z in [GPS_Z-6, GPS_Z+6]
    gps_y0, gps_y1 = GPS_Y - SMA_PATCH_HALF, GPS_Y + SMA_PATCH_HALF
    gps_z0, gps_z1 = GPS_Z - SMA_PATCH_HALF, GPS_Z + SMA_PATCH_HALF
    for iy in range(ny):
        y0, y1 = ys[iy], ys[iy + 1]
        if not (y0 >= BOSS_END - 1e-4 and y1 <= Y_OUT - BOSS_END + 1e-4):
            continue
        z_lo = H[nx - 1][iy]
        ym = 0.5 * (y0 + y1)
        if gps_y0 < ym < gps_y1:
            add_vertical_strip((X_OUT - WALL, y1), (X_OUT - WALL, y0), z_lo, gps_z0)
            add_vertical_strip((X_OUT - WALL, y1), (X_OUT - WALL, y0), gps_z1, Z_OUT)
        else:
            add_vertical_strip((X_OUT - WALL, y1), (X_OUT - WALL, y0), z_lo, Z_OUT)
    # Inner GPS SMA patch (normal -X): u=y, v=z; (u,v) -> (X_OUT-WALL, u, v); cross((0,1,0),(0,0,1))=(1,0,0) -> flip=True for -X!
    add_rect_patch_with_hole(
        mesh, gps_y0, gps_y1, gps_z0, gps_z1, GPS_Y, GPS_Z, SMA_R,
        lambda u, v: (X_OUT - WALL, u, v), u_grid=ys, v_grid=zs, flip=True, n=N_CIRCLE
    )

    # 6d. -X inner wall (x = WALL, y in [BOSS_END, Y_OUT - BOSS_END], normal +X)
    #     Omit USB-C opening [USBC_Y0..USBC_Y1]x[USBC_Z0..USBC_Z1] AND cradle attachment footprint!
    for iy in range(ny):
        y0, y1 = ys[iy], ys[iy + 1]
        if not (y0 >= BOSS_END - 1e-4 and y1 <= Y_OUT - BOSS_END + 1e-4):
            continue
        z_lo = H[0][iy]
        ym = 0.5 * (y0 + y1)
        for iz in range(len(zs) - 1):
            za, zb = zs[iz], zs[iz + 1]
            if zb <= z_lo + 1e-5:
                continue
            zm = 0.5 * (za + zb)
            # Inside USB-C hole?
            if USBC_Y0 < ym < USBC_Y1 and USBC_Z0 < zm < USBC_Z1:
                continue
            # Inside cradle gusset base footprint?
            if CRADLE_Y0 < ym < CRADLE_Y1 and CRADLE_Z_BOT < zm < USBC_Z0:
                continue
            # Inside cradle left/right cheek footprint?
            if ((CRADLE_Y0 < ym < USBC_Y0) or (USBC_Y1 < ym < CRADLE_Y1)) and (USBC_Z0 < zm < CRADLE_Z_TOP):
                continue
            # Emit inner -X wall quad (normal +X)
            mesh.add_quad((WALL, y0, za), (WALL, y1, za), (WALL, y1, zb), (WALL, y0, zb))

    # --- 7. USB-C Hole Tunnel & Support-Free 45-deg Gusseted Gluing Cradle ---
    # 7a. Hole tunnel through -X wall (x = 0 .. WALL)
    # Top ceiling of USB-C hole (normal -Z)
    mesh.add_quad((0.0, USBC_Y0, USBC_Z1), (0.0, USBC_Y1, USBC_Z1),
                  (WALL, USBC_Y1, USBC_Z1), (WALL, USBC_Y0, USBC_Z1))
    # Bottom floor of USB-C hole (normal +Z)
    mesh.add_quad((0.0, USBC_Y0, USBC_Z0), (WALL, USBC_Y0, USBC_Z0),
                  (WALL, USBC_Y1, USBC_Z0), (0.0, USBC_Y1, USBC_Z0))
    # Left wall of USB-C hole at y = USBC_Y0 (normal +Y), split at CRADLE_Z_TOP to match cheek!
    for za, zb in ((USBC_Z0, CRADLE_Z_TOP), (CRADLE_Z_TOP, USBC_Z1)):
        mesh.add_quad((WALL, USBC_Y0, za), (0.0, USBC_Y0, za),
                      (0.0, USBC_Y0, zb), (WALL, USBC_Y0, zb))
    # Right wall of USB-C hole at y = USBC_Y1 (normal -Y), split at CRADLE_Z_TOP!
    for za, zb in ((USBC_Z0, CRADLE_Z_TOP), (CRADLE_Z_TOP, USBC_Z1)):
        mesh.add_quad((0.0, USBC_Y1, za), (WALL, USBC_Y1, za),
                      (WALL, USBC_Y1, zb), (0.0, USBC_Y1, zb))

    # 7b. Gusseted cradle projecting into cavity (x = WALL .. x_tip)
    x_tip = WALL + CRADLE_DEPTH  # 11.5
    # Sloped 45-deg bottom face (normal +X, -Z) across 3 Y-strips matching grid
    for ya, yb in ((CRADLE_Y0, USBC_Y0), (USBC_Y0, USBC_Y1), (USBC_Y1, CRADLE_Y1)):
        mesh.add_quad(
            (WALL, ya, CRADLE_Z_BOT),
            (WALL, yb, CRADLE_Z_BOT),
            (x_tip, yb, USBC_Z0),
            (x_tip, ya, USBC_Z0),
        )
    # Top shelf inside U-channel (y = USBC_Y0 .. USBC_Y1, z = USBC_Z0, normal +Z)
    mesh.add_quad(
        (WALL, USBC_Y0, USBC_Z0),
        (x_tip, USBC_Y0, USBC_Z0),
        (x_tip, USBC_Y1, USBC_Z0),
        (WALL, USBC_Y1, USBC_Z0),
    )
    # Two triangular side faces of gusset (normal -Y at CRADLE_Y0, normal +Y at CRADLE_Y1)
    # Split along inner Z grid points on x=WALL so edges match!
    gusset_zs = [z for z in zs if CRADLE_Z_BOT - 1e-5 <= z <= USBC_Z0 + 1e-5]
    for k in range(len(gusset_zs) - 1):
        za, zb = gusset_zs[k], gusset_zs[k + 1]
        # -Y face (normal -Y)
        mesh.add_tri((WALL, CRADLE_Y0, za), (x_tip, CRADLE_Y0, USBC_Z0), (WALL, CRADLE_Y0, zb))
        # +Y face (normal +Y)
        mesh.add_tri((WALL, CRADLE_Y1, zb), (x_tip, CRADLE_Y1, USBC_Z0), (WALL, CRADLE_Y1, za))

    # Left cheek (y = CRADLE_Y0 .. USBC_Y0, x = WALL .. x_tip, z = USBC_Z0 .. CRADLE_Z_TOP)
    # Right cheek (y = USBC_Y1 .. CRADLE_Y1, x = WALL .. x_tip, z = USBC_Z0 .. CRADLE_Z_TOP)
    for ya, yb in ((CRADLE_Y0, USBC_Y0), (USBC_Y1, CRADLE_Y1)):
        # Top (+Z)
        mesh.add_quad((WALL, ya, CRADLE_Z_TOP), (x_tip, ya, CRADLE_Z_TOP),
                      (x_tip, yb, CRADLE_Z_TOP), (WALL, yb, CRADLE_Z_TOP))
        # Tip (+X)
        mesh.add_quad((x_tip, ya, USBC_Z0), (x_tip, yb, USBC_Z0),
                      (x_tip, yb, CRADLE_Z_TOP), (x_tip, ya, CRADLE_Z_TOP))
        # -Y face
        mesh.add_quad((WALL, ya, USBC_Z0), (x_tip, ya, USBC_Z0),
                      (x_tip, ya, CRADLE_Z_TOP), (WALL, ya, CRADLE_Z_TOP))
        # +Y face
        mesh.add_quad((x_tip, yb, USBC_Z0), (WALL, yb, USBC_Z0),
                      (WALL, yb, CRADLE_Z_TOP), (x_tip, yb, CRADLE_Z_TOP))

    # --- 8. Outer Walls (z = 0 .. Z_OUT) & SMA Bores ---
    zs_outer = unique_sorted([0.0, Z_OUT, USBC_Z0, CRADLE_Z_TOP, USBC_Z1, gsm_z0, gsm_z1, gps_z0, gps_z1])

    # 8a. 4 Rounded outer corner arcs (z = 0 .. Z_OUT)
    for cname in ("SW", "SE", "NE", "NW"):
        arc = corner_arc_pts(cname)
        for k in range(len(arc) - 1):
            p0, p1 = arc[k], arc[k + 1]
            # Outward normal when walking CCW along outer perimeter
            for iz in range(len(zs_outer) - 1):
                za, zb = zs_outer[iz], zs_outer[iz + 1]
                mesh.add_quad((p0[0], p0[1], za), (p1[0], p1[1], za),
                              (p1[0], p1[1], zb), (p0[0], p0[1], zb))

    # 8b. -Y outer straight wall (y = 0, x in [R_OUT .. X_OUT - R_OUT], normal -Y)
    for ix in range(len(xs_outer) - 1):
        x0, x1 = xs_outer[ix], xs_outer[ix + 1]
        xm = 0.5 * (x0 + x1)
        for iz in range(len(zs_outer) - 1):
            za, zb = zs_outer[iz], zs_outer[iz + 1]
            zm = 0.5 * (za + zb)
            if gsm_x0 < xm < gsm_x1 and gsm_z0 < zm < gsm_z1:
                continue
            mesh.add_quad((x0, 0.0, za), (x1, 0.0, za), (x1, 0.0, zb), (x0, 0.0, zb))
    # Outer GSM SMA patch (normal -Y -> flip=False)
    add_rect_patch_with_hole(
        mesh, gsm_x0, gsm_x1, gsm_z0, gsm_z1, GSM_X, GSM_Z, SMA_R,
        lambda u, v: (u, 0.0, v), u_grid=xs_outer, v_grid=zs_outer, flip=False, n=N_CIRCLE
    )
    # GSM SMA cylindrical bore (y = 0.0 .. WALL, normal inward toward hole axis)
    gsm_ring_2d = circle_ring_2d(GSM_X, GSM_Z, SMA_R, N_CIRCLE, ccw=True)
    gsm_ring_out = [(u, 0.0, v) for u, v in gsm_ring_2d]
    gsm_ring_in = [(u, WALL, v) for u, v in gsm_ring_2d]
    add_cylinder_wall(mesh, gsm_ring_out, gsm_ring_in, flip=True)

    # 8c. +Y outer straight wall (y = Y_OUT, x in [R_OUT .. X_OUT - R_OUT], normal +Y)
    for ix in range(len(xs_outer) - 1):
        x0, x1 = xs_outer[ix], xs_outer[ix + 1]
        for iz in range(len(zs_outer) - 1):
            za, zb = zs_outer[iz], zs_outer[iz + 1]
            mesh.add_quad((x1, Y_OUT, za), (x0, Y_OUT, za), (x0, Y_OUT, zb), (x1, Y_OUT, zb))

    # 8d. +X outer straight wall (x = X_OUT, y in [R_OUT .. Y_OUT - R_OUT], normal +X)
    for iy in range(len(ys_outer) - 1):
        y0, y1 = ys_outer[iy], ys_outer[iy + 1]
        ym = 0.5 * (y0 + y1)
        for iz in range(len(zs_outer) - 1):
            za, zb = zs_outer[iz], zs_outer[iz + 1]
            zm = 0.5 * (za + zb)
            if gps_y0 < ym < gps_y1 and gps_z0 < zm < gps_z1:
                continue
            mesh.add_quad((X_OUT, y0, za), (X_OUT, y1, za), (X_OUT, y1, zb), (X_OUT, y0, zb))
    # Outer GPS SMA patch (normal +X -> flip=False)
    add_rect_patch_with_hole(
        mesh, gps_y0, gps_y1, gps_z0, gps_z1, GPS_Y, GPS_Z, SMA_R,
        lambda u, v: (X_OUT, u, v), u_grid=ys_outer, v_grid=zs_outer, flip=False, n=N_CIRCLE
    )
    # GPS SMA cylindrical bore (x = X_OUT - WALL .. X_OUT, normal inward)
    gps_ring_2d = circle_ring_2d(GPS_Y, GPS_Z, SMA_R, N_CIRCLE, ccw=True)
    gps_ring_in = [(X_OUT - WALL, u, v) for u, v in gps_ring_2d]
    gps_ring_out = [(X_OUT, u, v) for u, v in gps_ring_2d]
    add_cylinder_wall(mesh, gps_ring_in, gps_ring_out, flip=False)

    # 8e. -X outer straight wall (x = 0, y in [R_OUT .. Y_OUT - R_OUT], normal -X)
    for iy in range(len(ys_outer) - 1):
        y0, y1 = ys_outer[iy], ys_outer[iy + 1]
        ym = 0.5 * (y0 + y1)
        for iz in range(len(zs_outer) - 1):
            za, zb = zs_outer[iz], zs_outer[iz + 1]
            zm = 0.5 * (za + zb)
            if USBC_Y0 < ym < USBC_Y1 and USBC_Z0 < zm < USBC_Z1:
                continue
            mesh.add_quad((0.0, y1, za), (0.0, y0, za), (0.0, y0, zb), (0.0, y1, zb))

    # --- 9. Bottom Exterior Face (z = 0, normal -Z) ---
    # Build exact CCW outer perimeter loop matching all 4 straight walls + 4 corner arcs
    perim: List[Tuple[float, float]] = []
    # -Y straight (x_outer[0..end] at y=0)
    perim.extend((x, 0.0) for x in xs_outer[:-1])
    # SE arc (excluding last pt which starts +X)
    perim.extend(corner_arc_pts("SE")[:-1])
    # +X straight
    perim.extend((X_OUT, y) for y in ys_outer[:-1])
    # NE arc
    perim.extend(corner_arc_pts("NE")[:-1])
    # +Y straight (reversed)
    perim.extend((x, Y_OUT) for x in reversed(xs_outer[1:]))
    # NW arc
    perim.extend(corner_arc_pts("NW")[:-1])
    # -X straight (reversed)
    perim.extend((0.0, y) for y in reversed(ys_outer[1:]))
    # SW arc
    perim.extend(corner_arc_pts("SW")[:-1])

    center_bot = (X_OUT / 2.0, Y_OUT / 2.0, 0.0)
    m = len(perim)
    for k in range(m):
        p0 = perim[k]
        p1 = perim[(k + 1) % m]
        # Normal -Z: reverse winding (center, p1, p0)
        mesh.add_tri(center_bot, (p1[0], p1[1], 0.0), (p0[0], p0[1], 0.0))

    return mesh


# =============================================================================
# 2D Logo Vectorizer (Marching Squares + RDP + Ear-Clipping with Holes)
# =============================================================================
def _poly_signed_area(pts: Sequence[Tuple[float, float]]) -> float:
    s = 0.0
    n = len(pts)
    for i in range(n):
        x0, y0 = pts[i]
        x1, y1 = pts[(i + 1) % n]
        s += x0 * y1 - x1 * y0
    return 0.5 * s


def _point_in_poly(pt: Tuple[float, float], poly: Sequence[Tuple[float, float]]) -> bool:
    px, py = pt
    inside = False
    n = len(poly)
    for i in range(n):
        x0, y0 = poly[i]
        x1, y1 = poly[(i + 1) % n]
        if (y0 > py) != (y1 > py):
            x_int = x0 + (py - y0) * (x1 - x0) / (y1 - y0)
            if px < x_int:
                inside = not inside
    return inside


def _rdp_open(pts: Sequence[Tuple[float, float]], eps: float) -> List[Tuple[float, float]]:
    if len(pts) <= 2:
        return list(pts)
    x0, y0 = pts[0]
    x1, y1 = pts[-1]
    dx, dy = x1 - x0, y1 - y0
    seg_len = math.hypot(dx, dy)
    max_d = -1.0
    max_i = 0
    for i in range(1, len(pts) - 1):
        px, py = pts[i]
        if seg_len < 1e-12:
            d = math.hypot(px - x0, py - y0)
        else:
            d = abs(dy * px - dx * py + x1 * y0 - y1 * x0) / seg_len
        if d > max_d:
            max_d = d
            max_i = i
    if max_d > eps:
        left = _rdp_open(pts[: max_i + 1], eps)
        right = _rdp_open(pts[max_i:], eps)
        return left[:-1] + right
    return [pts[0], pts[-1]]


def _rdp_closed(pts: Sequence[Tuple[float, float]], eps: float) -> List[Tuple[float, float]]:
    n = len(pts)
    if n <= 4:
        return list(pts)
    # Split at the two farthest opposite points to keep closure symmetric
    p0 = pts[0]
    far_i = max(range(1, n), key=lambda i: (pts[i][0] - p0[0]) ** 2 + (pts[i][1] - p0[1]) ** 2)
    a = _rdp_open(list(pts[: far_i + 1]), eps)
    b = _rdp_open(list(pts[far_i:]) + [pts[0]], eps)
    out = a[:-1] + b[:-1]
    # Remove near-collinear / duplicate consecutive vertices
    cleaned: List[Tuple[float, float]] = []
    for p in out:
        if not cleaned or math.hypot(p[0] - cleaned[-1][0], p[1] - cleaned[-1][1]) > 1e-4:
            cleaned.append(p)
    if len(cleaned) > 1 and math.hypot(cleaned[0][0] - cleaned[-1][0], cleaned[0][1] - cleaned[-1][1]) <= 1e-4:
        cleaned.pop()
    changed = True
    while changed and len(cleaned) > 3:
        changed = False
        m = len(cleaned)
        for i in range(m):
            pa = cleaned[(i - 1) % m]
            pb = cleaned[i]
            pc = cleaned[(i + 1) % m]
            cross = (pb[0] - pa[0]) * (pc[1] - pb[1]) - (pb[1] - pa[1]) * (pc[0] - pb[0])
            if abs(cross) < 1e-7:
                cleaned.pop(i)
                changed = True
                break
    return cleaned


def _filter_small_components(mask: np.ndarray, min_area: int) -> np.ndarray:
    """Remove tiny isolated foreground/background noise specks (< min_area px)."""
    from collections import deque

    out = mask.copy()
    H, W = out.shape
    for target in (True, False):
        vis = np.zeros((H, W), dtype=np.bool_)
        for r in range(H):
            for c in range(W):
                if out[r, c] == target and not vis[r, c]:
                    q = deque([(r, c)])
                    vis[r, c] = True
                    cells = [(r, c)]
                    touches_border = (r == 0 or r == H - 1 or c == 0 or c == W - 1)
                    while q:
                        rr, cc = q.popleft()
                        for dr, dc in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                            nr, nc = rr + dr, cc + dc
                            if 0 <= nr < H and 0 <= nc < W and out[nr, nc] == target and not vis[nr, nc]:
                                vis[nr, nc] = True
                                q.append((nr, nc))
                                cells.append((nr, nc))
                                if nr == 0 or nr == H - 1 or nc == 0 or nc == W - 1:
                                    touches_border = True
                    if not touches_border and len(cells) < min_area:
                        for rr, cc in cells:
                            out[rr, cc] = not target
    return out


def _marching_squares_contours(field: np.ndarray, level: float = 0.5) -> List[List[Tuple[float, float]]]:
    """
    Extract closed, non-self-intersecting iso-contours from a 2D scalar field
    using Marching Squares (y increases upward when row index is flipped by caller).
    """
    H, W = field.shape
    # Directed edges keyed by quantized endpoint
    adj: dict[Tuple[int, int], List[Tuple[int, int]]] = defaultdict(list)
    Q = 10000

    def qpt(x: float, y: float) -> Tuple[int, int]:
        return (round(x * Q), round(y * Q))

    def interp(v0: float, v1: float) -> float:
        dv = v1 - v0
        if abs(dv) < 1e-12:
            return 0.5
        t = (level - v0) / dv
        return max(0.05, min(0.95, t))

    # Standard 16-case lookup with inside > level on left of directed segments:
    # Corners of cell (x, y) in [c..c+1] x [r..r+1]:
    #   b0=(c,r), b1=(c+1,r), b2=(c+1,r+1), b3=(c,r+1)
    # Edges: e0=bottom(b0-b1), e1=right(b1-b2), e2=top(b2-b3), e3=left(b3-b0)
    base_cases = {
        0: [],
        1: [(3, 0)],
        2: [(0, 1)],
        3: [(3, 1)],
        4: [(1, 2)],
        6: [(0, 2)],
        7: [(3, 2)],
        8: [(2, 3)],
        9: [(2, 0)],
        11: [(2, 1)],
        12: [(1, 3)],
        13: [(1, 0)],
        14: [(0, 3)],
        15: [],
    }

    for r in range(H - 1):
        for c in range(W - 1):
            v0 = float(field[r, c])
            v1 = float(field[r, c + 1])
            v2 = float(field[r + 1, c + 1])
            v3 = float(field[r + 1, c])
            idx = (1 if v0 >= level else 0) | (2 if v1 >= level else 0) | (4 if v2 >= level else 0) | (8 if v3 >= level else 0)
            if idx == 0 or idx == 15:
                continue
            if idx == 5:
                vc = 0.25 * (v0 + v1 + v2 + v3)
                segs = [(3, 2), (1, 0)] if vc >= level else [(3, 0), (1, 2)]
            elif idx == 10:
                vc = 0.25 * (v0 + v1 + v2 + v3)
                segs = [(0, 3), (2, 1)] if vc >= level else [(0, 1), (2, 3)]
            else:
                segs = base_cases[idx]

            epts = {
                0: (c + interp(v0, v1), float(r)),
                1: (float(c + 1), r + interp(v1, v2)),
                2: (c + 1.0 - interp(v2, v3), float(r + 1)),
                3: (float(c), r + 1.0 - interp(v3, v0)),
            }
            for ea, eb in segs:
                pa, pb = qpt(*epts[ea]), qpt(*epts[eb])
                if pa != pb:
                    adj[pa].append(pb)

    loops: List[List[Tuple[float, float]]] = []
    while adj:
        start = next(iter(adj))
        loop: List[Tuple[int, int]] = [start]
        cur = start
        while True:
            nxts = adj.get(cur)
            if not nxts:
                break
            nxt = nxts.pop()
            if not nxts:
                del adj[cur]
            if nxt == start:
                break
            loop.append(nxt)
            cur = nxt
        if len(loop) >= 3:
            loops.append([(p[0] / Q, p[1] / Q) for p in loop])
    return loops


def extract_logo_hierarchy(png_path: Path) -> List[Tuple[List[Tuple[float, float]], int, List[int]]]:
    """
    Extract simplified logo contours in lid absolute XY coordinates (mm),
    returning list of (polygon_pts, depth, child_indices) where:
      - even depth (0, 2, ...): engraved FG regions (CCW)
      - odd depth  (1, 3, ...): raised island holes inside FG (CW)
    """
    import cairo

    surf = cairo.ImageSurface.create_from_png(str(png_path))
    w, h = surf.get_width(), surf.get_height()
    arr = np.frombuffer(surf.get_data(), dtype=np.uint8).reshape(h, w, 4)
    alpha = arr[:, :, 3]

    # Tight crop with 3 px zero padding around perimeter
    ys_nz, xs_nz = np.where(alpha > 128)
    x0, x1 = int(xs_nz.min()), int(xs_nz.max())
    y0, y1 = int(ys_nz.min()), int(ys_nz.max())
    crop_alpha = alpha[y0 : y1 + 1, x0 : x1 + 1]
    clean_mask = _filter_small_components(crop_alpha > 128, min_area=18)

    # Light 3x3 box blur on padded clean mask for silky smooth sub-pixel Marching Squares
    padded = np.pad(clean_mask.astype(np.float64), 3, mode="constant", constant_values=0.0)
    # Flip vertically so row 0 corresponds to bottom (+Y upward in case coordinates)
    padded = padded[::-1, :]
    smooth = (
        padded[:-2, :-2] + padded[:-2, 1:-1] + padded[:-2, 2:]
        + padded[1:-1, :-2] + 2.0 * padded[1:-1, 1:-1] + padded[1:-1, 2:]
        + padded[2:, :-2] + padded[2:, 1:-1] + padded[2:, 2:]
    ) / 10.0
    smooth = np.pad(smooth, 1, mode="constant", constant_values=0.0)

    raw_loops = _marching_squares_contours(smooth, level=0.5)

    # Scale & center into lid top face at (X_OUT/2, Y_OUT/2)
    pix_w = float(x1 - x0 + 1)
    pix_h = float(y1 - y0 + 1)
    scale = LOGO_TARGET_W / pix_w
    target_h = pix_h * scale
    cx_lid = 0.5 * X_OUT
    cy_lid = 0.5 * Y_OUT
    # Account for 3px padding (shift by 3)
    ox = cx_lid - 0.5 * LOGO_TARGET_W - 3.0 * scale
    oy = cy_lid - 0.5 * target_h - 3.0 * scale

    polys: List[List[Tuple[float, float]]] = []
    for lp in raw_loops:
        mm_lp = [(ox + x * scale, oy + y * scale) for x, y in lp]
        simp = _rdp_closed(mm_lp, eps=0.065)
        if len(simp) >= 3 and abs(_poly_signed_area(simp)) > 0.12:
            polys.append(simp)

    # Build containment tree (parent = smallest-area polygon strictly containing poly[0])
    areas = [abs(_poly_signed_area(p)) for p in polys]
    n = len(polys)
    parents = [-1] * n
    for i in range(n):
        best_p = -1
        best_a = float("inf")
        pt = polys[i][0]
        for j in range(n):
            if i == j or areas[j] <= areas[i]:
                continue
            if _point_in_poly(pt, polys[j]) and areas[j] < best_a:
                best_a = areas[j]
                best_p = j
        parents[i] = best_p

    depths = [0] * n
    children: List[List[int]] = [[] for _ in range(n)]
    for i in range(n):
        d = 0
        p = parents[i]
        if p != -1:
            children[p].append(i)
        while p != -1:
            d += 1
            p = parents[p]
        depths[i] = d

    # Enforce winding: even depth = CCW (>0), odd depth = CW (<0)
    result: List[Tuple[List[Tuple[float, float]], int, List[int]]] = []
    for i in range(n):
        p = list(polys[i])
        area = _poly_signed_area(p)
        want_ccw = (depths[i] % 2 == 0)
        if (want_ccw and area < 0) or (not want_ccw and area > 0):
            p.reverse()
        result.append((p, depths[i], children[i]))
    return result


def _cross2(a: Tuple[float, float], b: Tuple[float, float], c: Tuple[float, float]) -> float:
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def _point_in_tri_2d(p: Tuple[float, float], a: Tuple[float, float],
                     b: Tuple[float, float], c: Tuple[float, float], eps: float = 1e-9) -> bool:
    c1 = _cross2(a, b, p)
    c2 = _cross2(b, c, p)
    c3 = _cross2(c, a, p)
    return (c1 >= -eps) and (c2 >= -eps) and (c3 >= -eps)


def _merge_hole_into_poly(
    outer: List[Tuple[float, float]],
    hole_cw: List[Tuple[float, float]],
) -> List[Tuple[float, float]]:
    """
    David Eberly's mutually-visible vertex bridging: splice a CW hole into a CCW
    outer polygon along a non-intersecting diagonal bridge.
    """
    # Rightmost vertex M of hole
    m_idx = max(range(len(hole_cw)), key=lambda i: (hole_cw[i][0], hole_cw[i][1]))
    mx, my = hole_cw[m_idx]

    # Ray from M in +X: find closest intersection with an edge of `outer`
    best_x = float("inf")
    best_edge = -1
    best_is_vertex = -1
    n = len(outer)
    for i in range(n):
        ax, ay = outer[i]
        bx, by = outer[(i + 1) % n]
        # Skip horizontal edges not touching my, or edges entirely left of mx
        if max(ax, bx) < mx - 1e-10:
            continue
        if abs(ay - by) < 1e-12:
            if abs(ay - my) < 1e-10:
                for vi, (vx, vy) in ((i, (ax, ay)), ((i + 1) % n, (bx, by))):
                    if vx >= mx - 1e-10 and vx < best_x:
                        best_x = vx
                        best_edge = i
                        best_is_vertex = vi
            continue
        # Only intersect edges where polygon interior is on the left (ay < by when going up?
        # For CCW outer polygon, rightward ray from inside exits through upward edge ay <= my <= by!)
        if not (min(ay, by) - 1e-10 <= my <= max(ay, by) + 1e-10):
            continue
        # Require upward edge (interior to left) so we hit the outer boundary exiting right
        if by < ay:
            continue
        t = (my - ay) / (by - ay)
        if t < -1e-9 or t > 1.0 + 1e-9:
            continue
        ix = ax + t * (bx - ax)
        if ix >= mx - 1e-10 and ix < best_x - 1e-11:
            best_x = ix
            best_edge = i
            if abs(t) < 1e-9:
                best_is_vertex = i
            elif abs(t - 1.0) < 1e-9:
                best_is_vertex = (i + 1) % n
            else:
                best_is_vertex = -1

    assert best_edge != -1, f"Ray cast failed for hole vertex ({mx}, {my})"

    if best_is_vertex != -1:
        vis_idx = best_is_vertex
    else:
        a_idx = best_edge
        b_idx = (best_edge + 1) % n
        p_idx = a_idx if outer[a_idx][0] >= outer[b_idx][0] else b_idx
        pt_i = (best_x, my)
        pt_p = outer[p_idx]
        # Ensure triangle (M, I, P) is CCW for point-in-tri test
        tri_a, tri_b, tri_c = ((mx, my), pt_i, pt_p)
        if _cross2(tri_a, tri_b, tri_c) < 0:
            tri_b, tri_c = tri_c, tri_b

        # Find reflex vertices strictly inside (or on) triangle (M, I, P)
        best_reflex = -1
        best_angle = float("inf")
        best_dist = float("inf")
        for i in range(n):
            if i == p_idx:
                continue
            pv = outer[i]
            if abs(pv[0] - mx) < 1e-10 and abs(pv[1] - my) < 1e-10:
                continue
            # Check if vertex i is reflex in CCW polygon
            prev_v = outer[(i - 1) % n]
            next_v = outer[(i + 1) % n]
            if _cross2(prev_v, pv, next_v) > 1e-10:
                continue  # strictly convex, cannot block bridge
            if _point_in_tri_2d(pv, tri_a, tri_b, tri_c, eps=1e-9):
                ang = abs(math.atan2(pv[1] - my, pv[0] - mx))
                dist = (pv[0] - mx) ** 2 + (pv[1] - my) ** 2
                if (ang < best_angle - 1e-10) or (abs(ang - best_angle) <= 1e-10 and dist < best_dist):
                    best_angle = ang
                    best_dist = dist
                    best_reflex = i
        vis_idx = best_reflex if best_reflex != -1 else p_idx

    # Reorder hole starting at m_idx
    h_rot = hole_cw[m_idx:] + hole_cw[:m_idx]
    # Splice: outer[:vis_idx+1] + h_rot + [h_rot[0], outer[vis_idx]] + outer[vis_idx+1:]
    return outer[: vis_idx + 1] + h_rot + [h_rot[0], outer[vis_idx]] + outer[vis_idx + 1 :]


def triangulate_polygon_with_holes_2d(
    outer_ccw: Sequence[Tuple[float, float]],
    holes_cw: Sequence[Sequence[Tuple[float, float]]],
) -> List[Tuple[Tuple[float, float], Tuple[float, float], Tuple[float, float]]]:
    """Exact ear-clipping triangulation of a CCW simple polygon with CW holes."""
    poly = list(outer_ccw)
    if _poly_signed_area(poly) < 0:
        poly.reverse()

    # Sort holes by rightmost X descending so earlier bridges never block later holes
    norm_holes: List[List[Tuple[float, float]]] = []
    for h in holes_cw:
        hh = list(h)
        if _poly_signed_area(hh) > 0:
            hh.reverse()
        norm_holes.append(hh)
    norm_holes.sort(key=lambda h: max(p[0] for p in h), reverse=True)

    for h in norm_holes:
        poly = _merge_hole_into_poly(poly, h)

    # Ear clipping
    tris: List[Tuple[Tuple[float, float], Tuple[float, float], Tuple[float, float]]] = []
    pts = list(poly)
    max_iters = len(pts) * len(pts) + 100
    iters = 0
    while len(pts) > 3 and iters < max_iters:
        iters += 1
        n = len(pts)
        ear_found = False
        # Prefer ears with best minimum angle / positive area
        for i in range(n):
            a = pts[(i - 1) % n]
            b = pts[i]
            c = pts[(i + 1) % n]
            cr = _cross2(a, b, c)
            if cr <= 1e-10:
                continue
            # Check no other distinct vertex lies inside or on triangle (a, b, c)
            blocked = False
            for j in range(n):
                if j == i or j == (i - 1) % n or j == (i + 1) % n:
                    continue
                pj = pts[j]
                # Skip duplicate bridge vertices identical to a, b, or c
                if (abs(pj[0] - a[0]) < 1e-9 and abs(pj[1] - a[1]) < 1e-9) or \
                   (abs(pj[0] - b[0]) < 1e-9 and abs(pj[1] - b[1]) < 1e-9) or \
                   (abs(pj[0] - c[0]) < 1e-9 and abs(pj[1] - c[1]) < 1e-9):
                    continue
                if _point_in_tri_2d(pj, a, b, c, eps=1e-10):
                    blocked = True
                    break
            if not blocked:
                tris.append((a, b, c))
                pts.pop(i)
                ear_found = True
                break
        if not ear_found:
            # Remove any zero-area / spike vertex (a == c or collinear)
            removed = False
            for i in range(n):
                a = pts[(i - 1) % n]
                b = pts[i]
                c = pts[(i + 1) % n]
                if abs(_cross2(a, b, c)) <= 1e-9:
                    pts.pop(i)
                    removed = True
                    break
            if not removed:
                raise RuntimeError(f"Ear clipping stalled with {len(pts)} vertices remaining")

    if len(pts) == 3 and _cross2(pts[0], pts[1], pts[2]) > 1e-10:
        tris.append((pts[0], pts[1], pts[2]))
    return tris


def add_engraved_logo_patch(
    mesh: ManifoldMesh,
    xs: Sequence[float],
    ys: Sequence[float],
    hierarchy: Sequence[Tuple[List[Tuple[float, float]], int, List[int]]],
    z_top: float = LID_T,
    depth: float = LOGO_ENGRAVE_DEPTH,
) -> None:
    """
    Replace the flat rectangular lid top patch [LOGO_BOX_X0..X1] x [LOGO_BOX_Y0..Y1]
    at z = z_top with an exact watertight engraved (recessed by `depth`) logo.
    """
    z_bot = z_top - depth

    # Outer CCW rectangle loop subdivided along xs and ys so edges match surrounding lid cells
    ux = [LOGO_BOX_X0] + [x for x in xs if LOGO_BOX_X0 + 1e-4 < x < LOGO_BOX_X1 - 1e-4] + [LOGO_BOX_X1]
    vy = [LOGO_BOX_Y0] + [y for y in ys if LOGO_BOX_Y0 + 1e-4 < y < LOGO_BOX_Y1 - 1e-4] + [LOGO_BOX_Y1]
    box_outer: List[Tuple[float, float]] = []
    box_outer.extend((x, LOGO_BOX_Y0) for x in ux[:-1])
    box_outer.extend((LOGO_BOX_X1, y) for y in vy[:-1])
    box_outer.extend((x, LOGO_BOX_Y1) for x in reversed(ux[1:]))
    box_outer.extend((LOGO_BOX_X0, y) for y in reversed(vy[1:]))

    # 1. Top surface around depth-0 engraved contours (at z_top, normal +Z)
    depth0_holes = [list(reversed(poly)) for poly, d, _ in hierarchy if d == 0]
    tris_outer = triangulate_polygon_with_holes_2d(box_outer, depth0_holes)
    add_planar_2d_tris(mesh, tris_outer, lambda x, y: (x, y, z_top), flip=False)

    # 2. Each contour fills its interior (at z_bot if even depth, z_top if odd depth)
    #    minus its direct children, plus emits vertical engraving walls!
    for poly, d, child_idxs in hierarchy:
        child_polys = [hierarchy[ci][0] for ci in child_idxs]
        if d % 2 == 0:
            # Engraved recess floor at z_bot (poly is CCW, children are CW)
            tris_floor = triangulate_polygon_with_holes_2d(poly, child_polys)
            add_planar_2d_tris(mesh, tris_floor, lambda x, y: (x, y, z_bot), flip=False)
            # Vertical wall (normal points INWARD into recess):
            # Walking CCW along poly, inward normal is to the left -> quad (p0_top, p0_bot, p1_bot, p1_top)?
            # Check: (p1-p0) x (0,0,-1) points OUTWARD; so (p0_top, p1_top, p1_bot, p0_bot) has normal:
            # (p1-p0) x (0,0,-1) -> wait: if p0=(0,0), p1=(1,0), p1-p0=(1,0,0); p1_bot-p0_top=(1,0,-1);
            # (1,0,0) x (0,0,-1) = (0, +1, 0) = INWARD (+Y)! YES!
            n = len(poly)
            for k in range(n):
                x0, y0 = poly[k]
                x1, y1 = poly[(k + 1) % n]
                mesh.add_quad((x0, y0, z_top), (x1, y1, z_top), (x1, y1, z_bot), (x0, y0, z_bot))
        else:
            # Raised island top at z_top (poly is CW -> reverse to CCW; children are CCW -> reverse to CW)
            poly_ccw = list(reversed(poly))
            children_cw = [list(reversed(cp)) for cp in child_polys]
            tris_island = triangulate_polygon_with_holes_2d(poly_ccw, children_cw)
            add_planar_2d_tris(mesh, tris_island, lambda x, y: (x, y, z_top), flip=False)
            # Vertical wall around raised island (normal points OUTWARD from island into recess):
            # Walking CCW along poly_ccw, outward is to the right -> (p0_bot, p1_bot, p1_top, p0_top)
            n = len(poly_ccw)
            for k in range(n):
                x0, y0 = poly_ccw[k]
                x1, y1 = poly_ccw[(k + 1) % n]
                mesh.add_quad((x0, y0, z_bot), (x1, y1, z_bot), (x1, y1, z_top), (x0, y0, z_top))


# =============================================================================
# Mesh 2: Lid (built upright z = -LIP_H..LID_T, then flipped 180 deg around X)
# =============================================================================
def build_lid(flip_for_print: bool = True, logo_hierarchy=None) -> ManifoldMesh:
    mesh = ManifoldMesh()

    # Lip rectangles (x0, x1, y0, y1) on underside z = -LIP_H .. 0
    lip_in = WALL + LIP_CLEAR              # 2.75
    lip_out_x = X_OUT - WALL - LIP_CLEAR   # 124.25
    lip_out_y = Y_OUT - WALL - LIP_CLEAR   # 74.25
    lip_rects = [
        # -Y lip
        (11.0, X_OUT - 11.0, lip_in, lip_in + LIP_W),
        # +Y lip
        (11.0, X_OUT - 11.0, lip_out_y - LIP_W, lip_out_y),
        # +X lip
        (lip_out_x - LIP_W, lip_out_x, 11.0, Y_OUT - 11.0),
        # -X lip (keyed split leaving y = 21..37 open for USB-C adapter)
        (lip_in, lip_in + LIP_W, 11.0, 21.0),
        (lip_in, lip_in + LIP_W, 37.0, Y_OUT - 11.0),
    ]

    xs_set = {0.0, WALL, BOSS_END, X_OUT - BOSS_END, X_OUT - WALL, X_OUT}
    ys_set = {0.0, WALL, BOSS_END, Y_OUT - BOSS_END, Y_OUT - WALL, Y_OUT}
    if logo_hierarchy is not None:
        xs_set.update((LOGO_BOX_X0, LOGO_BOX_X1))
        ys_set.update((LOGO_BOX_Y0, LOGO_BOX_Y1))
    for x0, x1, y0, y1 in lip_rects:
        xs_set.update((x0, x1))
        ys_set.update((y0, y1))

    xs = unique_sorted(xs_set)
    ys = unique_sorted(ys_set)
    nx, ny = len(xs) - 1, len(ys) - 1

    # Grid classification
    is_corner = [[False for _ in range(ny)] for _ in range(nx)]
    is_lip = [[False for _ in range(ny)] for _ in range(nx)]
    for ix in range(nx):
        xm = 0.5 * (xs[ix] + xs[ix + 1])
        for iy in range(ny):
            ym = 0.5 * (ys[iy] + ys[iy + 1])
            if (xm < BOSS_END or xm > X_OUT - BOSS_END) and (ym < BOSS_END or ym > Y_OUT - BOSS_END):
                is_corner[ix][iy] = True
                continue
            for x0, x1, y0, y1 in lip_rects:
                if x0 < xm < x1 and y0 < ym < y1:
                    is_lip[ix][iy] = True

    # 1. Top face (z = LID_T) and bottom face / lip (z = 0 or -LIP_H) for non-corner cells
    for ix in range(nx):
        x0, x1 = xs[ix], xs[ix + 1]
        xm = 0.5 * (x0 + x1)
        for iy in range(ny):
            y0, y1 = ys[iy], ys[iy + 1]
            ym = 0.5 * (y0 + y1)
            if is_corner[ix][iy]:
                continue
            # Top face (+Z) — skip cells inside engraved logo patch (replaced below)
            in_logo = (
                logo_hierarchy is not None
                and LOGO_BOX_X0 < xm < LOGO_BOX_X1
                and LOGO_BOX_Y0 < ym < LOGO_BOX_Y1
            )
            if not in_logo:
                mesh.add_quad((x0, y0, LID_T), (x1, y0, LID_T), (x1, y1, LID_T), (x0, y1, LID_T))
            # Bottom face (-Z)
            zb = -LIP_H if is_lip[ix][iy] else 0.0
            mesh.add_quad((x0, y0, zb), (x0, y1, zb), (x1, y1, zb), (x1, y0, zb))

            # Lip vertical sidewalls
            if is_lip[ix][iy]:
                # -X side
                if ix == 0 or not is_lip[ix - 1][iy]:
                    mesh.add_quad((x0, y1, -LIP_H), (x0, y0, -LIP_H), (x0, y0, 0.0), (x0, y1, 0.0))
                # +X side
                if ix == nx - 1 or not is_lip[ix + 1][iy]:
                    mesh.add_quad((x1, y0, -LIP_H), (x1, y1, -LIP_H), (x1, y1, 0.0), (x1, y0, 0.0))
                # -Y side
                if iy == 0 or not is_lip[ix][iy - 1]:
                    mesh.add_quad((x0, y0, -LIP_H), (x1, y0, -LIP_H), (x1, y0, 0.0), (x0, y0, 0.0))
                # +Y side
                if iy == ny - 1 or not is_lip[ix][iy + 1]:
                    mesh.add_quad((x1, y1, -LIP_H), (x0, y1, -LIP_H), (x0, y1, 0.0), (x1, y1, 0.0))

    if logo_hierarchy is not None:
        add_engraved_logo_patch(mesh, xs, ys, logo_hierarchy, z_top=LID_T, depth=LOGO_ENGRAVE_DEPTH)

    # 2. Four Corner Blocks (top at LID_T with countersink Ø6.0, bottom at 0 with Ø3.4)
    corners = [
        ("SW", BOSS_CX, BOSS_CY),
        ("SE", X_OUT - BOSS_CX, BOSS_CY),
        ("NE", X_OUT - BOSS_CX, Y_OUT - BOSS_CY),
        ("NW", BOSS_CX, Y_OUT - BOSS_CY),
    ]
    for cname, cx, cy in corners:
        outer_loop = corner_block_outer_loop(cname, xs=xs, ys=ys)
        # Top face (+Z) with Ø6.0 countersink hole
        tris_top = triangulate_polygon_with_hole_2d(outer_loop, cx, cy, LID_CS_R, N_CIRCLE)
        add_planar_2d_tris(mesh, tris_top, lambda x, y: (x, y, LID_T), flip=False)
        # Bottom face (-Z) with Ø3.4 clearance hole
        tris_bot = triangulate_polygon_with_hole_2d(outer_loop, cx, cy, LID_HOLE_R, N_CIRCLE)
        add_planar_2d_tris(mesh, tris_bot, lambda x, y: (x, y, 0.0), flip=True)

        # Countersink frustum (z = LID_T -> LID_T - LID_CS_H)
        r_top_2d = circle_ring_2d(cx, cy, LID_CS_R, N_CIRCLE, ccw=True)
        r_mid_2d = circle_ring_2d(cx, cy, LID_HOLE_R, N_CIRCLE, ccw=True)
        z_mid = LID_T - LID_CS_H
        ring_top = [(x, y, LID_T) for x, y in r_top_2d]
        ring_mid = [(x, y, z_mid) for x, y in r_mid_2d]
        ring_bot = [(x, y, 0.0) for x, y in r_mid_2d]
        add_cylinder_wall(mesh, ring_top, ring_mid, flip=True)
        add_cylinder_wall(mesh, ring_mid, ring_bot, flip=True)

    # 3. Outer perimeter vertical rim (z = 0 .. LID_T)
    # 4 corner arcs
    for cname in ("SW", "SE", "NE", "NW"):
        arc = corner_arc_pts(cname)
        for k in range(len(arc) - 1):
            p0, p1 = arc[k], arc[k + 1]
            mesh.add_quad((p0[0], p0[1], 0.0), (p1[0], p1[1], 0.0),
                          (p1[0], p1[1], LID_T), (p0[0], p0[1], LID_T))
    # Straight outer rims (including corner-block stubs between R_OUT and BOSS_END)
    xs_rim = unique_sorted([R_OUT, X_OUT - R_OUT] + [x for x in xs if BOSS_END - 1e-4 <= x <= X_OUT - BOSS_END + 1e-4])
    ys_rim = unique_sorted([R_OUT, Y_OUT - R_OUT] + [y for y in ys if BOSS_END - 1e-4 <= y <= Y_OUT - BOSS_END + 1e-4])
    for i in range(len(xs_rim) - 1):
        x0, x1 = xs_rim[i], xs_rim[i + 1]
        # -Y rim
        mesh.add_quad((x0, 0.0, 0.0), (x1, 0.0, 0.0), (x1, 0.0, LID_T), (x0, 0.0, LID_T))
        # +Y rim
        mesh.add_quad((x1, Y_OUT, 0.0), (x0, Y_OUT, 0.0), (x0, Y_OUT, LID_T), (x1, Y_OUT, LID_T))
    for i in range(len(ys_rim) - 1):
        y0, y1 = ys_rim[i], ys_rim[i + 1]
        # +X rim
        mesh.add_quad((X_OUT, y0, 0.0), (X_OUT, y1, 0.0), (X_OUT, y1, LID_T), (X_OUT, y0, LID_T))
        # -X rim
        mesh.add_quad((0.0, y1, 0.0), (0.0, y0, 0.0), (0.0, y0, LID_T), (0.0, y1, LID_T))

    if flip_for_print:
        # 180-deg rotation around X: determinant +1 (preserves outward winding)
        return mesh.transform(lambda x, y, z: (x, Y_OUT - y, LID_T - z))
    return mesh


# =============================================================================
# Mesh 3: Optional Drop-In Battery Spacer (for 52 x 15 x 8 mm 600 mAh LiPo)
# =============================================================================
def build_battery_spacer() -> ManifoldMesh:
    """
    L-shaped drop-in spacer (67.6 x 30.6 x 8.5 mm) with 53.6 x 16.0 mm pocket
    at the rear-inner corner so the current 52x15x8 mm battery sits snugly right
    beside the SIM868 Battery JST wire exit.
    """
    mesh = ManifoldMesh()
    sp_x = 67.6
    sp_y = 30.6
    sp_h = 8.5
    x_step = sp_x - 53.6  # 14.0
    y_step = 16.0         # 16.0

    # 2D L-polygon vertices (CCW):
    # (0,0) -> (x_step,0) -> (x_step,y_step) -> (sp_x,y_step) -> (sp_x,sp_y) -> (0,sp_y)
    # Decompose cleanly into 2 rectangles sharing edge (0,y_step)-(x_step,y_step)
    rects = [
        (0.0, x_step, 0.0, y_step),
        (0.0, x_step, y_step, sp_y),
        (x_step, sp_x, y_step, sp_y),
    ]
    for x0, x1, y0, y1 in rects:
        # Top (+Z)
        mesh.add_quad((x0, y0, sp_h), (x1, y0, sp_h), (x1, y1, sp_h), (x0, y1, sp_h))
        # Bottom (-Z)
        mesh.add_quad((x0, y0, 0.0), (x0, y1, 0.0), (x1, y1, 0.0), (x1, y0, 0.0))

    # Outer perimeter walls (CCW)
    loop = [
        (0.0, 0.0), (x_step, 0.0), (x_step, y_step),
        (sp_x, y_step), (sp_x, sp_y), (x_step, sp_y),
        (0.0, sp_y), (0.0, y_step),
    ]
    for k in range(len(loop)):
        p0 = loop[k]
        p1 = loop[(k + 1) % len(loop)]
        mesh.add_quad((p0[0], p0[1], 0.0), (p1[0], p1[1], 0.0),
                      (p1[0], p1[1], sp_h), (p0[0], p0[1], sp_h))
    return mesh


def main() -> None:
    out_dir = Path(__file__).resolve().parent
    repo_root = out_dir.parent
    logo_png = repo_root / LOGO_PNG_REL
    logo_hierarchy = extract_logo_hierarchy(logo_png)
    print(f"[INFO] Extracted {len(logo_hierarchy)} logo contours from {LOGO_PNG_REL}")

    bottom = build_bottom_case()
    b_stats = bottom.verify("tata_case_bottom", expected_bbox=(X_OUT, Y_OUT, Z_OUT))
    bottom_path = out_dir / "tata_case_bottom.stl"
    bottom.write_binary_stl(bottom_path)

    lid = build_lid(flip_for_print=True, logo_hierarchy=logo_hierarchy)
    l_stats = lid.verify("tata_case_lid", expected_bbox=(X_OUT, Y_OUT, LID_T + LIP_H))
    lid_path = out_dir / "tata_case_lid.stl"
    lid.write_binary_stl(lid_path)

    spacer = build_battery_spacer()
    s_stats = spacer.verify("tata_case_battery_spacer", expected_bbox=(67.6, 30.6, 8.5))
    spacer_path = out_dir / "tata_case_battery_spacer.stl"
    spacer.write_binary_stl(spacer_path)

    for st in (b_stats, l_stats, s_stats):
        print(
            f"[OK] {st['name']}: {st['triangles']} tris, {st['vertices']} verts, "
            f"dims={st['dims_mm']} mm, vol={st['volume_cm3']:.2f} cm^3, "
            f"bbox={st['bbox_min']}..{st['bbox_max']}"
        )


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Writes the tables of coordinate systems of geom-geo, and the results of PROJ to compare with.

Usage: pip install pyproj && python3 scripts/generate-epsg.py

Reads the EPSG registry from the database of PROJ. Keeps what is used in Africa, and what
the projections of geom-geo can represent.
"""

import os
import sqlite3
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

import pyproj

ROOT = Path(__file__).resolve().parent.parent / "geom"
TABLES = ROOT / "crates/geom-geo/src/crs/tables.rs"
REFERENCE = ROOT / "dev/geom-testkit/tests/data/proj.txt"

db = sqlite3.connect(os.path.join(pyproj.datadir.get_data_dir(), "proj.db"))
version = pyproj.database.get_database_metadata("EPSG.VERSION")

# Africa and its islands. The last condition removes the Arabian peninsula.
AREA = """(e.south_lat >= -41 AND e.north_lat <= 38.5 AND e.west_lon >= -26 AND e.east_lon <= 64
  AND e.west_lon <= e.east_lon AND (e.south_lat < 12.2 OR e.west_lon < 34.1 OR e.name LIKE '%Eritrea%')
  AND e.name NOT LIKE '%Cyprus%' AND e.name NOT LIKE '%Azores%' AND e.name NOT LIKE '%Yemen%'
  AND e.name NOT LIKE '%Italy%' AND e.name NOT LIKE '%Malta%' AND e.name NOT LIKE '%Greece%')"""


def usage(table, code):
    return f"""EXISTS (SELECT 1 FROM usage u JOIN extent e
      ON e.auth_name = u.extent_auth_name AND e.code = u.extent_code
      WHERE u.object_table_name = '{table}' AND u.object_auth_name = 'EPSG'
      AND u.object_code = {code} AND {AREA})"""


def extent(table, code):
    """Name and limits of where an object is used: the largest one."""
    return db.execute(
        """SELECT e.name, e.west_lon, e.south_lat, e.east_lon, e.north_lat FROM usage u
        JOIN extent e ON e.auth_name = u.extent_auth_name AND e.code = u.extent_code
        WHERE u.object_table_name = ? AND u.object_auth_name = 'EPSG' AND u.object_code = ?
        ORDER BY (e.east_lon - e.west_lon) * (e.north_lat - e.south_lat) DESC""",
        (table, code),
    ).fetchone()


def in_base_unit(value, unit):
    """In degrees, meters, seconds of arc, or parts per million."""
    value = Fraction(repr(value))
    if unit in (9102, 9122, 9001, 9104, 9202, 9201):
        return float(value)
    if unit == 9110:  # Degrees, minutes and seconds: DDD.MMSSsss
        sign, value = (-1 if value < 0 else 1), abs(value)
        degrees, rest = divmod(value, 1)
        minutes, rest = divmod(rest * 100, 1)
        return float(sign * (degrees + minutes / 60 + rest * 100 / 3600))
    if unit == 9105:  # Grads.
        return float(value * Fraction(9, 10))
    kind, factor = db.execute(
        "SELECT type, conv_factor FROM unit_of_measure WHERE auth_name = 'EPSG' AND code = ?",
        (unit,),
    ).fetchone()
    assert kind == "length", unit
    return float(value * Fraction(repr(factor)))


def number(value):
    """Literal of Rust, with digits in groups of three."""
    text = format(Decimal(repr(abs(float(value)))), "f")
    digits, _, decimals = text.partition(".")
    if len(digits) > 4:
        digits = f"{int(digits):,}".replace(",", "_")
    if len(decimals) > 4:
        decimals = "_".join(decimals[i : i + 3] for i in range(0, len(decimals), 3))
    return ("-" if value < 0 else "") + digits + "." + (decimals or "0")


def array(values):
    return "[" + ", ".join(number(x) for x in values) + "]"


def text(value):
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


# --- Projected systems --------------------------------------------------------------------

METHODS = {9807, 9808, 9801, 9802}
projected = []
for code, name, geodetic, conversion, system in db.execute(
    f"""SELECT code, name, geodetic_crs_code, conversion_code, coordinate_system_code
    FROM projected_crs p WHERE auth_name = 'EPSG' AND deprecated = 0
    AND geodetic_crs_auth_name = 'EPSG' AND {usage('projected_crs', 'p.code')}
    ORDER BY CAST(code AS INTEGER)"""
):
    row = db.execute(
        """SELECT * FROM conversion_table WHERE auth_name = 'EPSG' AND code = ?""", (conversion,)
    )
    columns = [c[0] for c in row.description]
    row = dict(zip(columns, row.fetchone()))
    if int(row["method_code"]) not in METHODS:
        continue
    values = {}
    for i in range(1, 8):
        if row[f"param{i}_code"]:
            values[int(row[f"param{i}_code"])] = in_base_unit(
                row[f"param{i}_value"], int(row[f"param{i}_uom_code"])
            )
    units = db.execute(
        """SELECT DISTINCT conv_factor FROM axis a JOIN unit_of_measure m
        ON m.auth_name = a.uom_auth_name AND m.code = a.uom_code
        WHERE coordinate_system_auth_name = 'EPSG' AND coordinate_system_code = ?""",
        (system,),
    ).fetchall()
    assert len(units) == 1
    projected.append((int(code), name, int(geodetic), int(row["method_code"]), values, units[0][0]))

# --- Geographic systems -------------------------------------------------------------------

ELLIPSOIDS = {
    7030: "WGS84",
    7019: "GRS80",
    7011: "CLARKE_1880_IGN",
    7012: "CLARKE_1880_RGS",
    7013: "CLARKE_1880_ARC",
    7008: "CLARKE_1866",
    7022: "INTERNATIONAL_1924",
    7004: "BESSEL_1841",
    7020: "HELMERT_1906",
    7029: "WAR_OFFICE",
    7024: "KRASSOWSKY_1940",
}


def ellipsoid(code):
    if code in ELLIPSOIDS:
        return "Ellipsoid::" + ELLIPSOIDS[code]
    a, unit, inverse, b = db.execute(
        """SELECT semi_major_axis, uom_code, inv_flattening, semi_minor_axis FROM ellipsoid
        WHERE auth_name = 'EPSG' AND code = ?""",
        (code,),
    ).fetchone()
    a = number(in_base_unit(a, int(unit)))
    if inverse:
        return f"Ellipsoid::from_inverse({a}, {number(inverse)})"
    return f"Ellipsoid::from_axes({a}, {number(in_base_unit(b, int(unit)))})"


bases = {p[2] for p in projected}
geographic = []
for code, name, shape in db.execute(
    f"""SELECT g.code, g.name, d.ellipsoid_code FROM geodetic_crs g
    JOIN geodetic_datum d ON d.auth_name = g.datum_auth_name AND d.code = g.datum_code
    WHERE g.auth_name = 'EPSG' AND g.type = 'geographic 2D' AND g.deprecated = 0
    AND d.prime_meridian_code = 8901 AND g.coordinate_system_code = 6422
    AND (g.code IN ({','.join(map(str, bases))}) OR {usage('geodetic_crs', 'g.code')})
    ORDER BY CAST(g.code AS INTEGER)"""
):
    geographic.append((int(code), name, ellipsoid(int(shape))))
known = {g[0] for g in geographic}
projected = [p for p in projected if p[2] in known]

# --- Transformations ----------------------------------------------------------------------

shifts = []
for code, source, method, accuracy, *values in db.execute(
    """SELECT code, source_crs_code, method_code, accuracy, tx, ty, tz, rx, ry, rz,
    scale_difference, translation_uom_code, rotation_uom_code, scale_difference_uom_code
    FROM helmert_transformation h WHERE auth_name = 'EPSG' AND deprecated = 0
    AND target_crs_auth_name = 'EPSG' AND target_crs_code = 4326
    AND method_code IN (9603, 9606, 9607) ORDER BY CAST(source_crs_code AS INTEGER),
    CAST(code AS INTEGER)"""
):
    code, source, method = int(code), int(source), int(method)
    if source not in known or source == 4326:
        continue
    area, *limits = extent("helmert_transformation", code)
    sign = -1 if method == 9607 else 1
    t = [in_base_unit(x, int(values[7])) for x in values[:3]]
    r, scale = [0.0] * 3, 0.0
    if values[3] is not None:
        assert int(values[8]) == 9104 and int(values[9]) == 9202, (code, values)
        r = [sign * float(x) + 0.0 for x in values[3:6]]
        scale = float(values[6])
    size = (limits[2] - limits[0]) * (limits[3] - limits[1])
    accuracy = accuracy if accuracy is not None and accuracy < 900 else None
    shifts.append((code, source, t, r, scale, accuracy, area, limits, size))


def default(source):
    """For the largest area, then the most precise one, then the most recent one."""
    found = [s for s in shifts if s[1] == source]
    if not found:
        return 0
    return min(found, key=lambda s: (-s[8], s[5] if s[5] is not None else 1e9, -s[0]))[0]


lines = [
    "// SPDX-License-Identifier: MIT OR Apache-2.0",
    "//! Written by `scripts/generate-epsg.py`: do not edit.",
    "//!",
    f"//! From the EPSG geodetic parameter dataset {version}, owned by IOGP (<https://epsg.org>),",
    "//! with a selection of its content, and units changed to degrees and meters.",
    "//! Provided as is, without warranty, under its terms: <https://epsg.org/terms-of-use.html>.",
    "",
    "use super::{Geographic, Method, Projected, Shift};",
    "use crate::Ellipsoid;",
    "",
    "/// Geographic systems, sorted by code.",
    f"pub(super) static GEOGRAPHIC: [Geographic; {len(geographic)}] = [",
]
for code, name, shape in geographic:
    lines.append(
        f"Geographic {{ code: {code}, name: {text(name)}, ellipsoid: {shape}, shift: {default(code)} }},"
    )
lines += [
    "];",
    "",
    "/// Transformations to WGS 84, sorted by source, then by code.",
    f"pub(super) static SHIFTS: [Shift; {len(shifts)}] = [",
]
for code, source, t, r, scale, accuracy, area, *_ in shifts:
    accuracy = "None" if accuracy is None else f"Some({number(accuracy)})"
    lines.append(
        f"Shift {{ code: {code}, source: {source}, translation: {array(t)}, rotation: {array(r)},"
        f" scale: {number(scale)}, accuracy: {accuracy}, area: {text(area)} }},"
    )
lines += [
    "];",
    "",
    "/// Projected systems, sorted by code.",
    f"pub(super) static PROJECTED: [Projected; {len(projected)}] = [",
]
for code, name, base, method, v, unit in projected:
    if method == 9802:
        origin = [v[8822], v[8821], 1.0, v[8826], v[8827]]
        kind = f"Method::Lambert2([{number(v[8823])}, {number(v[8824])}])"
    else:
        origin = [v[8802], v[8801], v[8805], v[8806], v[8807]]
        kind = {9807: "Transverse", 9808: "TransverseSouth", 9801: "Lambert1"}[method]
        kind = f"Method::{kind}"
    lines.append(
        f"Projected {{ code: {code}, name: {text(name)}, base: {base}, method: {kind},"
        f" origin: {array(origin)}, unit: {number(unit)} }},"
    )
lines += ["];", ""]
TABLES.parent.mkdir(exist_ok=True)
TABLES.write_text("\n".join(lines))

# --- Results of PROJ ----------------------------------------------------------------------


def grid(west, south, east, north, count):
    """Points inside an area, not aligned."""
    for i in range(count):
        u, v = (i + 0.5) / count, (i * 0.618 + 0.3) % 1
        yield round(west + (east - west) * u, 6), round(south + (north - south) * v, 6)


lines = [
    f"# Written by scripts/generate-epsg.py with PROJ {pyproj.proj_version_str}: do not edit.",
    "# P: code of a projected system, longitude, latitude, x, y.",
    "# D: code of a transformation to WGS 84, longitude, latitude, and the results.",
]
world = [
    (3857, (-180, -85, 180, 85)),
    (3395, (-180, -80, 180, 84)),
    *((32600 + z, (z * 6 - 186, 0, z * 6 - 180, 84)) for z in (1, *range(26, 41), 60)),
    *((32700 + z, (z * 6 - 186, -80, z * 6 - 180, 0)) for z in (1, *range(26, 41), 60)),
]
places = world + [(p[0], extent("projected_crs", p[0])[1:]) for p in projected]
for code, area in places:
    crs = pyproj.CRS.from_epsg(code)
    change = pyproj.Transformer.from_crs(crs.geodetic_crs, crs, always_xy=True)
    for lon, lat in grid(*area, 4):
        x, y = change.transform(lon, lat, errcheck=True)
        lines.append(f"P {code} {lon} {lat} {x:.5f} {y:.5f}")
for code, *_, limits, _ in shifts:
    change = pyproj.Transformer.from_pipeline(f"urn:ogc:def:coordinateOperation:EPSG::{code}")
    for i, (lon, lat) in enumerate(grid(*limits, 3)):
        # These transformations are defined in 2D, with a height of 0.
        lat2, lon2 = change.transform(lat, lon, errcheck=True)
        lines.append(f"D {code} {lon} {lat} {lon2:.10f} {lat2:.10f}")
REFERENCE.parent.mkdir(exist_ok=True)
REFERENCE.write_text("\n".join(lines) + "\n")
print(len(geographic), "geographic,", len(projected), "projected,", len(shifts), "transformations")

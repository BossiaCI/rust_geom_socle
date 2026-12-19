# geom

Geometry kernel in Rust: shapes, exact predicates, boolean operations, spatial indexes, map projections and geodesy, for GIS and modeling.

- **Reliable**: decisions use exact arithmetic, and results are compared with JTS, PROJ and GeographicLib.
- **Light**: `no_std`, without `unsafe` code. `num-traits` is the only required dependency.
- **For Africa too**: more than 300 coordinate systems used there, by EPSG code.

```rust
use geom::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A field next to a well, given by its longitude and latitude.
    let map = Crs::from_epsg(32630)?; // UTM zone 30 north, in meters.
    let well = Crs::WGS84.convert(Point::new([-4.0, 5.3]), &map)?;
    let field = Polygon::from(Aabb::from_corners(well, well + Vector::new([500.0, 300.0])));

    // What is farther than 200 m from the well.
    let usable = field.difference(&well.buffer(200.0)?)?;
    let hectares = usable.area() / 10_000.0;
    assert!((hectares - 11.9).abs() < 0.1);
    Ok(())
}
```

See the [architecture guide](https://github.com/BossiaCI/rust_geom_socle/blob/main/geom/ARCHITECTURE.md), and the [changelog](https://github.com/BossiaCI/rust_geom_socle/blob/main/geom/CHANGELOG.md).

## Features

| Feature | Content |
|---|---|
| `std` (default) | Standard library |
| `libm` | Math functions without `std` |
| `wkt`, `wkb`, `geojson` | Formats |
| `geo-types`, `glam`, `nalgebra`, `mint` | Conversions to other crates |

## License

MIT or Apache-2.0, at your choice. Geodesics are adapted from GeographicLib (MIT, Charles Karney). Parameters of coordinate systems come from the EPSG Geodetic Parameter Dataset, owned by IOGP, under its [terms of use](https://epsg.org/terms-of-use.html).

# Licenses of the test and reference data

None of this data is in the repository: [`scripts/fetch-data`](../../scripts/fetch-data) downloads it to `data/cache/`, which git ignores. Each dataset keeps its own license, independent of the licenses of the code (ADR-0010).

**Rules for adding a dataset**

- The license must allow commercial use, because of the enterprise edition. Non-commercial, no-derivatives and unknown licenses are refused.
- The URL must point to a fixed version (tag, commit, dated snapshot), never to a "latest" file.
- List it in the table below; CI checks this.

| Dataset | License | Obligations if the data, or a product made from it, is distributed |
|---|---|---|
| `osm-extracts` | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) | **Show "© OpenStreetMap contributors"** with a link to <https://www.openstreetmap.org/copyright>. A database derived from OSM and distributed, such as an offline package, must be offered under the ODbL. |
| `natural-earth` | [Public domain](https://www.naturalearthdata.com/about/terms-of-use/) | None. |
| `geoboundaries` | Per file, see below | For the CC BY files, the notices listed below. |
| `copernicus-dem` | [Copernicus DEM GLO-30 license](https://spacedata.copernicus.eu/collections/copernicus-digital-elevation-model) | Show the notice below. |
| `jts` | [EPL 2.0 or EDL 1.0 (BSD 3-Clause)](https://github.com/locationtech/jts/blob/1.20.0/LICENSES.md) | Keep the license notice. Never copied into this repository. |
| `geodesy-short` | [CC0 1.0](https://doi.org/10.5281/zenodo.32156) | None. Subset of `geodesy`. |
| `geodesy` | CC0 1.0: [GeodTest](https://doi.org/10.5281/zenodo.32156), [TMcoords](https://doi.org/10.5281/zenodo.32470) | None. |
| `thingi10k` | Public domain or CC0 1.0, per file, see below | None. |

## Copernicus DEM notice

For unmodified data:

> © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

For adapted or modified data, such as our terrain tiles (ADR-0020):

> produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

## geoBoundaries, per file

Licenses and sources as given by the geoBoundaries API (gbOpen release) on 2026-12-18.

| File | Year | License | Source |
|---|---|---|---|
| `SEN-ADM0`, `SEN-ADM1`, `SEN-ADM2` | 2019 | CC BY 3.0 IGO | Government of Senegal, OCHA ROWCA |
| `CIV-ADM0` | 2018 | Public domain | Natural Earth |
| `CIV-ADM1` | 2016 | CC BY 4.0 | World Bank Group, OCHA Côte d'Ivoire |
| `CIV-ADM2` | 2016 | CC BY 4.0 | World Bank |
| `KEN-ADM0` | 2020 | Public domain | RCMRD GeoPortal, geoBoundaries |
| `KEN-ADM1` | 2020 | Public domain | RCMRD GeoPortal, Africa GeoPortal |
| `KEN-ADM2` | 2020 | CC BY 3.0 IGO | IEBC, OCHA ROSEA |

When a CC BY file, or a product made from it, is distributed, show together ([CC BY 4.0, section 3(a)](https://creativecommons.org/licenses/by/4.0/legalcode), [CC BY 3.0 IGO, section 4](https://creativecommons.org/licenses/by/3.0/igo/legalcode)):

- the source given in the table, the title of the file, and a link to geoBoundaries;
- the name of the license and a link to it: <https://creativecommons.org/licenses/by/4.0/> or <https://creativecommons.org/licenses/by/3.0/igo/>;
- whether the data was modified (simplified, reprojected, cut into tiles...);
- any copyright, license or warranty notice supplied with the data.

Example: "Administrative boundaries CIV-ADM1: World Bank Group, OCHA Côte d'Ivoire, via geoBoundaries, CC BY 4.0, simplified."

## EPSG registry

`geom-geo` contains a part of the [EPSG Geodetic Parameter Dataset](https://epsg.org), owned by IOGP, under its [terms of use](https://epsg.org/terms-of-use.html): free, also in commercial software, if the dataset itself is not what is sold. The owner must be named, and users told about these terms. Units are changed to degrees and meters, and rotations to the position vector convention, with the same results. The data come as is, without any warranty.

## Thingi10K, per file

Topology computed after merging identical vertices. χ is the Euler characteristic (V − E + F).

| File | License | Model, author | Triangles | χ | Use |
|---|---|---|---|---|---|
| `41458` | Public domain | SuperShapes in OpenScad, WilliamAAdams | 480 | 2 | Valid, genus 0 |
| `48270` | Public domain | Dolls bed, andrewar | 28 592 | 2 | Valid, genus 0, larger |
| `63769` | CC0 | Articulated Floor Plinth, watsdesign | 284 | −2 | Valid, genus 2 |
| `1621241` | CC0 | Parametric fan grille, jridley | 1 044 | −30 | Valid, genus 16 |
| `97162` | CC0 | 3-bit Mechanical Punch Card Reader, chris | 550 | 0 | Open: 118 boundary edges |
| `46541` | Public domain | RC Airplane Bomb Drop, foxdewayne | 628 | −9 | Non-manifold: 20 edges with more than two faces |
| `225354` | CC0 | Spiff.scad, stuartpb | 2 088 | 2 | Closed, but self-intersecting (Thingi10K metadata) |
| `80105` | CC0 | Lion, 2nd century India, aylr | 16 199 | 0 | 3D scan with 2 boundary and 2 non-manifold edges |

## Refused

- **Stanford 3D Scanning Repository** (bunny, dragon): [its terms](https://graphics.stanford.edu/data/3Dscanrep/) forbid commercial use without permission. The Thingi10K meshes above replace it.
- **Other Thingi10K models**: most are under share-alike, non-commercial or GPL licenses. Only public domain and CC0 files are used.

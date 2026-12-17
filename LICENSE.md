# Licensing

This repository is the **community edition** of the ecosystem. Different parts are under different licenses (see [ADR-0010](docs/adr/0010-licences-et-editions.md)).

| Path | License | Files |
|---|---|---|
| `geom/` (all `geom-*` crates) | MIT OR Apache-2.0, at your option | [`geom/LICENSE-MIT`](geom/LICENSE-MIT), [`geom/LICENSE-APACHE`](geom/LICENSE-APACHE) |
| `apps/` (platform, data tools, applications) | GNU AGPL-3.0-only | [`apps/LICENSE`](apps/LICENSE) |
| `docs/`, `scripts/`, CI configuration | MIT OR Apache-2.0, at your option | same as `geom/` |

**Commercial license.** Everything under `apps/` is also available under a commercial license, for organizations that cannot comply with the AGPL. An **enterprise edition** with additional modules (multi-user server, synchronization, SSO, enterprise connectors, support) is distributed separately under a proprietary license.

Copyright (c) 2026 Jean-Christophe Bossia Daha and the contributors.

Each source file carries an `SPDX-License-Identifier` header that states its license.

# wikit-sync

An independent SQLite-backed personal-data service for notes, bookmarks, dictionary references and portable preferences. It provides an Axum router and a standalone binary. The instance ID and account ID identify a sync destination.

## Run

```sh
umask 077
export WIKIT_SYNC_DB="$PWD/sync.sqlite"
cargo run --locked -p wikit-sync -- create reader
cargo run --locked -p wikit-sync -- serve
```

Save the first command's JSON credential securely. The server listens on `127.0.0.1:8890` by default. Set `WIKIT_SYNC_BIND` to override. Use TLS through a reverse proxy when connecting from another device. Local administrators provision accounts without contacting another service.

## Protocol version 1

| Request | Behavior |
| --- | --- |
| `GET /v1/capabilities` | Instance UUID, protocol and snapshot format versions. |
| `POST /v1/sync` | Apply an object mutation. Supply a unique mutation ID and the last known server revision of the object. |
| `GET /v1/sync?after=0` | Up to 100 latest object changes including deletion markers, in revision order. Continue from the **last returned record's revision** until the cursor reaches `head`. |
| `GET /v1/export` | Current account revision in `base` and a portable versioned snapshot. |
| `POST /v1/import` | Replace the destination account's records with the snapshot. Supply the **destination's** current `base`. Missing records become tombstones. Expired or stale replacements fail atomically. |
| `GET /v1/devices` | List device IDs and names for this identity. |
| `POST /v1/devices` | With a current device bearer, post `{"label":"tablet"}` to obtain a separate device bearer. Transfer the credential privately. |
| `DELETE /v1/devices/{id}` | Revoke that device on this account. Self-hosted provisioning and backup copies should be kept secure. |

Send `Authorization: Bearer <token>` on every endpoint except capabilities. Tokens are random, stored as digests and scoped to a single instance and account. A self-hosted account starts with 16 MiB of logical data capacity. Register at most 64 devices per identity.

```json
{"mutation":"edit-001","id":"note-001","kind":"note","body":"My own reading note","base":0}
```

Allowed application kinds are `note`, `bookmark`, `dictionary_ref` and `preference`. Body is a UTF-8 string (up to 64 KiB) or null for deletion. Use opaque portable dictionary/edition references and keep server passwords, device paths and raw dictionary resources local. An application can preserve an unavailable reference until the user rebinds its dictionary.

Persist the mutation ID and body in the client's offline queue. Repeating the same mutation returns its original outcome. Reusing the ID for another payload returns 409. A concurrent change with a stale object revision returns 409 with `conflict_copy` and its revision. The other device's incoming value (including a proposed deletion) is preserved as an independent conflict record in the feed and export. Merge using a new mutation against the current original, then delete the conflict copy with its current revision. Keep the local queue on failures such as expired access or insufficient space. The service checks revision, data, quota and deduplication in one transaction.

Snapshots contain live records and conflict copies. They exclude device credentials and instance IDs. Importing into a new instance creates new revisions; start its cursor at zero. Keep pending local changes and identities isolated when changing destination. SQLite backup tooling may also be used for full-instance disaster recovery; full database backups contain credential digests and personal data.

# Architecture

## Stack

- **backend/**: Rust, axum, sqlx with SQLite, reqwest for the Drive API. One process on one port serves the S3 API, and under the `/_` path the console API and the built console as static files.
- **frontend/**: SvelteKit (Svelte 5) with shadcn-svelte and Tailwind CSS, built as a static SPA.

## How objects map to Drive

- Object metadata (buckets, keys, sizes, ETags, user metadata) lives in SQLite. Bytes live in Drive.
- Every object is stored as one or more **chunks**. Each chunk is a file in the `gdrive-s3` folder of one Drive account.
- A write goes to the enabled account with the most free space. When the object is larger than that account's free space, it is split across several accounts.
- Multipart uploads store each part directly as chunks, so nothing is staged on local disk.
- Reads stream from Drive, including byte ranges that span chunks.
- When an object is overwritten or deleted, its Drive files go into a GC queue and are removed after a one-hour grace period, so downloads that are still streaming can finish.

## Users and isolation

Anyone can register on the console unless `ALLOW_REGISTRATION=false`. Each user owns their Drive accounts, buckets, access keys, and multipart uploads; S3 requests only see buckets of the key's owner. The platform admin (seeded from `ADMIN_EMAIL`) manages users and the shared Google OAuth client.

## Project layout

| Path | Contents |
|---|---|
| `backend/src/s3.rs` | S3 API handlers |
| `backend/src/sigv4.rs`, `body.rs` | Signature V4 and `aws-chunked` decoding |
| `backend/src/storage.rs` | Chunk placement, reads, GC |
| `backend/src/drive.rs` | Google Drive client and local test store |
| `backend/src/admin.rs` | Console API: auth, accounts, buckets, keys, admin |
| `backend/migrations/` | SQLite schema |
| `frontend/src/routes/` | Console pages |

## Limits worth knowing

- Google Drive caps uploads at 750 GB per account per day and throttles bursts of API calls. Rate-limited calls are retried with backoff.
- Throughput is bounded by the Drive API, not by local disk. gdrive-s3 suits backups, archives, and media more than hot, small-object workloads.
- The SQLite database is the only index of where chunks live. Back it up.

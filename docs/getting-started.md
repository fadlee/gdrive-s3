# Getting started

How to run gdrive-s3 on your own machine.

For a prebuilt Linux binary, see [Deployment](./deployment.md#install-a-release). To build from source, install stable Rust and Node.js 24 with pnpm 11.

## Build and run from source

```sh
cp .env.example backend/.env

(cd frontend && pnpm install --frozen-lockfile && pnpm build)
(cd backend && cargo run --release --locked)
```

Set at least `ADMIN_PASSWORD` and `APP_SECRET` in `backend/.env`. A good secret is the output of `openssl rand -hex 32`. Keep `APP_SECRET` stable: it signs console sessions and OAuth state.

The S3 API and the console share one listener, `LISTEN` (default `0.0.0.0:9000`). The console lives under the `/_` path. Sign in at http://localhost:9000/_/ with `ADMIN_EMAIL` / `ADMIN_PASSWORD`.

## Configuration

| Variable | Default | Purpose |
|---|---|---|
| `ADMIN_EMAIL` | `admin@gdrive-s3.local` | Platform admin, seeded on startup |
| `ADMIN_PASSWORD` | required | Platform admin password |
| `APP_SECRET` | required | Signs sessions and OAuth state |
| `LISTEN` | `0.0.0.0:9000` | Listen address for the S3 API and the console |
| `PUBLIC_URL` | `http://localhost:9000` | Public server URL; the console is at `PUBLIC_URL/_` and the OAuth redirect URI at `PUBLIC_URL/_/api/oauth/callback` |
| `S3_PUBLIC_URL` | `PUBLIC_URL` | Public S3 endpoint shown in the console |
| `S3_REGION` | `us-east-1` | Region clients must sign with |
| `S3_DOMAIN` | unset | Enables virtual-host style (`bucket.s3.example.com`) |
| `DATABASE_URL` | `sqlite://data/gdrive-s3.db` | SQLite database |
| `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` | unset | OAuth client; can also be set in the console |
| `S3_ACCESS_KEY` / `S3_SECRET_KEY` | unset | Root access key, created or updated on startup |
| `ALLOW_REGISTRATION` | `true` | Set to `false` to stop new sign-ups on the console |
| `LOCAL_STORE_DIR` | unset | Enables local test accounts for the platform admin (development only) |

## Trying it without Google

Set `LOCAL_STORE_DIR=data/local-store`, sign in as the platform admin, and add **local test accounts** on the Drive accounts page. They behave like Drive accounts with a fixed quota but keep chunks on local disk, which makes it easy to watch pooling and cross-account splitting with small quotas.

## Frontend development

Run `pnpm dev` in `frontend/`. It serves the console at http://localhost:5173/_/ and proxies `/_/api` to `BACKEND_URL` (default http://127.0.0.1:9000), so keep the backend running.

The privacy page (`/privacy`, useful for Google's consent screen) shows a contact address when the console is built with `VITE_CONTACT_EMAIL=you@example.com`, for example in `frontend/.env`.

## Tests

```sh
(cd frontend && pnpm check && pnpm build)
(cd backend && cargo test --locked)
```

The backend tests include the SigV4 vectors from the AWS documentation and the `aws-chunked` decoder.

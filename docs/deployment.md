# Deployment

The gdrive-s3 binary includes the web console. You do not need Node.js, Rust, or a frontend folder on the server.

## Install a release

1. Run `uname -m` on the server to find its architecture.
2. Download the matching binary and its `.sha256` file from the same GitHub Release.

   | `uname -m` | Binary | Compatibility |
   |---|---|---|
   | `aarch64` | `gdrive-s3-linux-arm64` | ARM64 Linux, including Oracle Cloud Ampere. Does not require glibc. |
   | `x86_64` | `gdrive-s3-linux-amd64` | x86-64 Linux with glibc 2.35 or newer. |

3. From the download directory, compare the binary with its SHA-256 checksum. This example uses the ARM64 binary:

   ```sh
   sha256sum -c gdrive-s3-linux-arm64.sha256
   ```

4. If the checksum matches, install the binary:

   ```sh
   install -m 755 gdrive-s3-linux-arm64 gdrive-s3
   ```

5. Set `ADMIN_PASSWORD` and `APP_SECRET` in the environment or in a `.env` file in the working directory. See [Getting started](./getting-started.md).
6. Run `./gdrive-s3` from that directory.

## Run with Docker

Download the image from GitHub Container Registry (GHCR). Docker selects the AMD64 or ARM64 image for your server.

1. Create a `.env` file with a strong `ADMIN_PASSWORD` and a stable `APP_SECRET`. See [Getting started](./getting-started.md).
2. If you set `S3_LISTEN` or `ADMIN_LISTEN`, bind them to `0.0.0.0` inside the container.
3. Run the image with a named volume for the SQLite database:

   ```sh
   docker run -d --name gdrive-s3 --restart unless-stopped \
     --env-file .env \
     -p 127.0.0.1:9000:9000 -p 127.0.0.1:9001:9001 \
     -v gdrive-s3-data:/home/nonroot \
     ghcr.io/fadlee/gdrive-s3:v0.1.1
   ```

4. Open the console at `http://localhost:9001` on the Docker host.

To open a shell in the container, run:

```sh
docker exec -it gdrive-s3 /bin/sh
```

When you replace the container, reuse the `gdrive-s3-data` volume and the same `.env` file.

## Build from source

Build the console before you compile the binary:

```sh
(cd frontend && pnpm install --frozen-lockfile && pnpm build)
(cd backend && cargo build --release --locked)
```

The binary is at `backend/target/release/gdrive-s3`.

## Publish a release

Push a version tag on the commit you want to release. For example:

```sh
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions builds and tests both binaries before it publishes the release. Then it uses those release files to build and publish the Docker image. It does not deploy to your server.

## Production configuration

Set both listeners to loopback addresses before you put a reverse proxy in front of them:

```sh
S3_LISTEN=127.0.0.1:9000
ADMIN_LISTEN=127.0.0.1:9001
PUBLIC_URL=https://console.example.com
S3_PUBLIC_URL=https://s3.example.com
```

## Running as a service

Use a fixed working directory for `.env` and the database. This example uses a systemd service:

```ini
[Unit]
Description=gdrive-s3
After=network-online.target

[Service]
WorkingDirectory=/opt/gdrive-s3
ExecStart=/opt/gdrive-s3/gdrive-s3
Restart=always
User=gdrive-s3

[Install]
WantedBy=multi-user.target
```

Before you upgrade, stop the service and back up the database. Replace the binary, keep the working directory and `.env`, then start the service.

## Reverse proxy

Both services listen on `127.0.0.1`. Point two hostnames at them, for example with nginx:

```nginx
server {
    server_name s3.example.com;
    client_max_body_size 0;
    proxy_request_buffering off;
    proxy_buffering off;
    location / {
        proxy_pass http://127.0.0.1:9000;
        proxy_set_header Host $host;
    }
}

server {
    server_name console.example.com;
    location / {
        proxy_pass http://127.0.0.1:9001;
        proxy_set_header Host $host;
    }
}
```

Keep the `Host` header intact on the S3 hostname: SigV4 signs it. Sign-in attempts are throttled per client address, taken from the last `X-Forwarded-For` hop (or `X-Real-IP`) when the request comes from a proxy on loopback, so make sure your proxy sets one of them. Disable request buffering and body size limits so large uploads stream through.

## Backups

The SQLite database is the only index that maps objects to Drive files. From the working directory, back it up regularly:

```sh
sqlite3 data/gdrive-s3.db ".backup backup.db"
```

Without the index, only the Drive file names include `bucket/key` to help you recover the data.

# Contributing

Thanks for your interest in gdrive-s3!

## Workflow

1. Open an issue before large changes, so we agree on the direction before you start coding.
2. Fork the repo and branch off `main`.
3. Run the project locally following [docs/getting-started.md](./docs/getting-started.md). Local test accounts (`LOCAL_STORE_DIR`) let you work without Google.
4. Make sure every check passes before opening a pull request:

   ```sh
   (cd frontend && pnpm check && pnpm build)
   (cd backend && cargo test --locked)
   ```

5. Schema changes go in a new file under `backend/migrations/`. Never edit a migration that has already been released.

## Code guidelines

- Keep the S3 behaviour faithful to AWS. When in doubt, check what the AWS CLI or SDKs send and expect, and add a test.
- Write comments only to explain *why*, not to repeat what the code does.
- Never commit secrets, `backend/.env`, databases, or OAuth client files.

## License of contributions

gdrive-s3 is licensed under the AGPL-3.0-or-later. By submitting a pull request you agree that your contribution is released under the same license.

## Reporting bugs

Use the **Bug report** template when opening an issue. For security issues, follow [SECURITY.md](./SECURITY.md).

# Connecting Google accounts

gdrive-s3 stores data in Google Drive through an OAuth client that you own. The platform admin sets it up once; after that every user can connect Drive accounts with one click.

## 1. Google Cloud project

1. Create (or pick) a project in [Google Cloud Console](https://console.cloud.google.com).
2. Enable the **Google Drive API**.

## 2. Google Auth Platform (consent screen)

1. Set the app name, support email, and audience **External**.
2. Add the privacy policy URL `${PUBLIC_URL}/_/privacy` if Google asks for one.
3. Publish the app. While it stays in **Testing**, only listed test users can connect, and their refresh tokens expire after 7 days.

gdrive-s3 asks only for `openid`, `email`, and `https://www.googleapis.com/auth/drive.file`. The `drive.file` scope limits the app to files it created.

## 3. OAuth client

1. Create an OAuth client of type **Web application**.
2. Add the authorized redirect URI `${PUBLIC_URL}/_/api/oauth/callback`. The console shows the exact value.
3. Click **Download JSON**.

## 4. Give the client to gdrive-s3

On the **Drive accounts** page, drop the downloaded JSON file into the setup card, or enter the client ID and secret by hand. Setting `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` in `backend/.env` works too.

## 5. Connect accounts

Click **Connect Google account** once per account. Each account gets a `gdrive-s3` folder that holds its chunks. Use **Accept writes** to stop new data going to an account without touching what is already there.

Accounts that hold data cannot be removed from the console, since that would orphan objects.

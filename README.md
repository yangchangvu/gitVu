# gitVu

Git Multi-Account Manager — desktop app (Tauri v2 + React + TypeScript) to manage and switch between multiple Git accounts.

## Features

- Manage multiple Git accounts (GitHub, GitLab, Bitbucket)
- Switch account: updates git global config + SSH config + HTTPS credentials
- Generate SSH keys directly from the app
- Copy public key to clipboard
- Test SSH connection
- System tray icon for quick switching

## Development

```bash
npm install
npm run tauri dev
```

## Build

```bash
npm run tauri build
```

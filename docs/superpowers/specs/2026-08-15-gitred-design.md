# gitVu — Git Multi-Account Manager

**Ngày:** 2026-08-15
**Phase:** A (MVP) — mở rộng lên B (per-repo override) và C (full GUI git client) sau.

## Mục tiêu

Công cụ desktop (Tauri v2 + React + TypeScript) để quản lý và switch nhanh giữa nhiều tài khoản Git (GitHub trước, mở rộng GitLab/Bitbucket sau). Switch cập nhật: git global config (`user.name` / `user.email`), SSH config (`IdentityFile`), và HTTPS credentials (Windows Credential Manager qua GCM).

## Tech Stack

| Lớp | Công nghệ |
|---|---|
| Shell | Tauri v2 |
| Frontend | React 19 + TypeScript + Vite 7 |
| UI | Tailwind CSS + shadcn/ui |
| Backend | Rust (trong `src-tauri`) |
| Storage | JSON file + OS Keychain (Windows Credential Manager) |

## Kiến trúc

```
┌─────────────────────────────────────┐
│  Frontend (React)                    │
│  - Account list + form + status bar  │
│  - Gọi Rust qua invoke()             │
└──────────────┬──────────────────────┘
               │ Tauri IPC
┌──────────────▼──────────────────────┐
│  Rust Backend (src-tauri/src)        │
│  ├─ commands.rs  (#[tauri::command]) │
│  ├─ account.rs   (CRUD accounts)      │
│  ├─ git_config.rs (đọc/ghi .gitconfig)│
│  ├─ ssh.rs       (đọc/ghi ~/.ssh/config)│
│  ├─ credential.rs (cmdkey Windows)   │
│  └─ tray.rs      (system tray icon)  │
└──────────────────────────────────────┘
               │
   ┌───────────┼───────────┐
   ▼           ▼           ▼
 ~/.gitconfig  ~/.ssh/    Windows
               config    Credential
                         Manager
```

## Data Model

### `~/.gitred/accounts.json`

```json
{
  "accounts": [
    {
      "id": "acc_work",
      "label": "Work",
      "name": "yang.changvu",
      "email": "duongtruongvu21@gmail.com",
      "provider": "github",
      "ssh_key_path": "~/.ssh/id_ed25519_github",
      "https_token_label": "git:https://github.com",
      "https_username": "yangchangvu",
      "use_ssh": true
    }
  ]
}
```

- `id`: unique slug, dùng cho CLI/tray.
- `use_ssh`: true → switch SSH config; false → switch HTTPS credential.
- HTTPS token value lưu trong Windows Credential Manager, không lưu JSON.

### `~/.gitred/state.json`

```json
{
  "active_account_id": "acc_work"
}
```

## Switch Account Flow

1. Đọc account theo `id` từ `accounts.json`.
2. **Git config**: chạy `git config --global user.name "<name>"` và `git config --global user.email "<email>"`.
3. **Nếu `use_ssh`**: rewrite block `Host github.com` trong `~/.ssh/config` → trỏ `IdentityFile` tới `ssh_key_path` của account. Giữ nguyên các host khác. Backup `~/.ssh/config` → `~/.ssh/config.gitred.bak` trước khi sửa.
4. **Nếu HTTPS**: dùng `cmdkey /delete:git:https://github.com` rồi `cmdkey /generic:git:https://github.com /user:<username> /pass:<token>` để set token mới.
5. Cập nhật `state.json` với `active_account_id`.
6. Emit event `account-switched` tới frontend để cập nhật UI.

## Tauri Commands (Rust → Frontend)

```rust
#[tauri::command]
async fn list_accounts() -> Result<Vec<Account>, String>

#[tauri::command]
async fn add_account(account: AccountInput) -> Result<Account, String>

#[tauri::command]
async fn update_account(id: String, account: AccountInput) -> Result<Account, String>

#[tauri::command]
async fn delete_account(id: String) -> Result<(), String>

#[tauri::command]
async fn switch_account(id: String) -> Result<(), String>

#[tauri::command]
async fn get_active_account() -> Result<Option<Account>, String>

#[tauri::command]
async fn detect_current_git_identity() -> Result<GitIdentity, String>
```

## System Tray

- Icon ở system tray (Windows).
- Right-click → menu: danh sách accounts + "Quit".
- Click account → switch ngay.
- Left-click → show/hide main window.

## Error Handling

- Mọi command trả `Result<T, String>` — lỗi đẩy về frontend hiển thị toast.
- Backup file trước khi sửa (`config.gitred.bak`).
- Nếu `accounts.json` không tồn tại → tạo rỗng, không crash.
- Validate `ssh_key_path` tồn tại trước khi switch SSH.

## Phân chia Phase

- **Phase A (MVP)**: account CRUD + switch (SSH + HTTPS) + system tray + GUI cơ bản.
- **Phase B**: per-repo override (mỗi repo gắn account cố định), detect repo từ Fork workspaces.
- **Phase C**: GUI git client (commit/push/pull/status viewer).

## Testing

- Rust self-check: `#[test]` cho account CRUD + config parser.
- Manual: switch account → verify `git config --global --list` + `cat ~/.ssh/config`.
- Không dùng test framework nặng, chỉ `cargo test`.

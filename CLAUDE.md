<!-- BEGIN BUILD-LOCATION -->
## Chỗ để bản build dùng được (shared builds folder)

Máy này lưu các bản build dùng được tại `C:/Users/Valentines/Desktop/dev/Exts/builds/gitVu/` — sau mỗi lần build thành công, hãy copy artifact vào đó để chạy/cài đặt trực tiếp từ bản copy trong `builds/`.

```bash
# Build chính thức qua Tauri CLI (tự động build frontend Vite + bundle production):
npm install
npm run tauri build
copy src-tauri\target\release\gitvu.exe C:\Users\Valentines\Desktop\dev\Exts\builds\gitVu\
```

- Artifact cần copy: `gitvu.exe` (từ `src-tauri/target/release/`).
- Bắt buộc chạy `npm install` trước (repo có `package-lock.json`). Khi chạy `npm run tauri build`, Tauri sẽ tự động chạy `beforeBuildCommand` (`npm run build`) và bundle đúng chế độ production.
- Cây nguồn (`target/release`, `dist`) giữ nguyên tại chỗ — chỉ copy file vào `builds/gitVu/`.
- Thư mục gốc `C:/Users/Valentines/Desktop/dev/Exts/builds/` chứa chung các project, kèm script copy `collect.ps1`.
- Lưu ý: phiên bản khai báo không nhất quán — `package.json` và `tauri.conf.json` ghi `0.2.0`, còn `src-tauri/Cargo.toml` ghi `0.1.0`.
- App quản lý git account bằng cách ghi git global config, `~/.ssh/config` và Windows Credential Manager; có icon trên system tray. Frontend không có test; Rust có unit test `test_expand_tilde` trong `src-tauri/src/switcher.rs` (chạy bằng `cargo test`).
- `C:/Users/Valentines/Desktop/dev/Exts/builds/` là output sinh ra, không bao giờ commit vào repo này (nó nằm ngoài repo nên không cần thêm `.gitignore`).
<!-- END BUILD-LOCATION -->

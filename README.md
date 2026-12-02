# DeskNote

Ứng dụng Sticky Notes gọn nhẹ cho macOS lấy cảm hứng từ **Windows Sticky Notes**, viết bằng **Rust (Tauri v2)** và **Vanilla TypeScript + CSS** (bundle hoàn chỉnh ~3.7 MB).

## Tính năng chính

- **App trung tâm (`DeskNote Hub`)**: Quản lý tập trung toàn bộ các note con — hiển thị trạng thái `Đang mở` / `Đang ẩn` đồng bộ live hai chiều, tìm kiếm tức thì (`⌘F`), lọc theo trạng thái (`Tất cả` / `Đang mở` / `Đã ghim`) và 7 màu, bật/ẩn hàng loạt hoặc từng note con.
- **Đa cửa sổ Sticky Notes độc lập**: 7 bảng màu chuẩn Windows Sticky Notes (Vàng, Xanh lá, Hồng, Tím, Xanh dương, Xám sáng, Than chì), ghim nổi trên cùng (`Always on Top`), tự động ghi nhớ vị trí & kích thước cục bộ theo từng màn hình, gõ tiếng Việt IME an toàn.
- **Đồng bộ đám mây (iCloud Drive / Google Drive / Thư mục tuỳ chọn)**: Lưu mỗi ghi chú thành 1 file `.md` (YAML frontmatter + nội dung) ghi nguyên tử kèm FSEvents watcher tự cập nhật thời gian thực khi sửa từ thiết bị khác.
- **Tích hợp Apple Notes (`Notes.app`)**: Tạo & đồng bộ ghi chú vào thư mục `DeskNote` trong Apple Notes (hỗ trợ chế độ Thủ công, Tự động đẩy khi sửa, và Đồng bộ 2 chiều) để xem/sửa trên iPhone/iPad qua iCloud Notes.
- **macOS Menu Bar Tray**: Chạy gọn trên thanh Menu Bar; đóng cửa sổ vẫn giữ dữ liệu & icon tray để gọi lại Hub tức thì.

## Cài đặt & Sử dụng nhanh

Sau khi build, file ứng dụng nằm tại `build/DeskNote.app`:

```bash
# Mở trực tiếp ứng dụng
open build/DeskNote.app

# Hoặc chép vào thư mục Applications của macOS
cp -R build/DeskNote.app /Applications/
```

## Phát triển & Build từ mã nguồn

Yêu cầu: **Rust >= 1.84.1**, **Node.js >= 20**.

```bash
# Cài đặt dependencies frontend
npm install

# Kiểm tra TypeScript & build frontend
npm run typecheck && npm run build

# Chạy unit tests phía Rust
CARGO_TARGET_DIR=/tmp/desknote-target cargo test --manifest-path src-tauri/Cargo.toml

# Chạy chế độ phát triển (hot reload)
CARGO_TARGET_DIR=/tmp/desknote-target npm run tauri dev

# Đóng gói bản release DeskNote.app
CARGO_TARGET_DIR=/tmp/desknote-target npm run tauri build -- --bundles app
```

> **Lưu ý khi build trên ổ gắn ngoài / OneDrive:** `src-tauri/.cargo/config.toml` đã tắt `incremental` để tránh lỗi file lock (`os error 45`), và đặt `CARGO_TARGET_DIR=/tmp/desknote-target` giúp biên dịch nhanh hơn đáng kể trên SSD nội bộ.

## Tự động build với GitHub Actions

- **CI Build (`.github/workflows/ci.yml`)**: Tự động chạy typecheck, `cargo test` và đóng gói `DeskNote-macos-arm64.dmg` + `.app.zip` (tải trực tiếp trong tab **Actions → Artifacts**) mỗi khi push vào `main` hoặc mở Pull Request.
- **Release Build (`.github/workflows/release.yml`)**: Tự động build cả 2 bản **Apple Silicon (`arm64`)** và **Intel (`x64`)** kèm file `SHA256SUMS.txt` và đăng lên **GitHub Releases** khi bạn push tag `v*`:

```bash
git tag v0.1.0
git push origin v0.1.0
```


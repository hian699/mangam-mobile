# Cấu hình tài khoản và Turnstile

**Bản mobile hiện chỉ đọc với tư cách khách.** `HIEN_TRUYEN_GATEWAY` chọn origin HTTPS khi build; nó không bật đăng nhập. Đăng nhập ở trình duyệt hệ thống không tự tạo phiên cho app GPUI.

## 1. Cấu hình web và backend

Dùng hai file `.env.example` trong `mangam` và `mangam-backend-rs` để tra tên biến. Đó là mẫu local, không phải cấu hình production.

| Nơi cấu hình | Biến | Giá trị cần dùng |
| --- | --- | --- |
| Build Next.js (`mangam`) | `NEXT_PUBLIC_TURNSTILE_SITEKEY` | Site key **công khai** của widget Cloudflare cho hostname web. Build lại Next.js khi đổi key. |
| Runtime server | `TURNSTILE_SECRET_KEY`, `TURNSTILE_COOKIE_SECRET` | Secret Cloudflare tương ứng với site key và khóa ký cookie xác minh. Dùng cùng khóa ký trên các tiến trình phát hành hoặc xác minh cookie này. Nếu không đặt khóa riêng, code dùng `TURNSTILE_SECRET_KEY` làm fallback. |
| Runtime web và Rust | `SITE_URL`, `COOKIE_SECURE`, `COOKIE_DOMAIN` | `SITE_URL` là public HTTPS origin có hostname khớp cấu hình Turnstile. Dùng `COOKIE_SECURE=true` trên HTTPS. Để `COOKIE_DOMAIN` trống nếu không cần chia sẻ cookie đăng nhập giữa các hostname; cookie xác minh mặc định dùng domain lấy từ `SITE_URL`. |
| Runtime server | `AUTH_JWT_SECRET`, `PEPPER`, `DATABASE_URL`, `REDIS_URL` | Dùng cấu hình hiện có của môi trường. Không đổi ngẫu nhiên khóa ký hoặc pepper: access token cũ có thể mất hiệu lực và mật khẩu hiện có có thể không còn xác minh được. |

Giữ nguyên chính sách `TURNSTILE_REQUIRED` và `TURNSTILE_IP_BINDING`. Với `guest`, khách cần xác minh khi truy cập ảnh chương; với `all`, cả người đã đăng nhập vẫn cần xác minh. Nếu web có origin bổ sung hợp lệ, cấu hình đúng origin trong `CSRF_TRUSTED_ORIGINS`; Rust cũng đọc `CORS_ALLOWED_ORIGINS`. Không tắt CSRF hoặc Turnstile để app chạy. Không đưa secret, mật khẩu hoặc giá trị cookie vào APK/IPA, Git hay log.

## 2. Tên cookie mặc định

| Mục đích | Tên nội bộ và biến đổi tên | Tên public khi bật obfuscation |
| --- | --- | --- |
| Phiên đăng nhập | `auth_token` — `AUTH_JWT_COOKIE`, sau đó là `AUTH_COOKIE_NAME` | `_gid` — `COOKIE_DISPLAY_AUTH` |
| Gia hạn phiên | `auth_refresh` — `AUTH_REFRESH_COOKIE`, sau đó là `REFRESH_COOKIE_NAME` | `_gat` — `COOKIE_DISPLAY_REFRESH` |
| Xác minh người dùng | `human_verified` — `HUMAN_COOKIE_NAME` | `_fbp` — `COOKIE_DISPLAY_HUMAN` |

Đây là tên mặc định trong mã nguồn, không phải tên đã xác nhận trên một deployment. Khi `COOKIE_OBFUSCATION_ENABLED` được bật, gateway đổi tên và mã hóa những cookie này; `COOKIE_CIPHER_KEY` chỉ ở server. Client quản lý cookie do gateway cấp qua `Set-Cookie`, không hardcode tên, không giải mã và không lấy cookie từ trình duyệt.

Cookie đăng nhập và gia hạn có `HttpOnly`, `SameSite=Lax`, `Path=/`; cookie xác minh có `HttpOnly`, `SameSite=Strict`, `Path=/`. Access mặc định 15 phút (`AUTH_JWT_TTL`), refresh 30 ngày (`REFRESH_TOKEN_TTL` phía Rust; helper web đọc `AUTH_REFRESH_TTL`), xác minh tối đa 7 ngày.

## 3. Phần còn thiếu để đăng nhập trên app

1. **Web:** dùng `/auth` và `/verify-human` trong trình duyệt hệ thống. Bộ đọc và điều hướng vẫn chạy bằng GPUI; không nhúng website vào app.
2. **Web + backend:** thêm luồng trả kết quả đăng nhập về app. Mã nguồn hiện tại không có luồng này. Dùng Android App Links / iOS Universal Links đã xác thực và mã dùng một lần, hết hạn nhanh, ràng buộc với yêu cầu của app bằng PKCE. Không đưa cookie hoặc token phiên vào URL callback. Giữ kiểm tra Turnstile, thời hạn và ràng buộc IP khi cấp quyền cho app.
3. **Mobile:** đổi mã lấy phiên riêng qua gateway, lưu thông tin phiên bằng cơ chế bảo mật của hệ điều hành, xóa phiên và dữ liệu đọc theo tài khoản khi đăng xuất hoặc mất quyền. Giữ nguyên kiểm tra quyền truy cập chương và URL ảnh đã ký.

Hợp đồng hiện tại: `POST /v1/auth/login` cấp cookie, `GET /v1/auth/session` kiểm tra tài khoản và có thể nhận cookie mới nếu gateway gia hạn phiên, `POST /v1/auth/logout` thu hồi phiên hiện tại và xóa cookie tài khoản. Public gateway trả `404` với `POST /v1/auth/refresh`; endpoint đó là nội bộ. Backend hiện chỉ duy trì một phiên hoạt động cho mỗi tài khoản.

## 4. Kiểm tra staging

1. Mở `/verify-human` trên đúng hostname, hoàn thành thử thách thật và kiểm tra trình duyệt nhận cookie xác minh. Không ghi lại giá trị cookie.
2. Đăng nhập rồi đăng xuất bằng tài khoản thử nghiệm; kiểm tra `/v1/auth/session` nhận đúng tài khoản, gia hạn khi đủ điều kiện và trả `data: null` khi đã đăng xuất.
3. Sau khi có luồng native, thử trên Android và iOS: hủy đăng nhập, không chấp nhận mã đã dùng, xử lý phiên bị thu hồi, và không mở chương khi gateway từ chối hoặc yêu cầu xác minh.

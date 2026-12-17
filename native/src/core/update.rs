use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use super::{CoreError, Result};

const MAX_UPDATE_BYTES: usize = 64 * 1024 * 1024;
const DEFAULT_RELEASE_API: &str = "https://api.github.com/repos/ysbushe/rime-config-tool/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub notes: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub sha256: Option<String>,
    pub asset_size: u64,
}

// ---------------------------------------------------------------------------
// Pure-Rust FIPS 180-4 SHA-256 (zero external dependencies)
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    len_bits: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            len_bits: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len_bits = self.len_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&self.len_bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

// ---------------------------------------------------------------------------
// Release JSON & Semver Parsing
// ---------------------------------------------------------------------------

fn to_w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn parse_semver(ver: &str) -> (u32, u32, u32) {
    let clean = ver.trim().trim_start_matches('v').split('-').next().unwrap_or("");
    let mut parts = clean.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn extract_sha256_digest(asset: &Value) -> Option<String> {
    let digest = asset.get("digest").and_then(Value::as_str)?;
    let (prefix, val) = digest.split_once(':')?;
    if prefix.eq_ignore_ascii_case("sha256") && val.len() == 64 {
        Some(val.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn parse_release_json(body: &str, current_version: &str) -> Result<UpdateCheckResult> {
    let val: Value = serde_json::from_str(body)?;
    let tag = val
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let html_url = val
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/ysbushe/rime-config-tool/releases")
        .to_string();
    let notes = val
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .lines()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ");

    if tag.is_empty() {
        return Err(CoreError::Invalid("GitHub Release 响应缺少 tag_name".into()));
    }

    let mut asset_name = None;
    let mut download_url = None;
    let mut sha256 = None;
    let mut asset_size = 0u64;

    if let Some(assets) = val.get("assets").and_then(Value::as_array) {
        for preferred in ["RimeConfig.exe", "RimeConfigNative.exe"] {
            if let Some(found) = assets.iter().find(|a| {
                a.get("name")
                    .and_then(Value::as_str)
                    .map(|n| n.eq_ignore_ascii_case(preferred))
                    .unwrap_or(false)
            }) {
                asset_name = found.get("name").and_then(Value::as_str).map(String::from);
                download_url = found
                    .get("browser_download_url")
                    .and_then(Value::as_str)
                    .map(String::from);
                sha256 = extract_sha256_digest(found);
                asset_size = found.get("size").and_then(Value::as_u64).unwrap_or(0);
                break;
            }
        }
    }

    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: latest_clean.clone(),
        has_update: is_newer_version(&latest_clean, current_version),
        release_url: html_url,
        notes,
        asset_name,
        download_url,
        sha256,
        asset_size,
    })
}

// ---------------------------------------------------------------------------
// WinHTTP Client
// ---------------------------------------------------------------------------

pub fn parse_http_url(url: &str) -> Result<(bool, String, u16, String)> {
    let (is_https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(CoreError::Invalid(format!("不支持的更新 URL 协议: {url}")));
    };

    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(CoreError::Invalid(format!("更新 URL 缺少主机名: {url}")));
    }

    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| CoreError::Invalid(format!("更新 URL 端口无效: {url}")))?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), if is_https { 443 } else { 80 })
    };

    Ok((is_https, host, port, path.to_string()))
}

fn winhttp_stream_get<F>(url: &str, accept_header: &str, mut on_chunk: F) -> Result<()>
where
    F: FnMut(&[u8]) -> Result<()>,
{
    let (is_https, host, port, path) = parse_http_url(url)?;
    let ua = to_w(&format!("RimeConfigNative/{}", env!("CARGO_PKG_VERSION")));
    let host_w = to_w(&host);
    let method_w = to_w("GET");
    let path_w = to_w(&path);
    let headers_w = to_w(accept_header);

    let session = unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err(CoreError::Invalid("WinHTTP 初始化失败".into()));
    }

    let res = (|| -> Result<()> {
        unsafe {
            let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 15_000, 30_000);
        }
        let connect = unsafe { WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0) };
        if connect.is_null() {
            return Err(CoreError::Invalid(format!("连接 {host} 失败")));
        }

        let flags = if is_https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = unsafe {
            WinHttpOpenRequest(
                connect,
                PCWSTR(method_w.as_ptr()),
                PCWSTR(path_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            )
        };
        if req.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(connect);
            }
            return Err(CoreError::Invalid("创建 HTTP 请求失败".into()));
        }

        let send_ok = unsafe {
            WinHttpSendRequest(
                req,
                Some(&headers_w[..headers_w.len() - 1]),
                None,
                0,
                0,
                0,
            )
        }
        .is_ok();
        let recv_ok =
            send_ok && unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) }.is_ok();
        if !recv_ok {
            unsafe {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(connect);
            }
            return Err(CoreError::Invalid("请求更新服务器失败（请检查网络）".into()));
        }

        let mut status_code: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let status_ok = unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status_code as *mut u32).cast()),
                &mut status_len,
                std::ptr::null_mut(),
            )
        }
        .is_ok();

        if status_ok && status_code != 200 {
            unsafe {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(connect);
            }
            let detail = match status_code {
                403 => "GitHub API 访问受限（HTTP 403），请稍后再试",
                404 => "未找到对应发布版本或文件（HTTP 404）",
                _ => "更新服务器返回异常状态码",
            };
            return Err(CoreError::Invalid(format!("{detail}（HTTP {status_code}）")));
        }

        loop {
            let mut avail = 0u32;
            if unsafe { WinHttpQueryDataAvailable(req, &mut avail) }.is_err() || avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read = 0u32;
            if unsafe { WinHttpReadData(req, chunk.as_mut_ptr().cast(), avail, &mut read) }.is_err()
                || read == 0
            {
                break;
            }
            on_chunk(&chunk[..read as usize])?;
        }

        unsafe {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(connect);
        }
        Ok(())
    })();

    unsafe {
        let _ = WinHttpCloseHandle(session);
    }
    res
}

pub fn check_github_latest(current_version: &str) -> Result<UpdateCheckResult> {
    let api_url = std::env::var("RIME_CONFIG_UPDATE_API_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_API.to_string());

    let mut body = Vec::new();
    winhttp_stream_get(&api_url, "Accept: application/vnd.github+json\r\n", |chunk| {
        if body.len() + chunk.len() > 512 * 1024 {
            return Err(CoreError::Invalid("GitHub Release 响应体过大".into()));
        }
        body.extend_from_slice(chunk);
        Ok(())
    })?;

    let body_str = String::from_utf8_lossy(&body);
    parse_release_json(&body_str, current_version)
}

// ---------------------------------------------------------------------------
// Download, Verify, Atomic Replace & Cleanup
// ---------------------------------------------------------------------------

pub fn download_and_verify_update(info: &UpdateCheckResult, dest_part: &Path) -> Result<()> {
    let url = info
        .download_url
        .as_deref()
        .ok_or_else(|| CoreError::Invalid("当前 Release 不包含单文件更新包".into()))?;

    if let Some(parent) = dest_part.parent() {
        fs::create_dir_all(parent)?;
    }

    let result = (|| -> Result<()> {
        let mut file = File::create(dest_part)?;
        let mut hasher = Sha256::new();
        let mut total = 0usize;
        let mut head = [0u8; 2];
        let mut head_len = 0usize;

        winhttp_stream_get(url, "Accept: application/octet-stream\r\n", |chunk| {
            total = total.saturating_add(chunk.len());
            if total > MAX_UPDATE_BYTES {
                return Err(CoreError::Invalid("更新包体积超出安全上限（64 MB）".into()));
            }
            if head_len < 2 {
                for &b in chunk {
                    if head_len < 2 {
                        head[head_len] = b;
                        head_len += 1;
                    } else {
                        break;
                    }
                }
            }
            file.write_all(chunk)?;
            hasher.update(chunk);
            Ok(())
        })?;
        file.flush()?;
        drop(file);

        if total < 4096 || head != *b"MZ" {
            return Err(CoreError::Invalid(
                "下载的更新文件不是有效的 Windows 可执行程序（PE 文件头校验失败）".into(),
            ));
        }
        if info.asset_size > 0 && (total as u64) != info.asset_size {
            return Err(CoreError::Invalid(format!(
                "更新文件大小不匹配：期望 {} 字节，实际 {} 字节",
                info.asset_size, total
            )));
        }
        if let Some(expected_sha) = info.sha256.as_deref() {
            let actual_sha = hasher.finalize_hex();
            if !actual_sha.eq_ignore_ascii_case(expected_sha) {
                return Err(CoreError::Invalid(
                    "更新文件 SHA-256 校验失败，已拦截并丢弃，未改动当前程序".into(),
                ));
            }
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(dest_part);
    }
    result
}

pub fn apply_self_update_atomic(staged_part: &Path, target_exe: &Path) -> Result<PathBuf> {
    if !staged_part.is_file() {
        return Err(CoreError::Invalid("未找到已下载的更新暂存文件".into()));
    }
    let backup_old = target_exe.with_extension("exe.old");
    if backup_old.exists() {
        let _ = fs::remove_file(&backup_old);
    }

    if target_exe.exists() {
        fs::rename(target_exe, &backup_old)?;
    }

    if let Err(err) = fs::rename(staged_part, target_exe) {
        if backup_old.is_file() && !target_exe.exists() {
            let _ = fs::rename(&backup_old, target_exe);
        }
        return Err(CoreError::Io(err));
    }
    Ok(target_exe.to_path_buf())
}

pub fn rollback_self_update(target_exe: &Path) {
    let backup_old = target_exe.with_extension("exe.old");
    if backup_old.is_file() {
        if target_exe.exists() {
            let _ = fs::remove_file(target_exe);
        }
        let _ = fs::rename(&backup_old, target_exe);
    }
}

pub fn cleanup_old_executable_on_startup(retry_wait: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let old_path = exe.with_extension("exe.old");
    let part_path = exe.with_extension("update.part");
    let _ = fs::remove_file(&part_path);

    if !old_path.exists() {
        return true;
    }

    let attempts = if retry_wait { 25 } else { 1 };
    for idx in 0..attempts {
        match fs::remove_file(&old_path) {
            Ok(()) => return true,
            Err(_) if idx + 1 < attempts => thread::sleep(Duration::from_millis(100)),
            Err(_) => return false,
        }
    }
    !old_path.exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("rime_upd_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_and_release_json_parsing_work() {
        assert!(is_newer_version("2.1.0", "2.0.0"));
        assert!(is_newer_version("v2.1.1", "2.1.0"));
        assert!(!is_newer_version("2.1.0", "2.1.0"));

        let sample = r#"{
            "tag_name":"v2.2.0",
            "html_url":"https://github.com/ysbushe/rime-config-tool/releases/tag/v2.2.0",
            "body":"Fast native build",
            "assets":[
                {"name":"RimeConfig-portable.zip","browser_download_url":"https://example.com/p.zip","size":100},
                {"name":"RimeConfig.exe","browser_download_url":"https://example.com/RimeConfig.exe","size":2048000,"digest":"sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}
            ]
        }"#;
        let parsed = parse_release_json(sample, "2.1.0").unwrap();
        assert!(parsed.has_update);
        assert_eq!(parsed.latest_version, "2.2.0");
        assert_eq!(parsed.asset_name.as_deref(), Some("RimeConfig.exe"));
        assert_eq!(
            parsed.download_url.as_deref(),
            Some("https://example.com/RimeConfig.exe")
        );
        assert_eq!(
            parsed.sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(parsed.asset_size, 2048000);
    }

    #[test]
    fn url_parser_supports_http_and_https() {
        assert_eq!(
            parse_http_url("https://api.github.com/repos/a/b").unwrap(),
            (true, "api.github.com".into(), 443, "/repos/a/b".into())
        );
        assert_eq!(
            parse_http_url("http://127.0.0.1:18080/releases/latest").unwrap(),
            (false, "127.0.0.1".into(), 18080, "/releases/latest".into())
        );
    }

    #[test]
    fn atomic_self_update_replaces_and_rolls_back() {
        let dir = temp_dir("atomic");
        let target = dir.join("RimeConfig.exe");
        let staged = dir.join("RimeConfig.update.part");
        fs::write(&target, b"OLD_BINARY").unwrap();
        fs::write(&staged, b"NEW_BINARY").unwrap();

        apply_self_update_atomic(&staged, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"NEW_BINARY");
        assert_eq!(fs::read(dir.join("RimeConfig.exe.old")).unwrap(), b"OLD_BINARY");
        assert!(!staged.exists());

        rollback_self_update(&target);
        assert_eq!(fs::read(&target).unwrap(), b"OLD_BINARY");
        assert!(!dir.join("RimeConfig.exe.old").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

use super::{detect, error};
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, atomic, WorkBuddyDomain};
use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const SUITE_AES_256_GCM: u32 = 1;
const NONCE_LEN: usize = 12;
const AUTH_TAG_LEN: usize = 16;
const KEY_CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_ENVELOPE_BYTES: usize = 64 * 1024 * 1024;

/// WorkBuddy 官方对称加密工作密钥（仅驻留内存，严禁派生 Debug 或落盘）。
#[derive(Clone)]
pub(crate) struct OfficialKeyMaterial {
    key: [u8; 32],
    pub(crate) key_id: String,
    pub(crate) electron_path: String,
}

impl Drop for OfficialKeyMaterial {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

struct CachedKeyEntry {
    result: Result<OfficialKeyMaterial, String>,
    fetched_at: Instant,
}

static KEY_CACHE: OnceLock<Mutex<HashMap<String, CachedKeyEntry>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, CachedKeyEntry>> {
    KEY_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FieldEncryptionPlan {
    pub(crate) whole_file: bool,
    pub(crate) account_fields: HashSet<String>,
    pub(crate) auth_fields: HashSet<String>,
}

impl FieldEncryptionPlan {
    pub(crate) fn default_for_wb_encrypted() -> Self {
        let mut auth_fields = HashSet::new();
        auth_fields.insert("accessToken".to_string());
        auth_fields.insert("refreshToken".to_string());
        let mut account_fields = HashSet::new();
        account_fields.insert("nickname".to_string());
        Self {
            whole_file: false,
            account_fields,
            auth_fields,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Framing {
    File,
    Field,
}

impl Framing {
    fn magic(self) -> &'static [u8] {
        match self {
            Self::File => b"WBEF1",
            Self::Field => b"WBEV1",
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::File => 1,
            Self::Field => 2,
        }
    }
}

fn push_lp(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
}

/// 严格按 WorkBuddy 官方 `buildAuthenticatedContextAad`（sym-v1）生成 AES-GCM AAD。
pub(crate) fn build_sym_v1_aad(key_id: &str, suite: u32, framing: Framing) -> Result<Vec<u8>, ManagerError> {
    if key_id.len() != 16 || !key_id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("官方加密 keyId 格式无效：{key_id}"),
        ));
    }
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(b"WB-AAD\0");
    out.push(1);
    push_lp(&mut out, framing.magic());
    push_lp(&mut out, b"sym-v1");
    out.extend_from_slice(&suite.to_be_bytes());
    push_lp(&mut out, key_id.as_bytes());
    out.push(framing.code());
    out.push(0); // optional sequence = absent
    out.push(0); // optional final = absent
    Ok(out)
}

/// 按官方规则派生 AES-256-GCM 工作密钥与 16 位十六进制 keyId。
/// 官方规则：`key = SHA256(atRestSecretKeyBase64Text)`，`keyId = hex(SHA256(key))[0..16]`。
pub(crate) fn derive_key_material(at_rest_b64: &str, electron_path: String) -> Result<OfficialKeyMaterial, ManagerError> {
    let trimmed = at_rest_b64.trim();
    let decoded = STANDARD.decode(trimmed).map_err(|_| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "官方 atRestSecretKey 不是合法 Base64",
        )
    })?;
    if STANDARD.encode(&decoded) != trimmed || decoded.len() != 32 {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "官方 atRestSecretKey 不是规范的 32 字节 Base64",
        ));
    }
    if decoded.iter().all(|&b| b == 0) {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "官方 atRestSecretKey 为无效全零哨兵值",
        ));
    }
    let key_digest = Sha256::digest(trimmed.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&key_digest);
    let key_id_digest = Sha256::digest(&key);
    let key_id = atomic::hex_lower(&key_id_digest)[..16].to_string();
    Ok(OfficialKeyMaterial {
        key,
        key_id,
        electron_path,
    })
}

pub(crate) fn is_standard_wb_wrapper(value: &Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    obj.len() == 2
        && obj.get("$wbEncrypted").and_then(Value::as_u64) == Some(1)
        && obj.get("envelope").and_then(Value::as_str).is_some()
}

pub(crate) fn is_asymmetric_wb_wrapper(value: &Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    obj.len() == 3
        && obj.get("$wbEncrypted").and_then(Value::as_u64) == Some(1)
        && obj.get("scheme").and_then(Value::as_str) == Some("asym-v1")
        && obj.get("envelope").and_then(Value::as_str).is_some()
}

#[derive(Debug)]
struct ParsedEnvelope {
    suite: u32,
    key_id: String,
    nonce: [u8; NONCE_LEN],
    auth_tag: [u8; AUTH_TAG_LEN],
    ciphertext: Vec<u8>,
}

fn parse_envelope(wrapper: &Value) -> Result<ParsedEnvelope, ManagerError> {
    if is_asymmetric_wb_wrapper(wrapper) {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "检测到 asym-v1 非对称加密字段，当前仅支持 sym-v1 标准官方加密格式",
        ));
    }
    if !is_standard_wb_wrapper(wrapper) {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "不支持的 $wbEncrypted wrapper 结构",
        ));
    }
    let env_b64 = wrapper
        .get("envelope")
        .and_then(Value::as_str)
        .unwrap_or("");
    let env_bytes = STANDARD.decode(env_b64).map_err(|_| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "envelope 不是合法 Base64",
        )
    })?;
    if STANDARD.encode(&env_bytes) != env_b64 || env_bytes.len() > MAX_ENVELOPE_BYTES {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "envelope 不是规范 Base64 或超出大小限制",
        ));
    }
    let env_json: Value = serde_json::from_slice(&env_bytes).map_err(|e| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("解析 envelope JSON 失败：{e}"),
        )
    })?;
    let suite = env_json
        .get("suite")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                "envelope 缺少 suite 字段",
            )
        })? as u32;
    if suite != SUITE_AES_256_GCM {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("不支持的官方加密套件 suite={suite}"),
        ));
    }
    let key_id = env_json
        .get("keyId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if key_id.len() != 16 || !key_id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("envelope keyId 无效：{key_id}"),
        ));
    }
    let decode_b64_exact = |name: &str| -> Result<Vec<u8>, ManagerError> {
        let s = env_json.get(name).and_then(Value::as_str).ok_or_else(|| {
            error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                format!("envelope 缺少 {name} 字段"),
            )
        })?;
        let raw = STANDARD.decode(s).map_err(|_| {
            error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                format!("envelope {name} 不是合法 Base64"),
            )
        })?;
        if STANDARD.encode(&raw) != s {
            return Err(error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                format!("envelope {name} 不是规范 Base64"),
            ));
        }
        Ok(raw)
    };
    let nonce_vec = decode_b64_exact("nonce")?;
    if nonce_vec.len() != NONCE_LEN {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("envelope nonce 长度应为 12，实际为 {}", nonce_vec.len()),
        ));
    }
    let tag_vec = decode_b64_exact("authTag")?;
    if tag_vec.len() != AUTH_TAG_LEN {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("envelope authTag 长度应为 16，实际为 {}", tag_vec.len()),
        ));
    }
    let ciphertext = decode_b64_exact("ciphertext")?;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&nonce_vec);
    let mut auth_tag = [0u8; AUTH_TAG_LEN];
    auth_tag.copy_from_slice(&tag_vec);
    Ok(ParsedEnvelope {
        suite,
        key_id,
        nonce,
        auth_tag,
        ciphertext,
    })
}

/// 从任意已解析 JSON 文档中探测第一个 `$wbEncrypted` envelope 的 `keyId`。
pub(crate) fn extract_first_key_id(value: &Value) -> Option<String> {
    if is_standard_wb_wrapper(value) {
        return parse_envelope(value).ok().map(|e| e.key_id);
    }
    match value {
        Value::Object(map) => {
            for v in map.values() {
                if let Some(id) = extract_first_key_id(v) {
                    return Some(id);
                }
            }
            None
        }
        Value::Array(arr) => {
            for v in arr {
                if let Some(id) = extract_first_key_id(v) {
                    return Some(id);
                }
            }
            None
        }
        _ => None,
    }
}

pub(crate) fn decrypt_wrapper_bytes(
    key_mat: &OfficialKeyMaterial,
    wrapper: &Value,
    framing: Framing,
) -> Result<Vec<u8>, ManagerError> {
    let env = parse_envelope(wrapper)?;
    if env.key_id != key_mat.key_id {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!(
                "官方密钥 keyId 不匹配（文件：{}，当前客户端：{}）",
                env.key_id, key_mat.key_id
            ),
        ));
    }
    let aad = build_sym_v1_aad(&env.key_id, env.suite, framing)?;
    let cipher = Aes256Gcm::new_from_slice(&key_mat.key).map_err(|e| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("初始化官方 AES-256-GCM 失败：{e}"),
        )
    })?;
    let mut combined = Vec::with_capacity(env.ciphertext.len() + AUTH_TAG_LEN);
    combined.extend_from_slice(&env.ciphertext);
    combined.extend_from_slice(&env.auth_tag);
    cipher
        .decrypt(
            Nonce::from_slice(&env.nonce),
            Payload {
                msg: &combined,
                aad: &aad,
            },
        )
        .map_err(|_| {
            error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                "官方密文解密或认证标签校验失败",
            )
        })
}

pub(crate) fn decrypt_wrapper_string(
    key_mat: &OfficialKeyMaterial,
    wrapper: &Value,
    framing: Framing,
) -> Result<String, ManagerError> {
    let pt = decrypt_wrapper_bytes(key_mat, wrapper, framing)?;
    String::from_utf8(pt).map_err(|_| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "官方密文解密结果不是有效 UTF-8",
        )
    })
}

pub(crate) fn encrypt_wrapper_bytes(
    key_mat: &OfficialKeyMaterial,
    plaintext: &[u8],
    framing: Framing,
) -> Result<Value, ManagerError> {
    let mut nonce_bytes = [0u8; NONCE_LEN];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|e| ManagerError::System(format!("生成随机 nonce 失败：{e}")))?;
    let aad = build_sym_v1_aad(&key_mat.key_id, SUITE_AES_256_GCM, framing)?;
    let cipher = Aes256Gcm::new_from_slice(&key_mat.key)
        .map_err(|e| ManagerError::System(format!("初始化官方 AES-256-GCM 失败：{e}")))?;
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| ManagerError::System("官方 AES-256-GCM 加密失败".into()))?;
    if sealed.len() < AUTH_TAG_LEN {
        return Err(ManagerError::System("官方加密输出长度异常".into()));
    }
    let split = sealed.len() - AUTH_TAG_LEN;
    let ciphertext = &sealed[..split];
    let auth_tag = &sealed[split..];
    let env_json = json!({
        "suite": SUITE_AES_256_GCM,
        "keyId": key_mat.key_id,
        "nonce": STANDARD.encode(nonce_bytes),
        "authTag": STANDARD.encode(auth_tag),
        "ciphertext": STANDARD.encode(ciphertext),
    });
    let env_bytes = serde_json::to_vec(&env_json)?;
    if env_bytes.len() > MAX_ENVELOPE_BYTES {
        return Err(ManagerError::System("官方加密 envelope 超出大小限制".into()));
    }
    Ok(json!({
        "$wbEncrypted": 1,
        "envelope": STANDARD.encode(env_bytes),
    }))
}

pub(crate) fn encrypt_wrapper_string(
    key_mat: &OfficialKeyMaterial,
    plaintext: &str,
    framing: Framing,
) -> Result<Value, ManagerError> {
    encrypt_wrapper_bytes(key_mat, plaintext.as_bytes(), framing)
}

/// 解密官方 auth 文件 JSON（同时兼容顶层整文件加密与字段级 `$wbEncrypted` 加密）。
/// 返回 `(明文 session JSON, 字段加密方案)`，用于修改后按完全一致的官方结构重新加密。
pub(crate) fn decrypt_auth_document(
    key_mat: &OfficialKeyMaterial,
    doc: &Value,
) -> Result<(Value, FieldEncryptionPlan), ManagerError> {
    if is_standard_wb_wrapper(doc) || is_asymmetric_wb_wrapper(doc) {
        let pt = decrypt_wrapper_string(key_mat, doc, Framing::File)?;
        let parsed: Value = serde_json::from_str(&pt).map_err(|e| {
            error::coded(
                error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                format!("整文件解密后不是有效 JSON：{e}"),
            )
        })?;
        return Ok((
            parsed,
            FieldEncryptionPlan {
                whole_file: true,
                ..Default::default()
            },
        ));
    }

    let mut plan = FieldEncryptionPlan::default();
    let mut out = doc.clone();
    if let Some(root) = out.as_object_mut() {
        if let Some(auth) = root.get_mut("auth").and_then(Value::as_object_mut) {
            decrypt_object_fields(key_mat, auth, Some(&mut plan.auth_fields))?;
        }
        if let Some(account) = root.get_mut("account").and_then(Value::as_object_mut) {
            decrypt_object_fields(key_mat, account, Some(&mut plan.account_fields))?;
        }
        for key in ["accounts", "allAccounts"] {
            if let Some(arr) = root.get_mut(key).and_then(Value::as_array_mut) {
                for item in arr {
                    if let Some(obj) = item.as_object_mut() {
                        decrypt_object_fields(key_mat, obj, Some(&mut plan.account_fields))?;
                    }
                }
            }
        }
    }
    // 至少确保敏感 Token 字段在回写时一定会被重新加密。
    plan.auth_fields.insert("accessToken".into());
    plan.auth_fields.insert("refreshToken".into());
    Ok((out, plan))
}

fn decrypt_object_fields(
    key_mat: &OfficialKeyMaterial,
    map: &mut Map<String, Value>,
    mut record: Option<&mut HashSet<String>>,
) -> Result<(), ManagerError> {
    let keys: Vec<String> = map.keys().cloned().collect();
    for k in keys {
        let needs_dec = map
            .get(&k)
            .is_some_and(|v| is_standard_wb_wrapper(v) || is_asymmetric_wb_wrapper(v));
        if needs_dec {
            let wrapper = map.get(&k).unwrap().clone();
            let plain = decrypt_wrapper_string(key_mat, &wrapper, Framing::Field)?;
            map.insert(k.clone(), Value::String(plain));
            if let Some(set) = record.as_deref_mut() {
                set.insert(k);
            }
        }
    }
    Ok(())
}

/// 按原文档的加密方案将明文 session 重新加密为 WorkBuddy 官方 `$wbEncrypted` 格式。
pub(crate) fn encrypt_auth_document(
    key_mat: &OfficialKeyMaterial,
    plain_session: &Value,
    plan: &FieldEncryptionPlan,
) -> Result<Value, ManagerError> {
    if plan.whole_file {
        let bytes = serde_json::to_vec(plain_session)?;
        return encrypt_wrapper_bytes(key_mat, &bytes, Framing::File);
    }

    let mut out = plain_session.clone();
    if let Some(root) = out.as_object_mut() {
        if let Some(auth) = root.get_mut("auth").and_then(Value::as_object_mut) {
            for field in &plan.auth_fields {
                if let Some(plain) = auth.get(field).and_then(Value::as_str).map(str::to_string) {
                    let wrapped = encrypt_wrapper_string(key_mat, &plain, Framing::Field)?;
                    auth.insert(field.clone(), wrapped);
                }
            }
        }
        if let Some(account) = root.get_mut("account").and_then(Value::as_object_mut) {
            encrypt_selected_fields(key_mat, account, &plan.account_fields)?;
        }
        for key in ["accounts", "allAccounts"] {
            if let Some(arr) = root.get_mut(key).and_then(Value::as_array_mut) {
                for item in arr {
                    if let Some(obj) = item.as_object_mut() {
                        encrypt_selected_fields(key_mat, obj, &plan.account_fields)?;
                    }
                }
            }
        }
    }
    Ok(out)
}

fn encrypt_selected_fields(
    key_mat: &OfficialKeyMaterial,
    map: &mut Map<String, Value>,
    fields: &HashSet<String>,
) -> Result<(), ManagerError> {
    for field in fields {
        if let Some(plain) = map.get(field).and_then(Value::as_str).map(str::to_string) {
            if !plain.is_empty() {
                let wrapped = encrypt_wrapper_string(key_mat, &plain, Framing::Field)?;
                map.insert(field.clone(), wrapped);
            }
        }
    }
    Ok(())
}

/// 定位用于读取官方 `electron_browser_workbuddy_storage` linked binding 的 Electron 可执行文件。
/// Windows 上必须是 `versions/<ver>/WorkBuddy-app.exe`（或 `WorkBuddyAI-app.exe`），绝不能用 `node.exe`。
fn resolve_official_electron_exe(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
) -> Result<std::path::PathBuf, ManagerError> {
    let cfg = workbuddy_store::read_config(paths);
    let custom_client = match domain {
        WorkBuddyDomain::Domestic => &cfg.domestic_client_path,
        WorkBuddyDomain::International => &cfg.ai_client_path,
    };
    let client_path = detect::find_client_executable(domain, custom_client).ok_or_else(|| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!(
                "未找到 {} 官方客户端安装路径，无法获取官方加密密钥",
                match domain {
                    WorkBuddyDomain::Domestic => "WorkBuddy 国内版",
                    WorkBuddyDomain::International => "WorkBuddy AI 国际版",
                }
            ),
        )
    })?;
    let (runtime_opt, kind, _) = detect::resolve_acp_runtime_and_cli(domain, Some(&client_path), None);
    if kind != "electron" {
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "未能解析到 WorkBuddy 官方 Electron 可执行文件（不能使用 node.exe）",
        ));
    }
    runtime_opt.ok_or_else(|| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "未能解析到 WorkBuddy 官方 Electron 可执行文件",
        )
    })
}

/// 从官方 Electron `electron_browser_workbuddy_storage` linked binding 读取 `atRestSecretKey`（内存缓存 5 分钟，绝不落盘）。
pub(crate) fn get_official_key(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
) -> Result<OfficialKeyMaterial, ManagerError> {
    let cache_key = domain.as_str().to_string();
    {
        let guard = cache().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = guard.get(&cache_key) {
            if entry.fetched_at.elapsed() < KEY_CACHE_TTL {
                return entry
                    .result
                    .clone()
                    .map_err(|msg| error::coded(error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED, msg));
            }
        }
    }

    let fetched = fetch_official_key_uncached(paths, domain);
    let cached_val = match &fetched {
        Ok(k) => Ok(k.clone()),
        Err(e) => Err(e.to_string()),
    };
    {
        let mut guard = cache().lock().unwrap_or_else(|p| p.into_inner());
        guard.insert(
            cache_key,
            CachedKeyEntry {
                result: cached_val,
                fetched_at: Instant::now(),
            },
        );
    }
    fetched
}

fn fetch_official_key_uncached(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
) -> Result<OfficialKeyMaterial, ManagerError> {
    let electron_exe = resolve_official_electron_exe(paths, domain)?;
    let script = r#"
try {
  const b = process._linkedBinding('electron_browser_workbuddy_storage');
  if (!b || typeof b.loggerGet !== 'function') {
    process.stderr.write('binding missing loggerGet');
    process.exit(2);
  }
  const raw = b.loggerGet();
  const parsed = JSON.parse(raw);
  if (!parsed || parsed.version !== 1 || typeof parsed.atRestSecretKey !== 'string') {
    process.stderr.write('invalid key payload');
    process.exit(3);
  }
  process.stdout.write(parsed.atRestSecretKey);
} catch (e) {
  process.stderr.write(String(e && e.message ? e.message : e));
  process.exit(4);
}
"#;

    let mut cmd = Command::new(&electron_exe);
    cmd.args(["-e", script]).env_clear();
    for var in ["PATH", "SystemRoot", "SYSTEMROOT", "WINDIR", "COMSPEC", "PATHEXT", "TEMP", "TMP"] {
        if let Some(val) = std::env::var_os(var) {
            cmd.env(var, val);
        }
    }
    cmd.env("ELECTRON_RUN_AS_NODE", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().map_err(|e| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            format!("启动官方 Electron 获取密钥失败：{e}"),
        )
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            if stderr.is_empty() {
                "官方 electron_browser_workbuddy_storage 不可用".to_string()
            } else {
                format!("官方密钥绑定不可用：{stderr}")
            },
        ));
    }
    let mut b64 = String::from_utf8(output.stdout).map_err(|_| {
        error::coded(
            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
            "官方密钥输出不是有效 UTF-8",
        )
    })?;
    let res = derive_key_material(&b64, electron_exe.to_string_lossy().to_string());
    // 立即清理内存中临时 Base64 字符串。
    unsafe {
        for byte in b64.as_bytes_mut() {
            *byte = 0;
        }
    }
    res
}

/// 快速检查官方加密密钥与指定 `keyId` 是否兼容（供 UI 状态投影使用）。
pub(crate) fn check_official_crypto_status(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    expected_key_id: Option<&str>,
) -> (bool, String) {
    match get_official_key(paths, domain) {
        Ok(key_mat) => {
            if let Some(exp) = expected_key_id.map(str::trim).filter(|s| !s.is_empty()) {
                if exp != key_mat.key_id {
                    return (
                        false,
                        format!(
                            "官方密钥 keyId 不匹配（文件：{exp}，当前客户端：{}）",
                            key_mat.key_id
                        ),
                    );
                }
            }
            (true, String::new())
        }
        Err(err) => (false, err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key() -> OfficialKeyMaterial {
        let b64 = STANDARD.encode([7u8; 32]);
        derive_key_material(&b64, "stub".into()).unwrap()
    }

    #[test]
    fn key_derivation_validates_format_and_sentinel() {
        let k = test_key();
        assert_eq!(k.key_id.len(), 16);
        assert!(k.key_id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));

        let zero = STANDARD.encode([0u8; 32]);
        assert!(derive_key_material(&zero, "stub".into()).is_err());
        assert!(derive_key_material("not-base64!!!", "stub".into()).is_err());
        assert!(derive_key_material(&STANDARD.encode([1u8; 16]), "stub".into()).is_err());
    }

    #[test]
    fn field_and_file_wrappers_roundtrip_with_unique_nonces() {
        let k = test_key();
        let w1 = encrypt_wrapper_string(&k, "secret-token-abc", Framing::Field).unwrap();
        let w2 = encrypt_wrapper_string(&k, "secret-token-abc", Framing::Field).unwrap();
        assert_eq!(w1["$wbEncrypted"], 1);
        assert_ne!(w1["envelope"], w2["envelope"]);
        assert_eq!(decrypt_wrapper_string(&k, &w1, Framing::Field).unwrap(), "secret-token-abc");
        assert_eq!(decrypt_wrapper_string(&k, &w2, Framing::Field).unwrap(), "secret-token-abc");
        // framing 错配必须校验失败
        assert!(decrypt_wrapper_string(&k, &w1, Framing::File).is_err());

        let wf = encrypt_wrapper_string(&k, r#"{"ok":true}"#, Framing::File).unwrap();
        assert_eq!(decrypt_wrapper_string(&k, &wf, Framing::File).unwrap(), r#"{"ok":true}"#);
    }

    #[test]
    fn decrypt_and_encrypt_document_preserves_encrypted_schema() {
        let k = test_key();
        let plain = json!({
            "auth": {
                "accessToken": "old-at",
                "refreshToken": "old-rt",
                "domain": "www.workbuddy.cn"
            },
            "account": {
                "uid": "u1",
                "nickname": "OldNick",
                "phoneNumber": "13800000000",
                "lastLogin": true
            },
            "accounts": [
                { "uid": "u1", "nickname": "OldNick", "lastLogin": true }
            ],
            "allAccounts": [
                { "uid": "u1", "nickname": "OldNick", "lastLogin": true }
            ]
        });
        let mut plan = FieldEncryptionPlan::default_for_wb_encrypted();
        plan.account_fields.insert("phoneNumber".into());
        let sealed = encrypt_auth_document(&k, &plain, &plan).unwrap();
        assert!(is_standard_wb_wrapper(&sealed["auth"]["accessToken"]));
        assert!(is_standard_wb_wrapper(&sealed["account"]["nickname"]));
        assert!(is_standard_wb_wrapper(&sealed["account"]["phoneNumber"]));
        assert_eq!(extract_first_key_id(&sealed).as_deref(), Some(k.key_id.as_str()));

        let (dec, recovered_plan) = decrypt_auth_document(&k, &sealed).unwrap();
        assert_eq!(dec, plain);
        assert!(recovered_plan.account_fields.contains("nickname"));
        assert!(recovered_plan.account_fields.contains("phoneNumber"));
        assert!(recovered_plan.auth_fields.contains("accessToken"));

        // 篡改密文或换错密钥必须失败
        let wrong_key = derive_key_material(&STANDARD.encode([9u8; 32]), "stub".into()).unwrap();
        assert!(decrypt_auth_document(&wrong_key, &sealed).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn live_workbuddy_electron_binding_decrypts_and_reencrypts_safely() {
        let paths = crate::core::paths::resolve_app_paths(Path::new(r"D:\ai-manager-data"));
        for domain in [WorkBuddyDomain::Domestic, WorkBuddyDomain::International] {
            let cands = detect::auth_file_candidates(domain);
            let Some(active) = detect::resolve_active_auth_candidate(&cands) else {
                continue;
            };
            if !active.exists || active.format_hint != "encrypted-json" {
                continue;
            }
            let raw = std::fs::read_to_string(&active.path).unwrap();
            let doc: Value = serde_json::from_str(raw.trim()).unwrap();
            let key_mat = get_official_key(&paths, domain).expect("official key should load");
            let (plain, plan) = decrypt_auth_document(&key_mat, &doc).expect("should decrypt live file");
            let at = plain.pointer("/auth/accessToken").and_then(Value::as_str).unwrap_or("");
            assert!(!at.is_empty(), "decrypted accessToken must be non-empty");
            // 仅在内存中验证重新加密后再解密一致，绝不修改用户真实文件。
            let resealed = encrypt_auth_document(&key_mat, &plain, &plan).expect("should re-encrypt");
            let (redec, _) = decrypt_auth_document(&key_mat, &resealed).expect("should re-decrypt");
            assert_eq!(redec.pointer("/auth/accessToken").and_then(Value::as_str), Some(at));
        }
    }
}

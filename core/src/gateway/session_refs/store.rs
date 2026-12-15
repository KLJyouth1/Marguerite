//! 会话引用包的内容寻址存储、修订/重放防护、产物字节库与分离审计。
//!
//! 目录全部由服务端从哈希和受控 ID 生成；客户端文件名/relativePath 不参与包存储路径。
//! 进程内互斥锁保护同一 store 的 current 指针与索引；RPC 为本地回环单网关。

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::model::{
    authorize_at, initial_raw_sha256, now_rfc3339, seal, verify_integrity, Artifact, Package,
    RefError, RefResult, Selection, Variant, MAX_ARTIFACT_BYTES,
};

const MAX_PACKAGES_LIST: usize = 100;
const MAX_PACKAGES_PER_OWNER: usize = 1_000;
const MAX_REVISIONS_PER_PACKAGE: u64 = 100;
const MATERIALIZED_DIR: &str = ".marguerite/session-ref-artifacts";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pointer {
    revision: u64,
    raw_sha256: String,
    redacted_sha256: Option<String>,
    updated_at: String,
    grant_id: String,
}

impl Pointer {
    fn hash_for(&self, variant: Variant) -> Option<&str> {
        match variant {
            Variant::Raw => Some(&self.raw_sha256),
            Variant::Redacted => self.redacted_sha256.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Index {
    owners: BTreeMap<String, String>,
    #[serde(default)]
    imports: BTreeMap<String, String>,
}

pub struct Store {
    root: PathBuf,
    inner: Mutex<Index>,
}

#[derive(Clone, Copy)]
struct AuditEvent<'a> {
    variant: Variant,
    actor: &'a str,
    action: &'a str,
    package_id: &'a str,
    session_key: &'a str,
    revision: u64,
    hash: &'a str,
    outcome: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct UseRequest<'a> {
    pub actor: &'a str,
    pub package_id: &'a str,
    pub variant: Variant,
    pub expected_revision: u64,
    pub expected_hash: &'a str,
    pub grant_id: &'a str,
    pub session_key: &'a str,
    pub workspace_id: &'a str,
    pub now_ms: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct MaterializeRequest<'a> {
    pub use_ref: UseRequest<'a>,
    pub workspace_root: &'a Path,
    pub artifact_ids: Option<&'a [String]>,
}

static PACKAGE_LOCKS: OnceLock<[Mutex<()>; 32]> = OnceLock::new();

fn package_lock(_root: &Path, package_id: &str) -> &'static Mutex<()> {
    // FNV-1a 只用于选择锁分段，不是安全哈希；32 个固定锁避免锁表随包数无界增长。
    let mut hash = 0xcbf29ce484222325u64;
    for byte in package_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let locks = PACKAGE_LOCKS.get_or_init(|| std::array::from_fn(|_| Mutex::new(())));
    &locks[(hash as usize) % locks.len()]
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> RefResult<Self> {
        let root = root.into();
        std::fs::create_dir_all(root.join("owners"))
            .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("创建包目录失败：{e}")))?;
        std::fs::create_dir_all(root.join("blobs"))
            .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("创建产物库失败：{e}")))?;
        let index_path = root.join("index.json");
        let index = if index_path.is_file() {
            let raw = std::fs::read_to_string(&index_path).map_err(|e| {
                RefError::new("SESSION_REF_STORE_IO", format!("读取包索引失败：{e}"))
            })?;
            serde_json::from_str::<Index>(&raw).map_err(|e| {
                RefError::new("SESSION_REF_INDEX_CORRUPT", format!("包索引损坏：{e}"))
            })?
        } else {
            Index::default()
        };
        Ok(Self {
            root,
            inner: Mutex::new(index),
        })
    }

    fn lock(&self) -> RefResult<MutexGuard<'_, Index>> {
        self.inner.lock().map_err(|_| {
            RefError::new(
                "SESSION_REF_STORE_LOCK",
                "会话引用存储锁已中毒，拒绝继续读写",
            )
        })
    }

    fn owner_key(owner: &str) -> String {
        let digest = Sha256::digest(owner.as_bytes());
        digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
    }

    fn package_dir(&self, owner: &str, package_id: &str) -> PathBuf {
        self.root
            .join("owners")
            .join(Self::owner_key(owner))
            .join(package_id)
    }

    fn revision_path(dir: &Path, _revision: u64, variant: Variant, hash: &str) -> PathBuf {
        dir.join(format!("{}-{hash}.json", variant.as_str()))
    }

    fn pointer_path(dir: &Path) -> PathBuf {
        dir.join("current.json")
    }

    fn read_pointer(&self, owner: &str, package_id: &str) -> RefResult<(PathBuf, Pointer)> {
        let dir = self.package_dir(owner, package_id);
        let path = Self::pointer_path(&dir);
        let raw = std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RefError::new("SESSION_REF_NOT_FOUND", "会话引用包不存在")
            } else {
                RefError::new("SESSION_REF_STORE_IO", format!("读取当前修订失败：{e}"))
            }
        })?;
        let pointer: Pointer = serde_json::from_str(&raw).map_err(|e| {
            RefError::new(
                "SESSION_REF_POINTER_CORRUPT",
                format!("当前修订指针损坏：{e}"),
            )
        })?;
        let valid_hash =
            |hash: &str| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        if pointer.revision == 0
            || !valid_hash(&pointer.raw_sha256)
            || pointer
                .redacted_sha256
                .as_deref()
                .is_some_and(|hash| !valid_hash(hash))
        {
            return Err(RefError::new(
                "SESSION_REF_POINTER_CORRUPT",
                "当前修订指针字段非法",
            ));
        }
        Ok((dir, pointer))
    }

    fn load_revision(&self, dir: &Path, pointer: &Pointer, variant: Variant) -> RefResult<Package> {
        let expected = pointer.hash_for(variant).ok_or_else(|| {
            RefError::new(
                "SESSION_REF_VARIANT_NOT_FOUND",
                format!("当前修订没有 {} 包", variant.as_str()),
            )
        })?;
        let path = Self::revision_path(dir, pointer.revision, variant, expected);
        let bytes = std::fs::read(&path)
            .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("读取包内容失败：{e}")))?;
        if bytes.len() > super::model::MAX_PACKAGE_BYTES {
            return Err(RefError::new(
                "SESSION_REF_PACKAGE_TOO_LARGE",
                "磁盘包超过上限，拒绝反序列化",
            ));
        }
        let value = serde_json::from_slice::<Value>(&bytes).map_err(|e| {
            RefError::new("SESSION_REF_PACKAGE_CORRUPT", format!("包 JSON 损坏：{e}"))
        })?;
        let package = Package::from_value(value)?;
        if package.revision != pointer.revision
            || package.variant != variant
            || package.package_sha256 != expected
        {
            return Err(RefError::new(
                "SESSION_REF_HASH_MISMATCH",
                "当前指针与包修订/变体/摘要不一致",
            ));
        }
        verify_integrity(&package)?;
        Ok(package)
    }

    fn locate(&self, package_id: &str) -> RefResult<(String, PathBuf, Pointer)> {
        if !valid_package_id(package_id) {
            return Err(RefError::invalid("packageId", "非法 packageId"));
        }
        let index = self.lock()?;
        let owner = index
            .owners
            .get(package_id)
            .cloned()
            .ok_or_else(|| RefError::new("SESSION_REF_NOT_FOUND", "会话引用包不存在"))?;
        drop(index);
        let (dir, pointer) = self.read_pointer(&owner, package_id)?;
        Ok((owner, dir, pointer))
    }

    pub fn get(
        &self,
        actor: &str,
        package_id: &str,
        variant: Variant,
        session_key: &str,
        now_ms: i64,
    ) -> RefResult<Package> {
        let result = self.get_inner(actor, package_id, variant, session_key, now_ms);
        let outcome = if result.is_ok() { "allow" } else { "deny" };
        self.audit(AuditEvent {
            variant,
            actor,
            action: "get",
            package_id,
            session_key,
            revision: 0,
            hash: "",
            outcome,
        })?;
        result
    }

    fn get_inner(
        &self,
        actor: &str,
        package_id: &str,
        variant: Variant,
        session_key: &str,
        now_ms: i64,
    ) -> RefResult<Package> {
        let (_owner, dir, pointer) = self.locate(package_id)?;
        let raw = self.load_revision(&dir, &pointer, Variant::Raw)?;
        authorize_at(
            &raw.permission,
            actor,
            variant.read_scope(),
            session_key,
            None,
            now_ms,
        )?;
        if variant == Variant::Raw {
            Ok(raw)
        } else {
            self.load_revision(&dir, &pointer, variant)
        }
    }

    /// 列表只返回元数据，不返回消息正文；过期/缺 scope 的包仍向属主显示状态，便于重新授权。
    pub fn list(&self, actor: &str, session_key: &str, variant: Variant) -> RefResult<Vec<Value>> {
        let ids = {
            let index = self.lock()?;
            index.owners.keys().cloned().collect::<Vec<_>>()
        };
        let mut out = Vec::new();
        for id in ids {
            let (owner, dir, pointer) = self.locate(&id)?;
            let raw = self.load_revision(&dir, &pointer, Variant::Raw)?;
            let is_owner = owner == actor;
            let grant = raw.permission.variant_grant(variant);
            let is_variant_subject =
                grant.is_some_and(|grant| grant.subjects.iter().any(|subject| subject == actor));
            if (!is_owner && !is_variant_subject) || raw.permission.session_key != session_key {
                continue;
            }
            if !is_owner
                && authorize_at(
                    &raw.permission,
                    actor,
                    variant.read_scope(),
                    session_key,
                    None,
                    now_ms(),
                )
                .is_err()
            {
                continue;
            }
            let available = pointer.hash_for(variant).is_some();
            let view = if available {
                self.load_revision(&dir, &pointer, variant)?
            } else {
                raw.clone()
            };
            out.push(json!({
                "packageId": id,
                "variant": variant,
                "available": available,
                "revision": pointer.revision,
                "rawSha256": if is_owner || variant == Variant::Raw { Some(&pointer.raw_sha256) } else { None },
                "currentPackageSha256": pointer.hash_for(variant),
                "updatedAt": pointer.updated_at,
                "source": view.source,
                "session": view.session,
                "messageCount": view.messages.len(),
                "artifactCount": view.artifacts.len(),
                "selectedMessageCount": view.selected_messages().len(),
                "selectedArtifactCount": view.selected_artifacts().len(),
                "redaction": {
                    "status": view.redaction.status,
                    "ruleVersion": view.redaction.rule_version,
                    "findingCount": view.redaction.findings.len(),
                    "secretFindings": view.redaction.findings.iter().filter(|f| f.category == "secret").count(),
                },
                "permission": {
                    "readOnly": raw.permission.read_only,
                    "sessionKey": raw.permission.session_key,
                    "workspaceId": raw.permission.workspace_id,
                    "expiresAt": raw.permission.expires_at,
                    "contextScopes": raw.permission.scopes,
                    "variantGrantId": grant.map(|g| g.grant_id.clone()),
                    "variantExpiresAt": grant.and_then(|g| g.expires_at.clone()),
                },
                "current": true,
            }));
            if out.len() >= MAX_PACKAGES_LIST {
                break;
            }
        }
        out.sort_by(|a, b| {
            b["updatedAt"]
                .as_str()
                .unwrap_or("")
                .cmp(a["updatedAt"].as_str().unwrap_or(""))
                .then_with(|| {
                    a["packageId"]
                        .as_str()
                        .unwrap_or("")
                        .cmp(b["packageId"].as_str().unwrap_or(""))
                })
        });
        Ok(out)
    }

    fn audit(&self, event: AuditEvent<'_>) -> RefResult<()> {
        let AuditEvent {
            variant,
            actor,
            action,
            package_id,
            session_key,
            revision,
            hash,
            outcome,
        } = event;
        let dir = self.root.join("audit");
        std::fs::create_dir_all(&dir)
            .map_err(|e| RefError::new("SESSION_REF_AUDIT_IO", format!("创建审计目录失败：{e}")))?;
        let path = dir.join(format!("{}.jsonl", variant.as_str()));
        let entry = json!({
            "schema": "SessionRefAudit/v1",
            "at": now_rfc3339(chrono::Utc::now().timestamp_millis()),
            "actor": actor,
            "action": action,
            "packageId": package_id,
            "sessionKey": session_key,
            "revision": revision,
            "packageSha256": hash,
            "outcome": outcome,
        });
        let mut line = serde_json::to_vec(&entry)
            .map_err(|e| RefError::new("SESSION_REF_AUDIT_IO", format!("审计序列化失败：{e}")))?;
        line.push(b'\n');
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| RefError::new("SESSION_REF_AUDIT_IO", format!("打开审计失败：{e}")))?;
        file.write_all(&line)
            .and_then(|_| file.sync_all())
            .map_err(|e| RefError::new("SESSION_REF_AUDIT_IO", format!("写审计失败：{e}")))?;
        crate::persistence::harden_private_file(&path).map_err(|e| {
            RefError::new(
                "SESSION_REF_PERMISSION_HARDEN_FAILED",
                format!("收紧审计权限失败：{e}"),
            )
        })?;
        Ok(())
    }

    fn write_index(&self, index: &Index) -> RefResult<()> {
        let path = self.root.join("index.json");
        let raw = serde_json::to_vec_pretty(index)
            .map_err(|e| RefError::new("SESSION_REF_INDEX_IO", format!("序列化索引失败：{e}")))?;
        atomic_write(&path, &raw)
            .map_err(|e| RefError::new("SESSION_REF_INDEX_IO", format!("写包索引失败：{e}")))?;
        crate::persistence::harden_private_file(&path).map_err(|e| {
            RefError::new(
                "SESSION_REF_PERMISSION_HARDEN_FAILED",
                format!("收紧包索引权限失败：{e}"),
            )
        })?;
        Ok(())
    }

    fn store_artifact_bytes(&self, artifact: &Artifact, bytes: &[u8]) -> RefResult<()> {
        if bytes.len() as u64 != artifact.size_bytes {
            return Err(RefError::at(
                "SESSION_REF_ARTIFACT_SIZE_MISMATCH",
                format!("artifacts.{}.sizeBytes", artifact.id),
                format!(
                    "声明 {} 字节，实际解码 {} 字节",
                    artifact.size_bytes,
                    bytes.len()
                ),
            ));
        }
        let actual = sha256_hex(bytes);
        if artifact.sha256.to_ascii_lowercase() != actual {
            return Err(RefError::at(
                "SESSION_REF_ARTIFACT_HASH_MISMATCH",
                format!("artifacts.{}.sha256", artifact.id),
                "内联产物字节与声明 SHA-256 不一致",
            ));
        }
        let path = self.root.join("blobs").join(&actual);
        if !path.is_file() {
            atomic_write(&path, bytes).map_err(|e| {
                RefError::new(
                    "SESSION_REF_BLOB_WRITE_FAILED",
                    format!("产物内容寻址写入失败：{e}"),
                )
            })?;
            crate::persistence::harden_private_file(&path).map_err(|e| {
                RefError::new(
                    "SESSION_REF_PERMISSION_HARDEN_FAILED",
                    format!("收紧产物 blob 权限失败：{e}"),
                )
            })?;
        }
        Ok(())
    }

    pub fn import(
        &self,
        actor: &str,
        session_key: &str,
        workspace_id: Option<String>,
        package: Package,
    ) -> RefResult<Package> {
        self.import_with_options(actor, session_key, workspace_id, package, false)
    }

    /// `reimport=false` 对同一目标会话、来源会话和原始输入摘要返回已有包；
    /// 用户显式选择再次导入时传 true，仍创建新包，不吞并重复操作。
    pub fn import_with_options(
        &self,
        actor: &str,
        session_key: &str,
        workspace_id: Option<String>,
        mut package: Package,
        reimport: bool,
    ) -> RefResult<Package> {
        if session_key.trim().is_empty() {
            return Err(RefError::invalid("sessionKey", "不可为空"));
        }
        let import_key = package
            .provenance
            .source_sha256
            .as_deref()
            .map(|source_hash| {
                format!(
                    "{}:{}:{}:{}:{source_hash}",
                    Self::owner_key(actor),
                    Self::owner_key(session_key),
                    Self::owner_key(workspace_id.as_deref().unwrap_or("")),
                    Self::owner_key(&package.session.external_id)
                )
            });
        if !reimport {
            if let Some(key) = import_key.as_deref() {
                let existing = {
                    let index = self.lock()?;
                    index.imports.get(key).cloned()
                };
                if let Some(package_id) = existing {
                    let (owner, dir, pointer) = self.locate(&package_id)?;
                    if owner == actor && pointer.revision > 0 {
                        let current = self.load_revision(&dir, &pointer, Variant::Raw)?;
                        if current.permission.session_key == session_key
                            && current.permission.workspace_id.as_deref() == workspace_id.as_deref()
                            && current.provenance.source_sha256 == package.provenance.source_sha256
                        {
                            return Ok(current);
                        }
                    }
                }
            }
        }
        package.package_id = String::new();
        package.revision = 0;
        package.package_sha256 = String::new();
        package.raw_sha256 = String::new();
        // 包内 permission 属于不可信导入数据，不是用户授权动作。除了由服务端填写的
        // owner/session/workspace 外，清空共享主体、上下文 scope 与旧 grant；
        // 发送、物化和共享读取必须随后经 session_refs.authorize 显式确认。
        let now_ms = chrono::Utc::now().timestamp_millis();
        let now = now_rfc3339(now_ms);
        package.permission.owner = actor.to_string();
        package.permission.subjects.clear();
        package.permission.scopes.clear();
        package.permission.read_only = true;
        package.permission.session_key = session_key.to_string();
        package.permission.workspace_id = workspace_id;
        package.permission.not_before = None;
        package.permission.expires_at = Some(now_rfc3339(now_ms + super::model::MAX_GRANT_TTL_MS));
        package.permission.grant_id = format!("grant-{}", Uuid::new_v4().simple());
        package.permission.authorized_at = Some(now.clone());
        package.permission.raw = None;
        package.permission.redacted = None;
        package.permission.ensure_read_grants(now_ms);
        if package.created_at.is_empty() {
            package.created_at = now.clone();
        }
        package.updated_at = now.clone();
        if package.provenance.imported_at.is_empty() {
            package.provenance.imported_at = now;
        }
        // findings 是服务端扫描结果，客户端提交的“无敏感项”不能作为放行依据。
        package.redaction.findings = super::model::scan_package(&package);
        package.validate()?;

        // 先完整解码和核验所有内联产物，再写任何包记录；不读取 relativePath。
        let mut decoded = Vec::new();
        for artifact in &package.artifacts {
            if let Some(encoded) = &artifact.data_base64 {
                if artifact.size_bytes > MAX_ARTIFACT_BYTES as u64 {
                    return Err(RefError::at(
                        "SESSION_REF_ARTIFACT_TOO_LARGE",
                        format!("artifacts.{}.sizeBytes", artifact.id),
                        format!("单个产物上限 {MAX_ARTIFACT_BYTES} 字节"),
                    ));
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded.trim())
                    .map_err(|e| {
                        RefError::at(
                            "SESSION_REF_ARTIFACT_DECODE_FAILED",
                            format!("artifacts.{}.dataBase64", artifact.id),
                            format!("base64 解码失败：{e}"),
                        )
                    })?;
                if bytes.len() > MAX_ARTIFACT_BYTES {
                    return Err(RefError::at(
                        "SESSION_REF_ARTIFACT_TOO_LARGE",
                        format!("artifacts.{}.dataBase64", artifact.id),
                        format!("解码后超过 {MAX_ARTIFACT_BYTES} 字节"),
                    ));
                }
                decoded.push((artifact.clone(), bytes));
            }
        }
        for (artifact, bytes) in &decoded {
            let actual = sha256_hex(bytes);
            if artifact.size_bytes != bytes.len() as u64
                || artifact.sha256.to_ascii_lowercase() != actual
            {
                return Err(RefError::at(
                    "SESSION_REF_ARTIFACT_HASH_MISMATCH",
                    format!("artifacts.{}.sha256", artifact.id),
                    "产物大小或 SHA-256 与内联字节不一致",
                ));
            }
        }

        let raw_hash = initial_raw_sha256(&package)?;
        package.raw_sha256 = raw_hash;
        package.package_id = format!("pkg-{}", Uuid::new_v4().simple());
        package.revision = 1;
        package.grant_default_if_missing();
        seal(&mut package)?;
        package.validate()?;
        verify_integrity(&package)?;
        {
            let index = self.lock()?;
            let count = index
                .owners
                .values()
                .filter(|owner_id| *owner_id == actor)
                .count();
            if count >= MAX_PACKAGES_PER_OWNER {
                return Err(RefError::at(
                    "SESSION_REF_PACKAGE_QUOTA",
                    "package",
                    format!("每个用户最多 {MAX_PACKAGES_PER_OWNER} 个包；请先删除不再使用的引用"),
                ));
            }
        }

        for (artifact, bytes) in &decoded {
            self.store_artifact_bytes(artifact, bytes)?;
        }
        for artifact in &mut package.artifacts {
            artifact.data_base64 = None;
        }
        // 清除传输字段后重封，确保落盘/回读与哈希输入完全一致。
        seal(&mut package)?;
        let dir = self.package_dir(actor, &package.package_id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("创建包目录失败：{e}")))?;
        let hash = package.package_sha256.clone();
        write_package(&dir, &package)?;
        let pointer = Pointer {
            revision: 1,
            raw_sha256: hash.clone(),
            redacted_sha256: None,
            updated_at: package.updated_at.clone(),
            grant_id: package.permission.grant_id.clone(),
        };
        let pointer_json = serde_json::to_vec_pretty(&pointer).map_err(|e| {
            RefError::new(
                "SESSION_REF_STORE_IO",
                format!("序列化 current 指针失败：{e}"),
            )
        })?;
        atomic_write(&Self::pointer_path(&dir), &pointer_json).map_err(|e| {
            RefError::new("SESSION_REF_STORE_IO", format!("写 current 指针失败：{e}"))
        })?;
        {
            let mut index = self.lock()?;
            index
                .owners
                .insert(package.package_id.clone(), actor.to_string());
            if let Some(key) = import_key {
                index.imports.insert(key, package.package_id.clone());
            }
            self.write_index(&index)?;
        }
        self.audit(AuditEvent {
            variant: Variant::Raw,
            actor,
            action: "import",
            package_id: &package.package_id,
            session_key,
            revision: package.revision,
            hash: &hash,
            outcome: "allow",
        })?;
        Ok(package)
    }

    /// 选择范围更新。只允许属主；必须携带当前 revision/hash，防止丢失更新和旧修订重放。
    pub fn update_selection(
        &self,
        actor: &str,
        package_id: &str,
        expected_revision: u64,
        expected_hash: &str,
        session_key: &str,
        selection: Selection,
    ) -> RefResult<Package> {
        let lock = package_lock(&self.root, package_id);
        let _guard = lock
            .lock()
            .map_err(|_| RefError::new("SESSION_REF_STORE_LOCK", "包修订锁已中毒，拒绝写入"))?;
        let (_owner, dir, pointer) = self.locate(package_id)?;
        let current = self.load_revision(&dir, &pointer, Variant::Raw)?;
        self.authorize_owner_mutation(
            actor,
            session_key,
            &current,
            expected_revision,
            expected_hash,
        )?;
        let mut next = current;
        next.selection = selection;
        self.commit_family(actor, &dir, next, None, "update")
    }

    /// 从当前 raw 重新应用脱敏规则；不会在已脱敏文本上二次替换。
    pub fn redact(
        &self,
        actor: &str,
        package_id: &str,
        expected_revision: u64,
        expected_hash: &str,
        session_key: &str,
        rules: Vec<String>,
    ) -> RefResult<Package> {
        let lock = package_lock(&self.root, package_id);
        let _guard = lock
            .lock()
            .map_err(|_| RefError::new("SESSION_REF_STORE_LOCK", "包修订锁已中毒，拒绝写入"))?;
        let (_owner, dir, pointer) = self.locate(package_id)?;
        let current = self.load_revision(&dir, &pointer, Variant::Raw)?;
        self.authorize_owner_mutation(
            actor,
            session_key,
            &current,
            expected_revision,
            expected_hash,
        )?;
        self.commit_family(actor, &dir, current, Some(rules), "redact")
    }

    pub fn authorize(
        &self,
        actor: &str,
        package_id: &str,
        expected_revision: u64,
        expected_hash: &str,
        session_key: &str,
        permission: super::model::Permission,
    ) -> RefResult<Package> {
        let lock = package_lock(&self.root, package_id);
        let _guard = lock
            .lock()
            .map_err(|_| RefError::new("SESSION_REF_STORE_LOCK", "包修订锁已中毒，拒绝写入"))?;
        let (_owner, dir, pointer) = self.locate(package_id)?;
        let current = self.load_revision(&dir, &pointer, Variant::Raw)?;
        self.authorize_owner_mutation(
            actor,
            session_key,
            &current,
            expected_revision,
            expected_hash,
        )?;
        if permission.expires_at.is_none() {
            return Err(RefError::at(
                "SESSION_REF_EXPIRY_REQUIRED",
                "permission.expiresAt",
                "重新授权必须指定 RFC3339 过期时间",
            ));
        }
        let current_workspace = current.permission.workspace_id.clone();
        let current_raw_grant = current.permission.raw.clone();
        let current_redacted_grant = current.permission.redacted.clone();
        let mut next = current;
        let mut permission = permission;
        if permission.raw.is_none() {
            permission.raw = current_raw_grant;
        }
        if permission.redacted.is_none() {
            permission.redacted = current_redacted_grant;
        }
        next.permission = permission;
        next.permission.owner = actor.to_string();
        next.permission.session_key = session_key.to_string();
        next.permission.read_only = true;
        next.permission.workspace_id = next.permission.workspace_id.clone().or(current_workspace);
        next.permission.grant_id = format!("grant-{}", Uuid::new_v4().simple());
        let now_ms = chrono::Utc::now().timestamp_millis();
        next.permission.authorized_at = Some(now_rfc3339(now_ms));
        for grant in [
            next.permission.raw.as_mut(),
            next.permission.redacted.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            grant.read_only = true;
            grant.grant_id = format!("grant-{}", Uuid::new_v4().simple());
            grant.authorized_at = Some(now_rfc3339(now_ms));
        }
        next.permission.ensure_read_grants(now_ms);
        self.commit_family(actor, &dir, next, None, "authorize")
    }

    fn authorize_owner_mutation(
        &self,
        actor: &str,
        session_key: &str,
        package: &Package,
        expected_revision: u64,
        expected_hash: &str,
    ) -> RefResult<()> {
        if package.permission.owner != actor {
            return Err(RefError::new(
                "SESSION_REF_OWNER_REQUIRED",
                "只有包属主可以修改选择、脱敏或授权",
            ));
        }
        if package.permission.session_key != session_key {
            return Err(RefError::new(
                "SESSION_REF_SESSION_FORBIDDEN",
                "包未绑定当前会话，拒绝修改",
            ));
        }
        if package.revision != expected_revision || package.package_sha256 != expected_hash {
            return Err(RefError::new(
                "SESSION_REF_REVISION_CONFLICT",
                "expectedRevision/expectedPackageSha256 不是当前修订；拒绝重放或覆盖新修订",
            ));
        }
        Ok(())
    }

    /// 将 raw 与已有 redacted 作为同一家族推进到新 revision，避免两个变体授权不一致。
    fn commit_family(
        &self,
        actor: &str,
        dir: &Path,
        mut raw: Package,
        redaction_rules: Option<Vec<String>>,
        action: &str,
    ) -> RefResult<Package> {
        let previous_revision = raw.revision;
        if previous_revision >= MAX_REVISIONS_PER_PACKAGE {
            return Err(RefError::new(
                "SESSION_REF_REVISION_QUOTA",
                format!("单包最多 {MAX_REVISIONS_PER_PACKAGE} 个修订；请显式清理旧引用后重新导入"),
            ));
        }
        let next_revision = previous_revision.saturating_add(1);
        if next_revision == 0 || next_revision > u64::MAX - 1 {
            return Err(RefError::new(
                "SESSION_REF_REVISION_EXHAUSTED",
                "修订号溢出",
            ));
        }
        let now = now_rfc3339(chrono::Utc::now().timestamp_millis());
        raw.revision = next_revision;
        raw.updated_at = now.clone();
        raw.variant = Variant::Raw;
        seal(&mut raw)?;
        raw.validate()?;

        let existing_redacted = if redaction_rules.is_none() {
            let pointer_path = Self::pointer_path(dir);
            let pointer: Option<Pointer> = std::fs::read_to_string(&pointer_path)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            if let Some(pointer) = pointer {
                if pointer.redacted_sha256.is_some() {
                    Some(self.load_revision(dir, &pointer, Variant::Redacted)?)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let mut redacted = match redaction_rules {
            Some(rules) => {
                let source = raw.clone();
                // 脱敏只改变正文/标题与 redaction，不改变 rawSha256 或权限。
                let mut redacted = super::model::redact_package(source, &rules)?;
                redacted.raw_sha256 = raw.raw_sha256.clone();
                redacted.derived_from = Some(raw.package_sha256.clone());
                Some(redacted)
            }
            None => existing_redacted.map(|mut old| {
                old.selection = raw.selection.clone();
                old.permission = raw.permission.clone();
                old.revision = next_revision;
                old.updated_at = now.clone();
                old
            }),
        };
        if let Some(redacted) = redacted.as_mut() {
            redacted.revision = next_revision;
            redacted.updated_at = now;
            seal(redacted)?;
            redacted.validate()?;
            write_package(dir, redacted)?;
        }
        write_package(dir, &raw)?;
        let pointer = Pointer {
            revision: next_revision,
            raw_sha256: raw.package_sha256.clone(),
            redacted_sha256: redacted.as_ref().map(|p| p.package_sha256.clone()),
            updated_at: raw.updated_at.clone(),
            grant_id: raw.permission.grant_id.clone(),
        };
        let pointer_json = serde_json::to_vec_pretty(&pointer).map_err(|e| {
            RefError::new(
                "SESSION_REF_STORE_IO",
                format!("序列化 current 指针失败：{e}"),
            )
        })?;
        atomic_write(&Self::pointer_path(dir), &pointer_json).map_err(|e| {
            RefError::new("SESSION_REF_STORE_IO", format!("写 current 指针失败：{e}"))
        })?;
        self.audit(AuditEvent {
            variant: Variant::Raw,
            actor,
            action,
            package_id: &raw.package_id,
            session_key: &raw.permission.session_key,
            revision: raw.revision,
            hash: &raw.package_sha256,
            outcome: "allow",
        })?;
        if let Some(redacted) = &redacted {
            self.audit(AuditEvent {
                variant: Variant::Redacted,
                actor,
                action,
                package_id: &redacted.package_id,
                session_key: &redacted.permission.session_key,
                revision: redacted.revision,
                hash: &redacted.package_sha256,
                outcome: "allow",
            })?;
        }
        Ok(raw)
    }

    pub fn authorize_use(&self, request: UseRequest<'_>, scope: &str) -> RefResult<Package> {
        let result = self.authorize_use_inner(request, scope);
        let (revision, hash) = match &result {
            Ok(package) => (package.revision, package.package_sha256.clone()),
            Err(_) => (request.expected_revision, request.expected_hash.to_string()),
        };
        self.audit(AuditEvent {
            variant: request.variant,
            actor: request.actor,
            action: scope,
            package_id: request.package_id,
            session_key: request.session_key,
            revision,
            hash: &hash,
            outcome: if result.is_ok() { "allow" } else { "deny" },
        })?;
        result
    }

    fn authorize_use_inner(&self, request: UseRequest<'_>, scope: &str) -> RefResult<Package> {
        let (_owner, dir, pointer) = self.locate(request.package_id)?;
        let package = self.load_revision(&dir, &pointer, request.variant)?;
        if package.revision != request.expected_revision
            || package.package_sha256 != request.expected_hash
        {
            return Err(RefError::new(
                "SESSION_REF_REVISION_CONFLICT",
                "请求中的 revision/hash 不是当前修订；旧包或重放请求被拒绝",
            ));
        }
        if request.grant_id.trim().is_empty() || package.permission.grant_id != request.grant_id {
            return Err(RefError::new(
                "SESSION_REF_GRANT_REPLAYED",
                "grantId 与当前授权不一致；请重新授权",
            ));
        }
        // 上下文/物化 scope 不能替代 raw:read 或 redacted:read；两个变体的主体、
        // 过期时间和 scope 在同一哈希修订内独立裁决。
        authorize_at(
            &package.permission,
            request.actor,
            request.variant.read_scope(),
            request.session_key,
            None,
            request.now_ms,
        )?;
        authorize_at(
            &package.permission,
            request.actor,
            scope,
            request.session_key,
            Some(request.workspace_id),
            request.now_ms,
        )?;
        Ok(package)
    }

    /// 仅从内容寻址产物库复制到当前工作区受控目录；绝不读取包内 relativePath。
    pub fn materialize(&self, request: MaterializeRequest<'_>) -> RefResult<Vec<Value>> {
        let package = self.authorize_use(request.use_ref, "artifact:materialize")?;
        let artifact_ids = request.artifact_ids;
        let root = request.workspace_root.canonicalize().map_err(|e| {
            RefError::at(
                "SESSION_REF_WORKSPACE_INVALID",
                "workspaceId",
                format!("工作区目录不存在或无法解析：{e}"),
            )
        })?;
        if !root.is_dir() {
            return Err(RefError::at(
                "SESSION_REF_WORKSPACE_INVALID",
                "workspaceId",
                "工作区根不是目录",
            ));
        }
        let selected: Vec<&Artifact> = package
            .selected_artifacts()
            .into_iter()
            .filter(|artifact| {
                artifact_ids
                    .is_none_or(|ids| ids.is_empty() || ids.iter().any(|id| id == &artifact.id))
            })
            .collect();
        if let Some(ids) = artifact_ids {
            if ids.iter().any(|id| {
                !package
                    .selected_artifacts()
                    .iter()
                    .any(|artifact| &artifact.id == id)
            }) {
                return Err(RefError::at(
                    "SESSION_REF_ARTIFACT_SELECTION_UNKNOWN_ID",
                    "artifactIds",
                    "请求包含未选中或不存在的产物 ID；不会静默跳过",
                ));
            }
        }
        if selected.is_empty() {
            return Err(RefError::new(
                "SESSION_REF_ARTIFACT_SELECTION_EMPTY",
                "没有可物化的选中产物",
            ));
        }
        let base = root.join(MATERIALIZED_DIR);
        std::fs::create_dir_all(&base).map_err(|e| {
            RefError::new(
                "SESSION_REF_MATERIALIZE_IO",
                format!("创建受控产物目录失败：{e}"),
            )
        })?;
        let base_real = base.canonicalize().map_err(|e| {
            RefError::new(
                "SESSION_REF_MATERIALIZE_IO",
                format!("解析受控产物目录失败：{e}"),
            )
        })?;
        if !base_real.starts_with(&root) {
            return Err(RefError::new(
                "SESSION_REF_PATH_TRAVERSAL",
                "受控产物目录解析到工作区外，拒绝写入",
            ));
        }
        let mut results = Vec::new();
        for artifact in selected {
            validate_materializable_type(artifact)?;
            if artifact.sha256.len() != 64 {
                return Err(RefError::new(
                    "SESSION_REF_ARTIFACT_HASH_REQUIRED",
                    format!("产物 {} 没有可靠 SHA-256，拒绝物化", artifact.id),
                ));
            }
            let blob = self.root.join("blobs").join(&artifact.sha256);
            let bytes = std::fs::read(&blob).map_err(|e| {
                RefError::new(
                    "SESSION_REF_ARTIFACT_BLOB_MISSING",
                    format!(
                        "产物 {} 的内容字节不在受控库中，拒绝回退读取原路径：{e}",
                        artifact.id
                    ),
                )
            })?;
            if bytes.len() as u64 != artifact.size_bytes || sha256_hex(&bytes) != artifact.sha256 {
                return Err(RefError::new(
                    "SESSION_REF_ARTIFACT_HASH_MISMATCH",
                    format!("产物 {} 的内容寻址字节校验失败", artifact.id),
                ));
            }
            if bytes.len() > MAX_ARTIFACT_BYTES {
                return Err(RefError::new(
                    "SESSION_REF_ARTIFACT_TOO_LARGE",
                    "产物超过物化大小上限",
                ));
            }
            let package_dir = base_real.join(validated_path_segment(&package.package_id)?);
            if let Ok(meta) = std::fs::symlink_metadata(&package_dir) {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(RefError::new(
                        "SESSION_REF_PATH_TRAVERSAL",
                        "包产物目录是符号链接或非普通目录，拒绝写入",
                    ));
                }
            }
            std::fs::create_dir_all(&package_dir).map_err(|e| {
                RefError::new(
                    "SESSION_REF_MATERIALIZE_IO",
                    format!("创建包产物目录失败：{e}"),
                )
            })?;
            let package_real = package_dir.canonicalize().map_err(|e| {
                RefError::new(
                    "SESSION_REF_MATERIALIZE_IO",
                    format!("解析包产物目录失败：{e}"),
                )
            })?;
            if !package_real.starts_with(&base_real) {
                return Err(RefError::new(
                    "SESSION_REF_PATH_TRAVERSAL",
                    "包产物目录真实路径逃出受控目录，拒绝写入",
                ));
            }
            let file_name = safe_materialized_name(&artifact.name)?;
            let target = package_real.join(format!("{}-{}", &artifact.sha256[..12], file_name));
            if let Ok(meta) = std::fs::symlink_metadata(&target) {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(RefError::new(
                        "SESSION_REF_PATH_TRAVERSAL",
                        "目标产物路径是符号链接或非普通文件，拒绝覆盖",
                    ));
                }
                let existing = std::fs::read(&target).map_err(|e| {
                    RefError::new(
                        "SESSION_REF_MATERIALIZE_IO",
                        format!("读取既有产物失败：{e}"),
                    )
                })?;
                if sha256_hex(&existing) != artifact.sha256 {
                    return Err(RefError::new(
                        "SESSION_REF_MATERIALIZE_CONFLICT",
                        "同 hash 文件名已存在但内容不同，拒绝覆盖",
                    ));
                }
                results.push(materialized_json(artifact, &target, true));
                continue;
            }
            atomic_write(&target, &bytes).map_err(|e| {
                RefError::new("SESSION_REF_MATERIALIZE_IO", format!("产物复制失败：{e}"))
            })?;
            let target_real = target.canonicalize().map_err(|e| {
                RefError::new(
                    "SESSION_REF_MATERIALIZE_IO",
                    format!("回读物化产物失败：{e}"),
                )
            })?;
            if !target_real.starts_with(&root) {
                return Err(RefError::new(
                    "SESSION_REF_PATH_TRAVERSAL",
                    "物化目标逃出工作区，已拒绝",
                ));
            }
            results.push(materialized_json(artifact, &target, false));
        }
        Ok(results)
    }
}

impl Package {
    fn grant_default_if_missing(&mut self) {
        if self.permission.grant_id.is_empty() {
            self.permission.grant_id = format!("grant-{}", Uuid::new_v4().simple());
        }
    }
}

fn valid_package_id(id: &str) -> bool {
    id.len() == 36 && id.starts_with("pkg-") && id[4..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn validated_path_segment(value: &str) -> RefResult<&str> {
    if value.is_empty()
        || value.len() > 160
        || value == "."
        || value == ".."
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(RefError::new(
            "SESSION_REF_PATH_TRAVERSAL",
            "服务端生成的路径段非法",
        ));
    }
    Ok(value)
}

fn safe_materialized_name(raw: &str) -> RefResult<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let mapped: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let mapped = mapped.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if mapped.is_empty() || mapped.chars().count() > 120 {
        return Err(RefError::at(
            "SESSION_REF_ARTIFACT_NAME_INVALID",
            "artifacts.name",
            "产物名为空或超过 120 字符",
        ));
    }
    Ok(mapped.to_string())
}

fn validate_materializable_type(artifact: &Artifact) -> RefResult<()> {
    let name = artifact.name.to_ascii_lowercase();
    let allowed_ext = [
        ".txt", ".md", ".csv", ".json", ".pdf", ".png", ".jpg", ".jpeg", ".webp", ".docx", ".xlsx",
        ".pptx",
    ];
    let allowed_mime = [
        "text/plain",
        "text/markdown",
        "text/csv",
        "application/json",
        "application/pdf",
        "image/png",
        "image/jpeg",
        "image/webp",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ];
    let ext_ok = allowed_ext.iter().any(|ext| name.ends_with(ext));
    let mime = artifact
        .mime
        .as_deref()
        .unwrap_or("application/octet-stream");
    let mime_ok = allowed_mime.contains(&mime);
    if !ext_ok || !mime_ok {
        return Err(RefError::at(
            "SESSION_REF_ARTIFACT_TYPE_FORBIDDEN",
            format!("artifacts.{}.mime/name", artifact.id),
            "仅允许 txt/md/csv/json/pdf/png/jpg/webp/docx/xlsx/pptx 及对应 MIME；HTML/SVG/脚本/可执行文件被拒绝",
        ));
    }
    Ok(())
}

fn materialized_json(artifact: &Artifact, path: &Path, dedup: bool) -> Value {
    json!({
        "artifactId": artifact.id,
        "name": artifact.name,
        "path": path.to_string_lossy(),
        "sha256": artifact.sha256,
        "sizeBytes": artifact.size_bytes,
        "dedup": dedup,
        "untrusted": true,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn write_package(dir: &Path, package: &Package) -> RefResult<()> {
    let path = Store::revision_path(
        dir,
        package.revision,
        package.variant,
        &package.package_sha256,
    );
    let value = package.to_value()?;
    let bytes = serde_json::to_vec(&value)
        .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("序列化包失败：{e}")))?;
    if bytes.len() > super::model::MAX_PACKAGE_BYTES {
        return Err(RefError::new(
            "SESSION_REF_PACKAGE_TOO_LARGE",
            "序列化后超过包上限",
        ));
    }
    atomic_write(&path, &bytes)
        .map_err(|e| RefError::new("SESSION_REF_STORE_IO", format!("写修订包失败：{e}")))?;
    crate::persistence::harden_private_file(&path).map_err(|e| {
        RefError::new(
            "SESSION_REF_PERMISSION_HARDEN_FAILED",
            format!("收紧修订包权限失败：{e}"),
        )
    })?;
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension(format!("tmp-{}", Uuid::new_v4().simple()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // Windows 的 rename 不覆盖已存在文件；先移到同目录备份，成功后再删除备份。
        #[cfg(windows)]
        if path.exists() {
            let backup = path.with_extension(format!("bak-{}", Uuid::new_v4().simple()));
            std::fs::rename(path, &backup)?;
            if let Err(error) = std::fs::rename(&tmp, path) {
                let _ = std::fs::rename(&backup, path);
                return Err(error);
            }
            let _ = std::fs::remove_file(backup);
            return Ok(());
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// 供 RPC 层注入当前时间；生产与测试共用同一存储实现。
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

use md5::{Digest, Md5};

#[derive(Clone, Debug)]
pub struct Account {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    /// "legacy" для офлайна, "msa" для Microsoft
    pub user_type: String,
}

impl Account {
    pub fn offline(username: &str) -> Self {
        Self {
            username: username.to_string(),
            uuid: offline_uuid(username),
            access_token: "0".into(),
            user_type: "legacy".into(),
        }
    }
}

/// Тот же UUID, что вычисляет Java: UUID.nameUUIDFromBytes("OfflinePlayer:<name>").
/// Так скины/данные игрока на офлайн-серверах совпадают с ванильными.
pub fn offline_uuid(name: &str) -> String {
    let mut h = Md5::new();
    h.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut b: [u8; 16] = h.finalize().into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let s = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notch_offline_uuid() {
        assert_eq!(offline_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }
}

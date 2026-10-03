use anyhow::Result;

/// Запуск приложения при входе в систему.
pub trait LoginAutostart: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn set_enabled(&self, enabled: bool) -> Result<()>;
}

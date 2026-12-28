use thiserror::Error;

#[derive(Debug, Error)]
pub enum TinyPixError {
    #[error("配置错误: {0}")]
    Config(String),

    #[error("Portable 边界拒绝: {0}")]
    PortableBoundary(String),

    #[error("输入校验失败: {0}")]
    Validation(String),

    #[error("不支持的工具: {0}")]
    UnsupportedTool(String),

    #[error("任务已取消: {0}")]
    JobCanceled(String),

    #[error("任务失败: {0}")]
    JobFailed(String),

    #[error("I/O 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("数据库错误: {0}")]
    Database(String),

    #[error("序列化错误: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, TinyPixError>;

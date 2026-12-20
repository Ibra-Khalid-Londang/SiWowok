use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Permintaan tidak valid: {0}")]
    BadRequest(String),

    #[error("Sesi tidak valid atau belum login: {0}")]
    Unauthorized(String),

    #[error("Data tidak ditemukan: {0}")]
    NotFound(String),

    #[error("Kesalahan database: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Kesalahan internal server: {0}")]
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "BAD_REQUEST"),
            AppError::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::Database(err) => {
                tracing::error!("Database error: {:?}", err);
                (StatusCode::INTERNAL_SERVER_ERROR, "DATABASE_ERROR")
            }
            AppError::Internal(err) => {
                tracing::error!("Internal error: {}", err);
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR")
            }
        };

        let message = match &self {
            AppError::Database(_) => "Terjadi kendala pada penyimpanan data server.".to_string(),
            other => other.to_string(),
        };

        let body = Json(json!({
            "ok": false,
            "code": code,
            "error": message,
        }));

        (status, body).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

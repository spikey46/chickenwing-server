// One error type: an HTTP status and a message the UI shows as is.
use axum::{Json, http::StatusCode, response::{IntoResponse, Response}};

#[derive(Debug)]
pub struct Error(pub StatusCode, pub String);
pub type Result<T> = std::result::Result<T, Error>;

pub fn bad(m: impl Into<String>) -> Error { Error(StatusCode::BAD_REQUEST, m.into()) }
pub fn unauthorized() -> Error { Error(StatusCode::UNAUTHORIZED, "Sign in first".into()) }
pub fn forbidden() -> Error { Error(StatusCode::FORBIDDEN, "You may not do that".into()) }
pub fn not_found() -> Error { Error(StatusCode::NOT_FOUND, "Not found".into()) }

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match &e {
            rusqlite::Error::QueryReturnedNoRows => not_found(),
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => bad("That already exists"),
            _ => {
                eprintln!("database: {e}");
                Error(StatusCode::INTERNAL_SERVER_ERROR, "Server error".into())
            }
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

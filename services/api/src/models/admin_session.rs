use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "admin_sessions")]
pub struct AdminSession {
    pub id: u64,
    pub token_hash: String,
    pub email: String,
    pub provider: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
}

#[model(table = "login_tokens")]
pub struct LoginToken {
    pub id: u64,
    pub token_hash: String,
    pub email: String,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

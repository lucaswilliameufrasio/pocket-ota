use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};

#[model(table = "adoptions")]
pub struct Adoption {
    pub id: u64,
    pub app: String,
    pub platform: String,
    pub version: String,
    pub native: u32,
    pub day: Date,
    #[default]
    pub hits: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

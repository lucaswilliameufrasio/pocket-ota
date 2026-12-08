use laravel::foundation::ApplicationBuilder;
use laravel::Application;

use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    // This is an API service: no web routes, no Inertia, no sessions. The only
    // surface is /v1, served stateless, plus the health probe.
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/v1")
                .health("/up");
        })
}

pub fn create() -> Application {
    configure().create()
}

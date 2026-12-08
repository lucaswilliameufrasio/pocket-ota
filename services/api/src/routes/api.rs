use laravel::prelude::*;

use crate::http::handlers::{adoption, apps, auth, manifest, releases};
use crate::http::middleware::require_admin;

pub fn routes(route: &mut Router) {
    // Devices read the manifest with no credentials: it is a public contract.
    route.get("/apps/{app}/manifest/{platform}", manifest::show);
    route.get("/signing-key", manifest::signing_key);

    // Devices report a launch so the operator can see adoption. No identifier
    // travels: the server only counts app/platform/version/native per day.
    route.post("/apps/{app}/telemetry", adoption::track);

    // Login surface. The options are public because the panel needs to know
    // which buttons to show before anyone is signed in.
    route.get("/auth/options", auth::options);
    route.post("/auth/magic", auth::request_magic);
    route.get("/auth/magic/{token}", auth::consume_magic);

    // Operator surface.
    route.middleware(require_admin).group(|route| {
        route.get("/apps", apps::index);
        route.post("/apps", apps::store);

        route.get("/auth/me", auth::me);
        route.post("/auth/logout", auth::logout);

        route.get("/apps/{app}/adoption", adoption::show);

        route.get("/releases", releases::index);
        route.post("/releases", releases::store);
        // A rollback is a delete: the manifest always resolves the highest
        // version, so removing the bad row puts clients back on the previous.
        route.delete("/releases/{release}", releases::destroy);
    });

    route.fallback(async || "Not Found");
}

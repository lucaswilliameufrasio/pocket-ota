use laravel::prelude::*;

use crate::http::handlers::{apps, manifest, releases};
use crate::http::middleware::require_admin;

pub fn routes(route: &mut Router) {
    // Devices read the manifest with no credentials: it is a public contract.
    route.get("/apps/{app}/manifest/{platform}", manifest::show);
    route.get("/signing-key", manifest::signing_key);

    // Operator surface.
    route.middleware(require_admin).group(|route| {
        route.get("/apps", apps::index);
        route.post("/apps", apps::store);

        route.get("/releases", releases::index);
        route.post("/releases", releases::store);
        // A rollback is a delete: the manifest always resolves the highest
        // version, so removing the bad row puts clients back on the previous.
        route.delete("/releases/{release}", releases::destroy);
    });

    route.fallback(async || "Not Found");
}

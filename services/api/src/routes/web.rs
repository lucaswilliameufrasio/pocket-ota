use laravel::prelude::*;

use crate::http::handlers::{muira, social};

pub fn routes(route: &mut Router) {
    // Social login keeps its OAuth state in the session, so these routes live
    // in the web group. The rest of the admin surface stays stateless.
    route.get("/auth/{provider}/redirect", social::redirect);
    route.get("/auth/{provider}/callback", social::callback);

    route.get("/auth/muira/redirect", muira::redirect);
    route.get("/auth/muira/callback", muira::callback);
}

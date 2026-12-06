<?php

return [

    /*
    |--------------------------------------------------------------------------
    | Admin token
    |--------------------------------------------------------------------------
    |
    | Bearer token required by the write endpoints. Set OTA_ADMIN_TOKEN in the
    | environment; the API refuses to publish when it is empty.
    |
    */
    'admin_token' => env('OTA_ADMIN_TOKEN', ''),

    /*
    |--------------------------------------------------------------------------
    | Artifact base URL
    |--------------------------------------------------------------------------
    |
    | Public base of the artifact service (Rust). Manifests point the client
    | straight at this host so the bundle download never goes through PHP.
    |
    */
    'artifacts_base' => env('OTA_ARTIFACTS_BASE', 'http://localhost:8090'),

    /*
    |--------------------------------------------------------------------------
    | Artifact probe base
    |--------------------------------------------------------------------------
    |
    | Where this API reaches the artifact service to confirm an upload exists.
    | Behind a CDN or a private network this differs from the public base the
    | device uses, so it stays a separate setting.
    |
    */
    'artifacts_probe' => env('OTA_ARTIFACTS_PROBE', null),

];

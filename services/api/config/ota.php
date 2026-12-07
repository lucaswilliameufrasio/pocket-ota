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

    /*
    |--------------------------------------------------------------------------
    | Manifest signing key
    |--------------------------------------------------------------------------
    |
    | Ed25519 secret key, base64. A 32-byte seed and a 64-byte sodium secret key
    | are both accepted. The client pins the matching public key; a manifest
    | without a valid signature is refused instead of applied.
    |
    | Generate with:
    |   php -r '$k=sodium_crypto_sign_keypair(); echo base64_encode(sodium_crypto_sign_secretkey($k)), PHP_EOL, base64_encode(sodium_crypto_sign_publickey($k)), PHP_EOL;'
    |
    */
    'signing_key' => env('OTA_SIGNING_KEY', ''),

    // Rotating the key means publishing a new build that pins both ids; the
    // id travels in the manifest so the old one keeps verifying meanwhile.
    'signing_key_id' => env('OTA_SIGNING_KEY_ID', 'k1'),

    /*
    |--------------------------------------------------------------------------
    | Artifact admin token
    |--------------------------------------------------------------------------
    |
    | Bearer token for upload/list/delete on the artifact service. Reads stay
    | public. Defaults to the admin token so one secret covers the operator
    | surface, but it can be split when the artifact host is shared.
    |
    */
    'artifacts_token' => env('OTA_ARTIFACTS_TOKEN', null),

];

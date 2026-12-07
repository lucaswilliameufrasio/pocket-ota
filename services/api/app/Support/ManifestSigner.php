<?php

namespace App\Support;

use RuntimeException;

/**
 * Ed25519 signature over the public update manifest.
 *
 * The client pins a public key and refuses any manifest it cannot verify, so a
 * compromised CDN or a typo'd `url` can no longer hand an app arbitrary
 * bytecode. The signature covers the fields that decide *what* runs:
 * version, artifact digest, native gate and notes — never the artifact URL,
 * which may legitimately differ behind a CDN.
 *
 * The canonical payload is deliberately line-based and mostly constrained
 * fields, because it has to be rebuilt byte-for-byte by the Swift, Kotlin and
 * TypeScript clients. Free text (notes) enters as its SHA-256.
 */
final class ManifestSigner
{
    public const ALGORITHM = 'ed25519';

    public const VERSION = 'pocket-ota/1';

    public function __construct(
        #[\SensitiveParameter] private readonly ?string $secretKey,
        private readonly string $keyId,
    ) {}

    public static function fromConfig(): self
    {
        return new self(
            config('ota.signing_key') ?: null,
            (string) (config('ota.signing_key_id') ?: 'k1'),
        );
    }

    public function isConfigured(): bool
    {
        return $this->secretKey !== null && $this->secretKey !== '';
    }

    public function keyId(): string
    {
        return $this->keyId;
    }

    /**
     * The exact bytes the signature covers.
     *
     * @param  array{app:string,platform:string,channel:string,version:string,sha256:string,size:int,minNative:int,mandatory:bool,notes:string,publishedAt:string}  $manifest
     */
    public function payload(array $manifest): string
    {
        return implode("\n", [
            self::VERSION,
            'app='.$manifest['app'],
            'platform='.$manifest['platform'],
            'channel='.$manifest['channel'],
            'version='.$manifest['version'],
            'sha256='.$manifest['sha256'],
            'size='.$manifest['size'],
            'minNative='.$manifest['minNative'],
            'mandatory='.($manifest['mandatory'] ? '1' : '0'),
            'notes='.hash('sha256', $manifest['notes']),
            'publishedAt='.$manifest['publishedAt'],
        ])."\n";
    }

    public function sign(string $payload): string
    {
        if (! $this->isConfigured()) {
            throw new RuntimeException('OTA_SIGNING_KEY is not configured.');
        }

        return base64_encode(sodium_crypto_sign_detached($payload, $this->secretKeyBytes()));
    }

    public function publicKey(): string
    {
        if (! $this->isConfigured()) {
            throw new RuntimeException('OTA_SIGNING_KEY is not configured.');
        }

        $keypair = sodium_crypto_sign_seed_keypair($this->seed());

        return base64_encode(sodium_crypto_sign_publickey($keypair));
    }

    /**
     * Accepts a base64 32-byte seed or a base64 64-byte secret key.
     */
    private function seed(): string
    {
        $decoded = base64_decode((string) $this->secretKey, true);
        if ($decoded === false) {
            throw new RuntimeException('OTA_SIGNING_KEY must be base64.');
        }
        if (strlen($decoded) === SODIUM_CRYPTO_SIGN_SEEDBYTES) {
            return $decoded;
        }
        if (strlen($decoded) === SODIUM_CRYPTO_SIGN_SECRETKEYBYTES) {
            return substr($decoded, 0, SODIUM_CRYPTO_SIGN_SEEDBYTES);
        }

        throw new RuntimeException('OTA_SIGNING_KEY must decode to 32 or 64 bytes.');
    }

    private function secretKeyBytes(): string
    {
        return sodium_crypto_sign_secretkey(sodium_crypto_sign_seed_keypair($this->seed()));
    }
}

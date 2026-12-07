<?php

namespace Tests\Feature;

use App\Models\AppEntry;
use App\Models\Release;
use App\Support\ManifestSigner;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Tests\TestCase;

class ManifestSignatureTest extends TestCase
{
    use RefreshDatabase;

    private string $secret;

    private string $public;

    protected function setUp(): void
    {
        parent::setUp();

        // A throwaway keypair per test: the production key never enters the
        // test process, and each test verifies against the matching public key.
        $keypair = sodium_crypto_sign_keypair();
        $this->secret = base64_encode(sodium_crypto_sign_secretkey($keypair));
        $this->public = base64_encode(sodium_crypto_sign_publickey($keypair));

        config()->set('ota.signing_key', $this->secret);
        config()->set('ota.signing_key_id', 'k-test');
        config()->set('ota.artifacts_base', 'http://artifacts.test');

        AppEntry::query()->create([
            'slug' => 'roleta',
            'name' => 'Roleta de Bar',
            'platforms' => ['ios', 'android'],
            'channels' => ['stable'],
        ]);

        Carbon::setTestNow('2026-12-07T10:00:00Z');
        Release::query()->create([
            'app' => 'roleta',
            'platform' => 'ios',
            'channel' => 'stable',
            'version' => '1.2.0',
            'min_native' => 7,
            'sha256' => str_repeat('ab', 32),
            'size' => 8888,
            'mandatory' => false,
            'notes' => 'corrige o giro travado',
            'published_at' => now(),
        ]);
    }

    public function test_manifest_is_signed_over_its_identity_fields(): void
    {
        $response = $this->getJson('/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0');

        $response->assertOk();
        $manifest = $response->json();

        $this->assertSame('roleta', $manifest['app']);
        $this->assertSame('ios', $manifest['platform']);
        $this->assertSame('stable', $manifest['channel']);
        $this->assertSame('1.2.0', $manifest['version']);
        $this->assertSame(str_repeat('ab', 32), $manifest['sha256']);
        $this->assertSame(8888, $manifest['size']);
        $this->assertSame(7, $manifest['minNative']);
        $this->assertFalse($manifest['mandatory']);
        $this->assertSame('2026-12-07T10:00:00Z', $manifest['publishedAt']);
        $this->assertSame('k-test', $manifest['signature']['kid']);
        $this->assertSame('ed25519', $manifest['signature']['alg']);

        $this->assertTrue(
            sodium_crypto_sign_verify_detached(
                base64_decode($manifest['signature']['value']),
                $this->payload($manifest),
                base64_decode($this->public),
            ),
            'the manifest signature does not verify',
        );
    }

    public function test_tampering_with_a_signed_field_breaks_the_signature(): void
    {
        $manifest = $this->getJson('/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0')
            ->json();

        // Same shape, one bit flipped: this is what a compromised host would do.
        $manifest['sha256'] = str_repeat('cd', 32);

        $this->assertFalse(
            sodium_crypto_sign_verify_detached(
                base64_decode($manifest['signature']['value']),
                $this->payload($manifest),
                base64_decode($this->public),
            ),
        );
    }

    public function test_unsigned_deployment_fails_loudly_instead_of_serving_an_unverifiable_manifest(): void
    {
        config()->set('ota.signing_key', '');

        $this->getJson('/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.1.0')
            ->assertStatus(503);

        $this->getJson('/v1/signing-key')->assertStatus(503);
    }

    public function test_up_to_date_client_gets_204_without_a_signature(): void
    {
        $this->getJson('/v1/apps/roleta/manifest/ios?channel=stable&native=7&version=1.2.0')
            ->assertStatus(204)
            ->assertNoContent();
    }

    public function test_public_key_endpoint_matches_the_signing_key(): void
    {
        $this->getJson('/v1/signing-key')
            ->assertOk()
            ->assertJson([
                'kid' => 'k-test',
                'alg' => 'ed25519',
                'publicKey' => $this->public,
            ]);
    }

    public function test_payload_layout_is_stable_across_languages(): void
    {
        $signer = new ManifestSigner($this->secret, 'k-test');
        $payload = $signer->payload([
            'app' => 'roleta',
            'platform' => 'ios',
            'channel' => 'stable',
            'version' => '1.2.0',
            'sha256' => str_repeat('ab', 32),
            'size' => 8888,
            'minNative' => 7,
            'mandatory' => false,
            'notes' => 'nota',
            'publishedAt' => '2026-12-07T10:00:00Z',
        ]);

        $this->assertSame(
            implode("\n", [
                'pocket-ota/1',
                'app=roleta',
                'platform=ios',
                'channel=stable',
                'version=1.2.0',
                'sha256='.str_repeat('ab', 32),
                'size=8888',
                'minNative=7',
                'mandatory=0',
                'notes='.hash('sha256', 'nota'),
                'publishedAt=2026-12-07T10:00:00Z',
            ])."\n",
            $payload,
        );
    }

    /**
     * @param  array<string, mixed>  $manifest
     */
    private function payload(array $manifest): string
    {
        return (new ManifestSigner($this->secret, 'k-test'))->payload($manifest);
    }
}

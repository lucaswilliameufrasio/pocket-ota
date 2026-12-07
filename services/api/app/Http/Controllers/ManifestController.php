<?php

namespace App\Http\Controllers;

use App\Models\AppEntry;
use App\Models\Release;
use App\Support\ManifestSigner;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ManifestController extends Controller
{
    public function __construct(private readonly ManifestSigner $signer) {}

    /**
     * The update the client should install, or 204 when it is already current.
     *
     * The client sends its own native build number so we never hand out an
     * update that expects a newer binary. Native changes do not travel over
     * the air; only JavaScript bytecode does.
     */
    public function show(Request $request, string $app, string $platform): JsonResponse
    {
        $channel = (string) $request->query('channel', 'stable');
        $native = (int) $request->query('native', 0);
        $current = (string) $request->query('version', '0.0.0');

        // The registry is the contract: an unknown app or a platform/channel it
        // does not declare answers 404/422 instead of an empty manifest that
        // would look like "you are up to date".
        $appEntry = AppEntry::findBySlug($app);
        if ($appEntry === null) {
            return response()->json(['message' => "App {$app} não cadastrado."], 404);
        }
        if (! in_array($platform, $appEntry->platforms, true)) {
            return response()->json(['message' => "A plataforma {$platform} não está cadastrada para {$app}."], 404);
        }
        if (! in_array($channel, $appEntry->channels, true)) {
            return response()->json([
                'message' => "O canal {$channel} não está cadastrado para {$app}.",
                'channels' => $appEntry->channels,
            ], 422);
        }

        $candidates = Release::query()
            ->where('app', $app)
            ->where('platform', $platform)
            ->where('channel', $channel)
            ->where('min_native', '<=', $native)
            ->get()
            ->sort(fn (Release $left, Release $right) => version_compare($right->version, $left->version));

        $latest = $candidates->first();

        if ($latest === null || version_compare($latest->version, $current, '<=')) {
            return response()->json(null, 204);
        }

        // An unsigned manifest is not a degraded manifest, it is a broken
        // deployment: every client that pins a key would refuse it. Fail loudly
        // here instead of letting devices quietly stop updating.
        if (! $this->signer->isConfigured()) {
            return response()->json([
                'message' => 'Manifest signing is not configured: set OTA_SIGNING_KEY.',
            ], 503);
        }

        $fields = [
            'app' => $app,
            'platform' => $platform,
            'channel' => $channel,
            'version' => $latest->version,
            'sha256' => $latest->sha256,
            'size' => (int) $latest->size,
            'minNative' => (int) $latest->min_native,
            'mandatory' => (bool) $latest->mandatory,
            'notes' => (string) ($latest->notes ?? ''),
            'publishedAt' => $latest->published_at->toIso8601ZuluString(),
        ];

        return response()->json([
            ...$fields,
            'url' => $this->artifactUrl($latest->sha256),
            'signature' => [
                'alg' => ManifestSigner::ALGORITHM,
                'kid' => $this->signer->keyId(),
                'value' => $this->signer->sign($this->signer->payload($fields)),
            ],
        ]);
    }

    /**
     * Public half of the signing key, so an operator can pin it in the app
     * without ever handling the secret.
     */
    public function signingKey(): JsonResponse
    {
        if (! $this->signer->isConfigured()) {
            return response()->json(['message' => 'Manifest signing is not configured.'], 503);
        }

        return response()->json([
            'kid' => $this->signer->keyId(),
            'alg' => ManifestSigner::ALGORITHM,
            'publicKey' => $this->signer->publicKey(),
        ]);
    }

    public function artifactUrl(string $sha256): string
    {
        return rtrim((string) config('ota.artifacts_base'), '/').'/artifacts/'.$sha256;
    }
}

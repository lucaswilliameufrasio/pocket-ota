<?php

namespace App\Http\Controllers;

use App\Models\AppEntry;
use App\Models\Release;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ManifestController extends Controller
{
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

        return response()->json([
            'version' => $latest->version,
            'sha256' => $latest->sha256,
            'size' => $latest->size,
            'url' => $this->artifactUrl($latest->sha256),
            'mandatory' => $latest->mandatory,
            'minNative' => $latest->min_native,
            'notes' => $latest->notes ?? '',
            'publishedAt' => $latest->published_at->toIso8601ZuluString(),
        ]);
    }

    public function artifactUrl(string $sha256): string
    {
        return rtrim((string) config('ota.artifacts_base'), '/').'/artifacts/'.$sha256;
    }
}

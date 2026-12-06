<?php

namespace App\Http\Controllers;

use App\Models\AppEntry;
use App\Models\Release;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Illuminate\Validation\ValidationException;

class ReleaseController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $query = Release::query()->orderByDesc('published_at');

        foreach (['app', 'platform', 'channel'] as $filter) {
            if ($request->query($filter) !== null) {
                $query->where($filter, (string) $request->query($filter));
            }
        }

        return response()->json([
            'data' => $query->limit(100)->get()->map(fn (Release $release) => $this->present($release)),
        ]);
    }

    public function store(Request $request): JsonResponse
    {
        $data = $request->validate([
            'app' => ['required', 'string', 'max:64', 'regex:/^[a-z0-9-]+$/'],
            'platform' => ['required', 'in:ios,android'],
            'channel' => ['sometimes', 'string', 'max:32', 'regex:/^[a-z0-9-]+$/'],
            'version' => ['required', 'string', 'max:32', 'regex:/^\d+\.\d+\.\d+$/'],
            'minNative' => ['sometimes', 'integer', 'min:0'],
            'sha256' => ['required', 'string', 'size:64', 'regex:/^[a-f0-9]+$/'],
            'size' => ['required', 'integer', 'min:1'],
            'notes' => ['sometimes', 'string', 'max:500'],
            'mandatory' => ['sometimes', 'boolean'],
        ]);

        // Publishing only accepts apps the operator registered, so a typo can
        // never create a phantom app whose manifest no client would ever read.
        $appEntry = AppEntry::findBySlug($data['app']);
        if ($appEntry === null) {
            throw ValidationException::withMessages([
                'app' => 'App não cadastrado. Cadastre o app antes de publicar uma release.',
            ]);
        }
        if (! in_array($data['platform'], $appEntry->platforms, true)) {
            throw ValidationException::withMessages([
                'platform' => "A plataforma {$data['platform']} não está cadastrada para {$appEntry->slug}.",
            ]);
        }
        $channel = $data['channel'] ?? 'stable';
        if (! in_array($channel, $appEntry->channels, true)) {
            throw ValidationException::withMessages([
                'channel' => "O canal {$channel} não está cadastrado para {$appEntry->slug}.",
            ]);
        }

        $sha256 = $data['sha256'];

        // Publishing a release whose artifact was never uploaded would hand the
        // client a 502; check the artifact plane before accepting the row.
        $probeBase = (string) (config('ota.artifacts_probe') ?? config('ota.artifacts_base'));
        $probe = Http::timeout(5)->head(rtrim($probeBase, '/').'/artifacts/'.$sha256);

        if (! $probe->successful()) {
            return response()->json([
                'message' => 'Artifact not found in the artifact service. Upload it first.',
                'sha256' => $sha256,
            ], 422);
        }

        $release = Release::query()->updateOrCreate(
            [
                'app' => $data['app'],
                'platform' => $data['platform'],
                'channel' => $channel,
                'version' => $data['version'],
            ],
            [
                'min_native' => $data['minNative'] ?? 0,
                'sha256' => $sha256,
                'size' => $data['size'],
                'notes' => $data['notes'] ?? null,
                'mandatory' => $data['mandatory'] ?? false,
                'published_at' => now(),
            ],
        );

        return response()->json(['data' => $this->present($release)], 201);
    }

    public function destroy(int $id): JsonResponse
    {
        $release = Release::query()->findOrFail($id);
        $release->delete();

        return response()->json(['deleted' => $id]);
    }

    private function present(Release $release): array
    {
        return [
            'id' => $release->id,
            'app' => $release->app,
            'platform' => $release->platform,
            'channel' => $release->channel,
            'version' => $release->version,
            'minNative' => $release->min_native,
            'sha256' => $release->sha256,
            'size' => $release->size,
            'mandatory' => $release->mandatory,
            'notes' => $release->notes,
            'url' => rtrim((string) config('ota.artifacts_base'), '/').'/artifacts/'.$release->sha256,
            'publishedAt' => $release->published_at->toIso8601ZuluString(),
        ];
    }
}
